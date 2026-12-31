// SPDX-License-Identifier: Apache-2.0
//! Challenges and the week of friends.

use crate::*;
use paceborne_social::*;

const DAY: i64 = 86_400_000;

/// The missions that were finished on an activity.
const TOLD: &str = "JOIN json_each(i.activity, '$.missions') t";

impl Ask<'_> {
    /// Rows of person, value, time and maybe item, the best first. Equal values share a rank.
    pub fn places(&self, sql: &str, with: impl rusqlite::Params) -> Res<Vec<Place>> {
        let rows = self.all(sql, with, |r| {
            let item = if r.as_ref().column_count() > 3 { r.get::<_, Option<String>>(3)? } else { None };
            Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?, r.get::<_, i64>(2)?, item))
        })?;
        let mut places: Vec<Place> = Vec::new();
        for (i, (person, value, at_ms, item)) in rows.into_iter().enumerate() {
            let rank = places.last().filter(|p| p.value == value).map_or(i as u32 + 1, |p| p.rank);
            places.push(Place { rank, person: self.person(person)?, value, at_ms, item });
        }
        Ok(places)
    }

    fn challenge(&self, id: &str) -> Res<Challenge> {
        let (person, club, seen, body) = self
            .db
            .prepare_cached("SELECT person, club, seen, body FROM challenges WHERE id=?")
            .and_then(|mut q| {
                q.query_row([id], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        unword::<Seen>(&r.get::<_, String>(2)?),
                        r.get::<_, String>(3)?,
                    ))
                })
            })
            .fine()?;
        let joined = self.has("SELECT 1 FROM challengers WHERE challenge=? AND person=?", params![id, self.who])?;
        if !joined && !self.may_see(person, seen, club.as_deref())? {
            return no(Why::NotFound, "This is not there, or not for you.");
        }
        Ok(Challenge {
            id: id.into(),
            by: self.person(person)?,
            club: club.map(|c| self.club(&c)).transpose()?,
            people: self.one("SELECT COUNT(*) FROM challengers WHERE challenge=?", [id])?,
            joined,
            seen,
            ..unjson(&body)
        })
    }

    fn my_challenge(&self, id: &str) -> Res<()> {
        if self.one::<i64>("SELECT person FROM challenges WHERE id=?", [id])? != self.me()? {
            return no(Why::NotAllowed, "This is not yours.");
        }
        Ok(())
    }
}

impl Do for Challenges {
    fn run(self, ask: &Ask) -> Res<Vec<Challenge>> {
        ask.me()?;
        let ids =
            ask.all("SELECT id FROM challenges WHERE ends>? ORDER BY ends LIMIT 500", [ask.now - 30 * DAY], |r| {
                r.get::<_, String>(0)
            })?;
        let mut all = Vec::new();
        for id in ids {
            match ask.challenge(&id) {
                Ok(c) => all.push(c),
                Err(e) if e.why == Why::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(all)
    }
}

impl Do for SetChallenge {
    fn run(self, ask: &Ask) -> Res<Challenge> {
        let me = ask.me()?;
        let club = ask.to_club(self.club)?;
        let c = self.challenge;
        if c.to_ms <= c.from_ms || c.to_ms - c.from_ms > 366 * DAY || c.from_ms < ask.now - 31 * DAY {
            return no(Why::Wrong, "The days are not right. A challenge lasts a year at most.");
        }
        let good = |v: Option<f64>| v.is_some_and(|v| v.is_finite() && v > 0.0);
        if (c.aim == Aim::Fastest && !good(c.meters)) || (c.aim == Aim::Together && !good(c.goal)) {
            return no(Why::Wrong, "The distance or the goal is missing.");
        }
        if (c.aim == Aim::Season) != (1..=100).contains(&c.missions.len()) {
            return no(Why::Wrong, "The missions of the season are missing.");
        }
        let body = Challenge {
            title: needed(&c.title, SHORT)?,
            text: text(&c.text, LONG)?,
            aim: c.aim,
            sports: c.sports,
            meters: c.meters,
            goal: c.goal,
            missions: c.missions.iter().map(|m| needed(m, SHORT)).collect::<Res<_>>()?,
            from_ms: c.from_ms,
            to_ms: c.to_ms,
            ..Challenge::default()
        };
        let id = if c.id.is_empty() { new_id() } else { c.id };
        if ask.has("SELECT 1 FROM challenges WHERE id=?", [&id])? {
            ask.my_challenge(&id)?;
            ask.put(
                "UPDATE challenges SET ends=?2, seen=?3, body=?4 WHERE id=?1",
                params![id, body.to_ms, word(&c.seen), json(&body)],
            )?;
        } else {
            ask.put(
                "INSERT INTO challenges(id, person, club, ends, seen, body) VALUES(?,?,?,?,?,?)",
                params![id, me, club, body.to_ms, word(&c.seen), json(&body)],
            )?;
            ask.put("INSERT INTO challengers(challenge, person) VALUES(?,?)", params![id, me])?;
        }
        ask.challenge(&id)
    }
}

impl Do for JoinChallenge {
    fn run(self, ask: &Ask) -> Res<()> {
        let me = ask.me()?;
        ask.challenge(&self.id)?;
        let sql = if self.on {
            "INSERT OR IGNORE INTO challengers(challenge, person) VALUES(?,?)"
        } else {
            "DELETE FROM challengers WHERE challenge=? AND person=?"
        };
        ask.put(sql, params![self.id, me]).map(|_| ())
    }
}

impl Do for GetBoard {
    fn run(self, ask: &Ask) -> Res<(Challenge, Vec<Place>)> {
        let me = ask.me()?;
        let c = ask.challenge(&self.id)?;
        let (value, order) = match c.aim {
            Aim::MostDistance | Aim::Together => ("SUM(i.meters)", "DESC"),
            Aim::MostTime => ("SUM(i.moving)", "DESC"),
            Aim::MostAscent => ("SUM(COALESCE(i.ascent,0))", "DESC"),
            Aim::MostActivities => ("CAST(COUNT(*) AS REAL)", "DESC"),
            Aim::MostEffort => ("SUM(COALESCE(i.effort,0))", "DESC"),
            Aim::Longest => ("MAX(i.meters)", "DESC"),
            // The whole activity at its own speed over the distance.
            Aim::Fastest => ("MIN(i.moving*?6/i.meters)", "ASC"),
            Aim::Season => ("CAST(COUNT(DISTINCT t.value) AS REAL)", "DESC"),
        };
        // An activity with several missions stands in the list once for each of them.
        let told = if c.aim == Aim::Season { TOLD } else { "" };
        let enough = if c.aim == Aim::Fastest { "AND i.meters>=?6" } else { "AND ?6=?6" };
        let counts =
            if c.aim == Aim::Season { "AND t.value IN (SELECT value FROM json_each(?7))" } else { "AND ?7=?7" };
        let sql = format!(
            "SELECT i.person, {value}, MAX(i.start) FROM items i JOIN challengers m ON m.challenge=?2 AND m.person=i.person {told}
             WHERE i.start BETWEEN ?3 AND ?4 AND i.activity IS NOT NULL AND (?5='[]' OR EXISTS(SELECT 1 FROM json_each(?5) s WHERE s.value=i.sport))
             {enough} AND {VISIBLE} {counts} GROUP BY i.person ORDER BY 2 {order}, 3 LIMIT 500"
        );
        let sports: Vec<&str> = c.sports.iter().map(|s| s.key()).collect();
        let places = ask.places(
            &sql,
            params![me, self.id, c.from_ms, c.to_ms, json(&sports), c.meters.unwrap_or(0.0), json(&c.missions)],
        )?;
        Ok((c, places))
    }
}

impl Do for GetTold {
    fn run(self, ask: &Ask) -> Res<Vec<Told>> {
        let me = ask.me()?;
        let c = ask.challenge(&self.id)?;
        let sql = format!(
            "SELECT t.value, i.person, i.start, i.id FROM items i JOIN challengers m ON m.challenge=?2 AND m.person=i.person {TOLD}
             WHERE i.start BETWEEN ?3 AND ?4 AND {VISIBLE} AND t.value IN (SELECT value FROM json_each(?5)) ORDER BY i.start"
        );
        let rows = ask.all(&sql, params![me, self.id, c.from_ms, c.to_ms, json(&c.missions)], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?))
        })?;
        let mut all: Vec<Told> = Vec::new();
        for (mission, person, at_ms, item) in rows {
            if all.iter().all(|t| t.mission != mission) {
                all.push(Told { mission, by: ask.person(person)?, at_ms, item });
            }
        }
        Ok(all)
    }
}

impl Do for EndChallenge {
    fn run(self, ask: &Ask) -> Res<()> {
        ask.my_challenge(&self.id)?;
        ask.put("DELETE FROM challenges WHERE id=?", [&self.id]).map(|_| ())
    }
}

fn is_monday(day: &str) -> Res<()> {
    use chrono::Datelike as _;
    match day.parse::<chrono::NaiveDate>() {
        Ok(d) if d.weekday() == chrono::Weekday::Mon && day.len() == 10 => Ok(()),
        _ => no(Why::Wrong, "This is not the Monday of a week."),
    }
}

impl Do for SetWeek {
    fn run(self, ask: &Ask) -> Res<()> {
        let me = ask.me()?;
        is_monday(&self.monday)?;
        let w = self.week;
        if w == Week::default() {
            return ask.put("DELETE FROM weeks WHERE person=? AND monday=?", params![me, self.monday]).map(|_| ());
        }
        ask.put(
            "INSERT INTO weeks(person, monday, steps, meters, effort) VALUES(?,?,?,?,?)
             ON CONFLICT DO UPDATE SET steps=excluded.steps, meters=excluded.meters, effort=excluded.effort",
            params![me, self.monday, w.steps, w.meters, w.effort],
        )
        .map(|_| ())
    }
}

impl Do for Weeks {
    fn run(self, ask: &Ask) -> Res<Vec<WeekPlace>> {
        let me = ask.me()?;
        is_monday(&self.monday)?;
        // Only those who also show me theirs because I follow them, and me.
        let rows = ask.all(
            "SELECT person, steps, meters, effort FROM weeks w WHERE monday=?2 AND (person=?1
             OR EXISTS(SELECT 1 FROM follows f WHERE f.who=?1 AND f.whom=w.person AND f.ok=1)) ORDER BY steps DESC LIMIT 500",
            params![me, self.monday],
            |r| Ok((r.get::<_, i64>(0)?, Week { steps: r.get(1)?, meters: r.get(2)?, effort: r.get(3)? })),
        )?;
        rows.into_iter().map(|(p, week)| Ok(WeekPlace { person: ask.person(p)?, week })).collect()
    }
}
