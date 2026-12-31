// SPDX-License-Identifier: Apache-2.0
//! Segments with their leaderboards, and the shared heatmap.

use crate::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    track::Point,
    Sport,
};
use paceborne_route::{possible::possible, segment::Segment as Way};
use paceborne_social::*;
use std::collections::HashSet;

const DAY: i64 = 86_400_000;
/// Degrees around a segment in which a track can pass it.
const MARGIN: f64 = 0.001;
const LONGEST: f64 = 100_000.0;

/// Runs and walks share their segments, and so do rides without a motor.
fn alike(a: Sport, b: Sport) -> bool {
    let foot = |s: Sport| s.is_run() || s.is_walk();
    let ride = |s: Sport| s.is_ride() && s != Sport::EBike;
    a == b || (foot(a) && foot(b)) || (ride(a) && ride(b))
}

fn as_points(spots: &[Spot]) -> Vec<Point> {
    spots
        .iter()
        .map(|s| Point {
            t: (f64::from(s.t) * 1000.0) as u32,
            pos: Some(Pos { lat: s.lat, lon: s.lon }),
            alt: s.alt,
            dist: f64::from(s.d),
            heart: s.heart,
            moving: true,
            ..Point::default()
        })
        .collect()
}

fn around(spots: &[Spot]) -> Option<Bounds> {
    Bounds::of(spots.iter().map(|s| Pos { lat: s.lat, lon: s.lon }))
}

fn best(line: &[Pos], sport: Sport, points: &[Point]) -> Option<f64> {
    let way = Way::from_line("", "", sport, line)?;
    let height = |t: u32| points.get(points.partition_point(|p| p.t < t)).and_then(|p| p.alt).map(f64::from);
    way.efforts(points)
        .into_iter()
        .filter(|e| {
            let rise = height(e.to).zip(height(e.from)).map_or(0.0, |(to, from)| to - from);
            possible(sport, way.meters, rise, e.seconds)
        })
        .map(|e| e.seconds)
        .min_by(f64::total_cmp)
}

fn wide(b: Bounds, most: f64) -> Res<()> {
    let good =
        [b.south, b.west, b.north, b.east].iter().all(|v| v.is_finite()) && b.north >= b.south && b.east >= b.west;
    if !good || b.north - b.south > most || b.east - b.west > most {
        return no(Why::Wrong, "Zoom in: this part of the map is too large.");
    }
    Ok(())
}

impl Ask<'_> {
    /// Finds the segments that a new track passes.
    pub fn time_segments(&self, item: &str, person: i64, sport: Sport, start: i64, spots: &[Spot]) -> Res<()> {
        let Some(b) = around(spots) else { return Ok(()) };
        let near = self.all(
            "SELECT id, sport, line FROM segments WHERE dangerous=0 AND south>=? AND north<=? AND west>=? AND east<=? LIMIT 2000",
            params![b.south - MARGIN, b.north + MARGIN, b.west - MARGIN, b.east + MARGIN],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
        )?;
        let points = as_points(spots);
        for (id, of, line) in near {
            if !Sport::from_key(&of).is_some_and(|of| alike(of, sport)) {
                continue;
            }
            if let Some(seconds) = best(&unjson::<Vec<Pos>>(&line), sport, &points) {
                self.put(
                    "INSERT OR REPLACE INTO efforts(segment, item, person, seconds, at) VALUES(?,?,?,?,?)",
                    params![id, item, person, seconds, start],
                )?;
            }
        }
        Ok(())
    }

    /// Puts the cells of a track into the shared heatmap.
    pub fn warm(&self, item: &str, spots: &[Spot]) -> Res<()> {
        let cells: HashSet<(i32, i32)> =
            spots.iter().map(|s| ((s.lat / HEAT).floor() as i32, (s.lon / HEAT).floor() as i32)).collect();
        for (y, x) in cells {
            self.put("INSERT OR IGNORE INTO heat(y, x, item) VALUES(?,?,?)", params![y, x, item])?;
        }
        Ok(())
    }

    fn segment(&self, id: &str) -> Res<Segment> {
        let me = self.who.unwrap_or(-1);
        let sql = format!(
            "SELECT name, sport, line, meters, up, dangerous,
             (SELECT COUNT(DISTINCT e.person) FROM efforts e JOIN items i ON i.id=e.item WHERE e.segment=s.id AND {VISIBLE}),
             (SELECT MIN(e.seconds) FROM efforts e JOIN items i ON i.id=e.item WHERE e.segment=s.id AND {VISIBLE}),
             (SELECT MIN(e.seconds) FROM efforts e WHERE e.segment=s.id AND e.person=?1)
             FROM segments s WHERE s.id=?2"
        );
        self.db
            .prepare_cached(&sql)
            .and_then(|mut q| {
                q.query_row(params![me, id], |r| {
                    Ok(Segment {
                        id: id.into(),
                        name: r.get(0)?,
                        sport: Sport::from_key(&r.get::<_, String>(1)?).unwrap_or_default(),
                        line: unjson(&r.get::<_, String>(2)?),
                        meters: r.get(3)?,
                        up: r.get(4)?,
                        dangerous: r.get(5)?,
                        people: r.get(6)?,
                        best_s: r.get(7)?,
                        mine_s: r.get(8)?,
                        regular: None,
                    })
                })
            })
            .fine()
    }

    fn my_segment(&self, id: &str) -> Res<()> {
        let me = self.me()?;
        if self.one::<Option<i64>>("SELECT person FROM segments WHERE id=?", [id])? != Some(me) && !self.is_owner() {
            return no(Why::NotAllowed, "This is for whoever made the segment.");
        }
        Ok(())
    }
}

impl Do for AddSegment {
    fn run(self, ask: &Ask) -> Res<Segment> {
        let me = ask.me()?;
        let name = needed(&self.name, SHORT)?;
        if self.line.len() > MOST_POINTS || self.line.iter().any(|p| !p.is_valid()) {
            return no(Why::Wrong, "The line is damaged or too long.");
        }
        let Some(way) = Way::from_line("", &name, self.sport, &self.line).filter(|w| w.meters <= LONGEST) else {
            return no(Why::Wrong, "A segment is between 100 m and 100 km long.");
        };
        let Some(b) = Bounds::of(way.line.iter().copied()) else {
            return no(Why::Wrong, "The line is empty.");
        };
        let id = new_id();
        ask.put(
            "INSERT INTO segments(id, person, name, sport, line, meters, up, south, west, north, east) VALUES(?,?,?,?,?,?,?,?,?,?,?)",
            params![id, me, name, self.sport.key(), json(&way.line), way.meters, self.up.filter(|u| u.is_finite()), b.south, b.west, b.north, b.east],
        )?;
        // What was shared before counts too.
        let old = ask.all(
            "SELECT id, person, sport, start FROM items WHERE activity IS NOT NULL AND (seen!='me' OR club IS NOT NULL) ORDER BY start DESC LIMIT 2000",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?)),
        )?;
        for (item, person, sport, start) in old {
            if !Sport::from_key(&sport).is_some_and(|s| alike(s, self.sport)) {
                continue;
            }
            let spots = ask.points(&item)?;
            let holds = around(&spots).is_some_and(|t| {
                t.south - MARGIN <= b.south
                    && t.north + MARGIN >= b.north
                    && t.west - MARGIN <= b.west
                    && t.east + MARGIN >= b.east
            });
            if let Some(seconds) = holds.then(|| best(&way.line, self.sport, &as_points(&spots))).flatten() {
                ask.put(
                    "INSERT OR REPLACE INTO efforts(segment, item, person, seconds, at) VALUES(?,?,?,?,?)",
                    params![id, item, person, seconds, start],
                )?;
            }
        }
        ask.segment(&id)
    }
}

impl Do for Segments {
    fn run(self, ask: &Ask) -> Res<Vec<Segment>> {
        ask.me()?;
        wide(self.within, 2.0)?;
        let b = self.within;
        let ids = ask.all(
            "SELECT id FROM segments WHERE south<=?2 AND north>=?1 AND west<=?4 AND east>=?3 LIMIT 300",
            [b.south, b.north, b.west, b.east],
            |r| r.get::<_, String>(0),
        )?;
        let mut all = ids.iter().map(|id| ask.segment(id)).collect::<Res<Vec<_>>>()?;
        all.retain(|s| self.sport.is_none_or(|sport| alike(sport, s.sport)));
        all.sort_by_key(|s| std::cmp::Reverse(s.people));
        Ok(all)
    }
}

impl Do for GetSegment {
    fn run(self, ask: &Ask) -> Res<(Segment, Vec<Place>)> {
        use chrono::Datelike as _;
        let me = ask.me()?;
        if let Some(club) = &self.club {
            ask.member(club)?;
        }
        let mut segment = ask.segment(&self.id)?;
        // Once is no habit. With as many visits, whoever was here last leads.
        let sql = format!(
            "SELECT e.person, COUNT(*), MAX(e.at) FROM efforts e JOIN items i ON i.id=e.item
             WHERE e.segment=?2 AND e.at>=?3 AND {VISIBLE}
             GROUP BY e.person HAVING COUNT(*)>1 ORDER BY 2 DESC, 3 DESC LIMIT 1"
        );
        segment.regular = ask.places(&sql, params![me, self.id, ask.now - 90 * DAY])?.pop();
        let year = chrono::DateTime::from_timestamp_millis(ask.now).map_or(2026, |d| d.year());
        let sql = format!(
            "SELECT e.person, MIN(e.seconds), e.at, e.item FROM efforts e JOIN items i ON i.id=e.item JOIN people p ON p.id=e.person
             WHERE e.segment=?2 AND e.at>=?3 AND {VISIBLE}
             AND (?4=0 OR e.person=?1 OR EXISTS(SELECT 1 FROM follows f WHERE f.who=?1 AND f.whom=e.person AND f.ok=1))
             AND (?5 IS NULL OR EXISTS(SELECT 1 FROM club_people c WHERE c.club=?5 AND c.person=e.person AND c.role!='asks'))
             AND (?6 IS NULL OR p.sex=?6)
             AND (?7 IS NULL OR ?8-p.born BETWEEN ?7 AND ?7+9)
             AND (?9 IS NULL OR p.heavy=?9)
             GROUP BY e.person ORDER BY 2, 3 LIMIT 500"
        );
        let places = ask.places(
            &sql,
            params![
                me,
                self.id,
                self.since_ms.unwrap_or(0),
                self.among == Among::Followed,
                self.club,
                self.sex.map(|s| word(&s)),
                self.age,
                year,
                self.weight
            ],
        )?;
        Ok((segment, places))
    }
}

impl Do for SetDangerous {
    fn run(self, ask: &Ask) -> Res<()> {
        ask.me()?;
        // Everybody may warn. Only its maker or the owner of the server takes a warning back.
        if !self.on {
            ask.my_segment(&self.id)?;
        }
        if ask.put("UPDATE segments SET dangerous=? WHERE id=?", params![self.on, self.id])? == 0 {
            return no(Why::NotFound, "This segment is gone.");
        }
        if self.on {
            ask.put("DELETE FROM efforts WHERE segment=?", [&self.id])?;
        }
        Ok(())
    }
}

impl Do for EndSegment {
    fn run(self, ask: &Ask) -> Res<()> {
        ask.my_segment(&self.id)?;
        ask.put("DELETE FROM segments WHERE id=?", [&self.id]).map(|_| ())
    }
}

impl Do for Heat {
    fn run(self, ask: &Ask) -> Res<Vec<(i32, i32, u32)>> {
        ask.me()?;
        wide(self.within, 0.5)?;
        let cell = |v: f64| (v / HEAT).floor() as i32;
        let b = self.within;
        let since = self.days.map_or(0, |d| ask.now - i64::from(d) * DAY);
        // People count, not outings: one person who runs there daily stays unseen.
        ask.all(
            "SELECT h.y, h.x, COUNT(DISTINCT i.person) FROM heat h JOIN items i ON i.id=h.item
             WHERE h.y BETWEEN ? AND ? AND h.x BETWEEN ? AND ? AND i.hidden=0 AND i.start>=? AND (?6 IS NULL OR i.sport=?6)
             GROUP BY h.y, h.x HAVING COUNT(DISTINCT i.person)>=?7 LIMIT 60000",
            params![cell(b.south), cell(b.north), cell(b.west), cell(b.east), since, self.sport.map(|s| s.key()), CROWD],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }
}
