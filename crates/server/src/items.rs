// SPDX-License-Identifier: Apache-2.0
use crate::*;
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use paceborne_core::geo::Pos;
use paceborne_social::*;
use std::io::{Read as _, Write as _};

const PAGE: usize = 30;
const DAY: i64 = 86_400_000;

/// People who move together are within this many metres at the same time.
const BESIDE: f64 = 120.0;

fn pack(points: &[Spot]) -> Res<Vec<u8>> {
    let mut out = ZlibEncoder::new(Vec::new(), Compression::default());
    let done = out.write_all(json(&points).as_bytes()).and_then(|()| out.finish());
    done.or_else(|_| no(Why::Broken, "The track could not be kept."))
}

fn unpack(data: &[u8]) -> Vec<Spot> {
    let mut text = String::new();
    // Nothing that was taken in is larger than this.
    let _ = ZlibDecoder::new(data).take(16 << 20).read_to_string(&mut text);
    unjson(&text)
}

/// Only sensible numbers, in order of time.
fn checked(points: Vec<Spot>) -> Res<Vec<Spot>> {
    let good = points.len() <= MOST_POINTS
        && points.iter().all(|p| {
            Pos { lat: p.lat, lon: p.lon }.is_valid()
                && p.t.is_finite()
                && p.t >= 0.0
                && p.d.is_finite()
                && p.alt.is_none_or(f32::is_finite)
        })
        && points.windows(2).all(|w| w[1].t >= w[0].t);
    if good {
        Ok(points)
    } else {
        no(Why::Wrong, "The track is damaged or too long.")
    }
}

fn place_at(points: &[Spot], t: f64) -> Option<Pos> {
    let i = points.partition_point(|p| f64::from(p.t) < t).min(points.len().checked_sub(1)?);
    let p = &points[i];
    // A long pause has no place.
    ((f64::from(p.t) - t).abs() < 60.0).then_some(Pos { lat: p.lat, lon: p.lon })
}

/// Whether two tracks were at the same places at the same times for most of the way.
fn beside(a: &[Spot], a_ms: i64, b: &[Spot], b_ms: i64) -> bool {
    let end = |p: &[Spot], ms: i64| ms + p.last().map_or(0, |l| (l.t * 1000.0) as i64);
    let (from, to) = (a_ms.max(b_ms), end(a, a_ms).min(end(b, b_ms)));
    let longest = (end(a, a_ms) - a_ms).max(end(b, b_ms) - b_ms);
    if to - from < 5 * 60_000 || (to - from) * 2 < longest {
        return false;
    }
    let near = (0..20)
        .filter(|i| {
            let at = from + (to - from) * i / 19;
            let place = |p: &[Spot], ms: i64| place_at(p, (at - ms) as f64 / 1000.0);
            place(a, a_ms).zip(place(b, b_ms)).is_some_and(|(p, q)| p.distance(q) < BESIDE)
        })
        .count();
    near >= 14
}

impl Ask<'_> {
    /// Refuses when it is not for me.
    pub fn owner_of(&self, item: &str) -> Res<i64> {
        self.one(
            &format!("SELECT person FROM items i WHERE id=?2 AND {VISIBLE}"),
            params![self.who.unwrap_or(-1), item],
        )
    }

    pub fn points(&self, item: &str) -> Res<Vec<Spot>> {
        let data: Option<Vec<u8>> =
            self.db.query_row("SELECT points FROM tracks WHERE item=?", [item], |r| r.get(0)).optional().fine()?;
        Ok(data.map(|d| unpack(&d)).unwrap_or_default())
    }

    /// One item as I may see it.
    pub fn item(&self, id: &str) -> Res<Item> {
        let me = self.who.unwrap_or(-1);
        let sql = format!(
            "SELECT person, at, seen, club, text, activity, line,
             (SELECT COUNT(*) FROM cheers c WHERE c.item=i.id),
             EXISTS(SELECT 1 FROM cheers c WHERE c.item=i.id AND c.person=?1),
             (SELECT COUNT(*) FROM comments c WHERE c.item=i.id AND c.hidden=0),
             EXISTS(SELECT 1 FROM muted_items m WHERE m.item=i.id AND m.who=?1),
             EXISTS(SELECT 1 FROM pictures p WHERE p.item=i.id)
             FROM items i WHERE id=?2 AND {VISIBLE}"
        );
        let (person, club, mut item) = self
            .db
            .prepare_cached(&sql)
            .and_then(|mut q| {
                q.query_row(params![me, id], |r| {
                    let item = Item {
                        id: id.into(),
                        at_ms: r.get(1)?,
                        seen: unword(&r.get::<_, String>(2)?),
                        text: r.get(4)?,
                        activity: r.get::<_, Option<String>>(5)?.map(|a| unjson(&a)),
                        line: unjson(&r.get::<_, String>(6)?),
                        cheers: r.get(7)?,
                        cheered: r.get(8)?,
                        comments: r.get(9)?,
                        muted: r.get(10)?,
                        picture: r.get(11)?,
                        ..Item::default()
                    };
                    Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(3)?, item))
                })
            })
            .fine()?;
        item.by = self.person(person)?;
        item.club = club.map(|c| self.club(&c)).transpose()?;
        let sql = format!(
            "SELECT DISTINCT i.person FROM together t JOIN items i ON i.id=t.other WHERE t.item=?2 AND {VISIBLE}"
        );
        item.with = self.people(self.all(&sql, params![me, id], |r| r.get(0))?)?;
        Ok(item)
    }

    pub fn list(&self, ids: Vec<String>) -> Res<Vec<Item>> {
        ids.iter().map(|id| self.item(id)).collect()
    }

    /// The club, when I may put something there.
    pub fn to_club(&self, club: Option<String>) -> Res<Option<String>> {
        if let Some(club) = &club {
            self.member(club)?;
        }
        Ok(club)
    }

    /// Puts outings at the same time and on the same way together.
    fn join(&self, id: &str, start: i64, elapsed: f64, points: &[Spot]) -> Res<()> {
        let end = start + (elapsed * 1000.0) as i64;
        let sql = format!(
            "SELECT id, start FROM items i WHERE start BETWEEN ?3 AND ?4 AND start+seconds*1000>?5 AND person!=?1 AND seen!='me' AND {VISIBLE} LIMIT 200"
        );
        let others = self.all(&sql, params![self.who, id, start - DAY, end, start], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        });
        for (other, other_start) in others? {
            if beside(points, start, &self.points(&other)?, other_start) {
                self.put("INSERT OR IGNORE INTO together(item, other) VALUES(?1,?2),(?2,?1)", [id, &other])?;
            }
        }
        Ok(())
    }
}

impl Do for Share {
    fn run(self, ask: &Ask) -> Res<Item> {
        let me = ask.me()?;
        let club = ask.to_club(self.club)?;
        let points = checked(self.points)?;
        let mut a = self.activity;
        let good = |v: f64, most: f64| (0.0..=most).contains(&v);
        if !good(a.meters, 3e6)
            || !good(a.moving_s, 3e6)
            || !good(a.elapsed_s, 1e7)
            || !good(a.ascent.unwrap_or(0.0), 1e5)
        {
            return no(Why::Wrong, "The numbers of this activity cannot be right.");
        }
        a.key = needed(&a.key, SHORT)?;
        a.name = text(&a.name, SHORT)?;
        a.note = text(&a.note, LONG)?;
        a.missions.truncate(10);
        for id in &mut a.missions {
            *id = text(id, SHORT)?;
        }
        a.gear = a.gear.map(|g| text(&g, SHORT)).transpose()?;
        let known: Option<String> = ask
            .db
            .query_row("SELECT id FROM items WHERE person=? AND key=?", params![me, a.key], |r| r.get(0))
            .optional()
            .fine()?;
        let id = known.unwrap_or_else(new_id);
        ask.put(
            "INSERT INTO items(id, person, at, seen, club, key, activity, line, sport, start, seconds, meters, moving, ascent, effort)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)
             ON CONFLICT(id) DO UPDATE SET seen=?4, club=?5, activity=?7, line=?8, sport=?9, start=?10, seconds=?11, meters=?12, moving=?13, ascent=?14, effort=?15",
            params![
                id, me, a.start_ms.min(ask.now), word(&self.seen), club, a.key, json(&a), json(&outgoing::small(&points, 60)),
                a.sport.key(), a.start_ms, a.elapsed_s, a.meters, a.moving_s, a.ascent, a.effort
            ],
        )?;
        for table in ["tracks", "efforts", "heat", "together"] {
            ask.db.execute(&format!("DELETE FROM {table} WHERE item=?"), [&id]).fine()?;
        }
        ask.put("DELETE FROM together WHERE other=?", [&id])?;
        if points.len() > 1 {
            ask.put("INSERT INTO tracks(item, points) VALUES(?,?)", params![id, pack(&points)?])?;
            if self.seen != Seen::Me || club.is_some() {
                ask.time_segments(&id, me, a.sport, a.start_ms, &points)?;
                // Without the hour nobody can say who was there at the same time.
                if !a.hour_hidden {
                    ask.join(&id, a.start_ms, a.elapsed_s, &points)?;
                }
            }
            if self.heat {
                ask.warm(&id, &points)?;
            }
        }
        ask.item(&id)
    }
}

impl Do for Post {
    fn run(self, ask: &Ask) -> Res<Item> {
        let me = ask.me()?;
        let club = ask.to_club(self.club)?;
        let id = new_id();
        ask.put(
            "INSERT INTO items(id, person, at, seen, club, text) VALUES(?,?,?,?,?,?)",
            params![id, me, ask.now, word(&self.seen), club, needed(&self.text, LONG)?],
        )?;
        if let Some(picture) = self.picture {
            is_picture(&picture)?;
            ask.put("INSERT INTO pictures(item, data) VALUES(?,?)", params![id, picture])?;
        }
        ask.item(&id)
    }
}

impl Do for SetSeen {
    fn run(self, ask: &Ask) -> Res<()> {
        let me = ask.me()?;
        if ask.put("UPDATE items SET seen=? WHERE id=? AND person=?", params![word(&self.seen), self.id, me])? == 0 {
            return no(Why::NotFound, "This is not yours, or it is gone.");
        }
        if self.seen == Seen::Me {
            ask.put("UPDATE items SET club=NULL WHERE id=?", [&self.id])?;
            ask.put("DELETE FROM efforts WHERE item=?", [&self.id])?;
            ask.put("DELETE FROM heat WHERE item=?", [&self.id])?;
            ask.put("DELETE FROM together WHERE item=?1 OR other=?1", [&self.id])?;
        }
        Ok(())
    }
}

impl Do for Unshare {
    fn run(self, ask: &Ask) -> Res<()> {
        ask.put("DELETE FROM items WHERE id=? AND person=?", params![self.id, ask.me()?]).map(|_| ())
    }
}

impl Do for SharedKeys {
    fn run(self, ask: &Ask) -> Res<Vec<(String, String, Seen)>> {
        ask.all("SELECT key, id, seen FROM items WHERE person=? AND key IS NOT NULL", [ask.me()?], |r| {
            Ok((r.get(0)?, r.get(1)?, unword(&r.get::<_, String>(2)?)))
        })
    }
}

impl Do for Feed {
    fn run(self, ask: &Ask) -> Res<Vec<Item>> {
        let me = ask.me()?;
        if let Some(club) = &self.club {
            ask.member(club)?;
        }
        // Mine, of those I follow and of my clubs. In order of time and nothing else.
        let sql = format!(
            "SELECT id FROM items i WHERE at<?2 AND {VISIBLE} AND CASE WHEN ?3 IS NOT NULL THEN i.club=?3 ELSE
               (i.person=?1 OR EXISTS(SELECT 1 FROM follows f WHERE f.who=?1 AND f.whom=i.person AND f.ok=1)
                OR EXISTS(SELECT 1 FROM club_people c WHERE c.club=i.club AND c.person=?1 AND c.role!='asks')) END
             AND NOT EXISTS(SELECT 1 FROM mutes m WHERE m.who=?1 AND m.whom=i.person)
             AND NOT EXISTS(SELECT 1 FROM muted_items m WHERE m.who=?1 AND m.item=i.id)
             ORDER BY at DESC, id LIMIT {PAGE}"
        );
        ask.list(ask.all(&sql, params![me, self.before_ms.unwrap_or(i64::MAX), self.club], |r| r.get(0))?)
    }
}

impl Do for GetItem {
    fn run(self, ask: &Ask) -> Res<(Item, Vec<Comment>)> {
        let me = ask.me()?;
        let item = ask.item(&self.id)?;
        let rows = ask.all(
            "SELECT id, person, at, text FROM comments c WHERE item=?2 AND hidden=0
             AND NOT EXISTS(SELECT 1 FROM blocks b WHERE (b.who=c.person AND b.whom=?1) OR (b.who=?1 AND b.whom=c.person))
             ORDER BY at, id LIMIT 500",
            params![me, self.id],
            |r| Ok((r.get::<_, i64>(1)?, Comment { id: r.get(0)?, at_ms: r.get(2)?, text: r.get(3)?, ..Comment::default() })),
        )?;
        let comments = rows
            .into_iter()
            .map(|(by, c)| Ok(Comment { by: ask.person(by)?, mine: by == me, can_delete: by == me || item.by.me, ..c }))
            .collect::<Res<_>>()?;
        Ok((item, comments))
    }
}

impl Do for GetTrack {
    fn run(self, ask: &Ask) -> Res<Track> {
        ask.me()?;
        ask.track(&self.id)
    }
}

impl Ask<'_> {
    pub fn track(&self, id: &str) -> Res<Track> {
        let item = self.item(id)?;
        let start_ms = item.activity.map_or(item.at_ms, |a| a.start_ms);
        Ok(Track { id: id.into(), person: item.by.shown, start_ms, points: self.points(id)? })
    }
}

impl Do for GetTogether {
    fn run(self, ask: &Ask) -> Res<Vec<Track>> {
        let me = ask.me()?;
        let sql =
            format!("SELECT i.id FROM together t JOIN items i ON i.id=t.other WHERE t.item=?2 AND {VISIBLE} LIMIT 30");
        let others = ask.all(&sql, params![me, self.id], |r| r.get::<_, String>(0))?;
        std::iter::once(&self.id).chain(&others).map(|id| ask.track(id)).collect()
    }
}

impl Do for LeaveTogether {
    fn run(self, ask: &Ask) -> Res<()> {
        if ask.owner_of(&self.id)? != ask.me()? {
            return no(Why::NotAllowed, "This is not yours.");
        }
        ask.put("DELETE FROM together WHERE item=?1 OR other=?1", [&self.id]).map(|_| ())
    }
}

impl Do for MuteItem {
    fn run(self, ask: &Ask) -> Res<()> {
        let me = ask.me()?;
        ask.owner_of(&self.id)?;
        let sql = if self.on {
            "INSERT OR IGNORE INTO muted_items(who, item) VALUES(?,?)"
        } else {
            "DELETE FROM muted_items WHERE who=? AND item=?"
        };
        ask.put(sql, params![me, self.id]).map(|_| ())
    }
}

impl Do for Cheer {
    fn run(self, ask: &Ask) -> Res<u32> {
        let me = ask.me()?;
        ask.owner_of(&self.id)?;
        let sql = if self.on {
            "INSERT OR IGNORE INTO cheers(item, person, at) VALUES(?,?,?)"
        } else {
            "DELETE FROM cheers WHERE item=? AND person=? AND ?!=0"
        };
        ask.put(sql, params![self.id, me, ask.now])?;
        ask.one("SELECT COUNT(*) FROM cheers WHERE item=?", [&self.id])
    }
}

impl Do for Cheers {
    fn run(self, ask: &Ask) -> Res<Vec<Person>> {
        let me = ask.me()?;
        ask.owner_of(&self.id)?;
        ask.people(ask.all(
            "SELECT person FROM cheers c WHERE item=?2
             AND NOT EXISTS(SELECT 1 FROM blocks b WHERE (b.who=c.person AND b.whom=?1) OR (b.who=?1 AND b.whom=c.person)) LIMIT 200",
            params![me, self.id],
            |r| r.get(0),
        )?)
    }
}

impl Do for Say {
    fn run(self, ask: &Ask) -> Res<Comment> {
        let me = ask.me()?;
        ask.owner_of(&self.id)?;
        let (id, text) = (new_id(), needed(&self.text, LONG)?);
        ask.put(
            "INSERT INTO comments(id, item, person, at, text) VALUES(?,?,?,?,?)",
            params![id, self.id, me, ask.now, text],
        )?;
        for name in called(&text).into_iter().take(20) {
            ask.put(
                "INSERT INTO called(comment, person) SELECT ?, id FROM people WHERE name=? AND id!=?",
                params![id, name, me],
            )?;
        }
        Ok(Comment { id, by: ask.person(me)?, at_ms: ask.now, text, mine: true, can_delete: true })
    }
}

impl Do for Unsay {
    fn run(self, ask: &Ask) -> Res<()> {
        // By the writer, or by whom the item belongs to.
        ask.put(
            "DELETE FROM comments WHERE id=?1 AND (person=?2 OR EXISTS(SELECT 1 FROM items i WHERE i.id=comments.item AND i.person=?2))",
            params![self.id, ask.me()?],
        )
        .map(|_| ())
    }
}

impl Do for GetItemPicture {
    fn run(self, ask: &Ask) -> Res<Option<String>> {
        ask.me()?;
        ask.owner_of(&self.id)?;
        ask.db.query_row("SELECT data FROM pictures WHERE item=?", [&self.id], |r| r.get(0)).optional().fine()
    }
}

/// What others did with what belongs to `?1`, and when, leaving out those who are muted.
const NEWS: &str = "WITH news(kind, person, at, item, text) AS (
   SELECT CASE WHEN i.person=?1 THEN 'comment' ELSE 'called' END, c.person, c.at, c.item, c.text
     FROM comments c JOIN items i ON i.id=c.item
     WHERE c.hidden=0 AND (i.person=?1 OR EXISTS(SELECT 1 FROM called x WHERE x.comment=c.id AND x.person=?1)) AND {VISIBLE}
   UNION ALL SELECT 'cheer', c.person, c.at, c.item, COALESCE(json_extract(i.activity,'$.name'), i.text)
     FROM cheers c JOIN items i ON i.id=c.item WHERE i.person=?1 AND i.hidden=0
   UNION ALL SELECT CASE WHEN ok THEN 'follows' ELSE 'asks' END, who, at, NULL, '' FROM follows WHERE whom=?1)
 SELECT kind, person, at, item, text FROM news n WHERE person!=?1
   AND NOT EXISTS(SELECT 1 FROM mutes m WHERE m.who=?1 AND m.whom=n.person)
   AND NOT EXISTS(SELECT 1 FROM muted_items m WHERE m.who=?1 AND m.item=n.item)
   AND NOT EXISTS(SELECT 1 FROM blocks b WHERE (b.who=n.person AND b.whom=?1) OR (b.who=?1 AND b.whom=n.person))
   AND NOT EXISTS(SELECT 1 FROM people z WHERE z.id=n.person AND z.closed=1)";

impl Ask<'_> {
    pub fn unread_news(&self, me: i64) -> Res<u32> {
        let news = NEWS.replace("{VISIBLE}", VISIBLE);
        self.one(&format!("SELECT COUNT(*) FROM ({news}) WHERE at>(SELECT news FROM people WHERE id=?1)"), [me])
    }
}

impl Do for GetNews {
    fn run(self, ask: &Ask) -> Res<Vec<News>> {
        let me = ask.me()?;
        let sql = format!("{} ORDER BY at DESC LIMIT 100", NEWS.replace("{VISIBLE}", VISIBLE));
        let rows = ask.all(&sql, [me], |r| {
            let kind = unword(&r.get::<_, String>(0)?);
            Ok((
                r.get::<_, i64>(1)?,
                News { kind, at_ms: r.get(2)?, item: r.get(3)?, text: r.get(4)?, ..News::default() },
            ))
        })?;
        ask.put("UPDATE people SET news=? WHERE id=?", [ask.now, me])?;
        rows.into_iter().map(|(by, n)| Ok(News { by: ask.person(by)?, ..n })).collect()
    }
}
