// SPDX-License-Identifier: Apache-2.0
use crate::{diary, Result, Store};
use paceborne_core::floors::Climbed;
use paceborne_diary::other;
use paceborne_health::{connect::Batch, counter, History, Kind, Reading, Sleep, Span};
use rusqlite::{params, Connection, OptionalExtension as _, Row};
use std::{
    fs,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    path::Path,
};

/// Changes with the readings of one kind and origin on a day.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Mark {
    /// Since 1970, by world time.
    pub day: i64,
    pub all: u64,
}

fn reading(r: &Row) -> rusqlite::Result<Option<Reading>> {
    let Some(kind) = Kind::from_key(&r.get::<_, String>(0)?) else { return Ok(None) };
    Ok(Some(Reading {
        kind,
        start_ms: r.get(1)?,
        end_ms: r.get(2)?,
        value: r.get(3)?,
        value2: r.get(4)?,
        source: r.get(5)?,
        origin: r.get(6)?,
        device: r.get(7)?,
        record: r.get(8)?,
    }))
}

/// A quarter of an hour in milliseconds.
const QUARTER: i64 = 900_000;
const COLUMNS: &str = "kind, start_ms, end_ms, value, value2, source, origin, device, record";

pub(crate) fn insert(db: &Connection, r: &Reading) -> Result {
    db.prepare_cached(&format!(
        "INSERT OR REPLACE INTO reading ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
    ))?
    .execute(params![
        r.kind.key(),
        r.start_ms,
        r.end_ms,
        r.value,
        r.value2,
        r.source,
        r.origin,
        r.device,
        r.record
    ])?;
    Ok(())
}

/// The floors of a recording, for each quarter of an hour. Saving it again replaces them.
pub(crate) fn save_floors(db: &Connection, activity: &str, floors: &[Climbed]) -> Result {
    for part in floors.chunk_by(|a, b| a.ms / QUARTER == b.ms / QUARTER) {
        let (first, last) = (part[0].ms, part[part.len() - 1].ms);
        insert(
            db,
            &Reading {
                kind: Kind::Floors,
                start_ms: first,
                end_ms: last,
                value: part.iter().map(|c| f64::from(c.floors)).sum(),
                value2: None,
                source: "recording".into(),
                origin: "paceborne".into(),
                device: String::new(),
                record: format!("floors-{activity}-{}", first / QUARTER),
            },
        )?;
    }
    Ok(())
}

/// Where the step counter of the phone was.
pub const COUNTER: &str = "steps.json";

/// So many rows are written at once, in a few hundredths of a second on a phone.
const PIECE: usize = 500;
const PAUSE: std::time::Duration = std::time::Duration::from_millis(3);

impl Store {
    /// Takes in what the step sensor of the phone shows. True when there are new steps. Where it was is kept
    /// in `dir` and not in the database, which may come from a copy of another phone.
    pub fn count_steps(&self, dir: &Path, look: counter::Look) -> Result<bool> {
        let file = dir.join(COUNTER);
        let last = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<counter::Count>(&bytes).ok());
        let (next, record) = counter::counted(last, look);
        let record = record.filter(|_| last.is_none_or(|l| l.total != look.total));
        if let Some(record) = &record {
            insert(&self.db, record)?;
        }
        let part = dir.join("steps.part");
        fs::write(&part, serde_json::to_vec(&next)?)?;
        fs::rename(part, file)?;
        Ok(record.is_some())
    }

    /// Stores what a source sent. The same record again replaces the old one. A large batch is written
    /// in short pieces, so that the screen and the recording never wait long for it. When it fails in
    /// between, the source has to send all of it again, which does no harm.
    pub fn save_batch(&mut self, batch: &Batch) -> Result {
        self.pieces(&batch.deleted, |tx, record| {
            tx.prepare_cached("DELETE FROM reading WHERE record = ?1")?.execute([record])?;
            tx.prepare_cached("DELETE FROM sleep WHERE record = ?1")?.execute([record])?;
            tx.prepare_cached(
                "UPDATE activity SET deleted = 1, deleted_ms = CAST(strftime('%s', 'now') AS INTEGER) * 1000
                 WHERE id IN ('hc-' || ?1, 'hk-' || ?1) AND deleted = 0",
            )?
            .execute([record])?;
            diary::forget(tx, &format!("phone-{record}"))?;
            Ok(())
        })?;
        let mut last = "";
        self.pieces(&batch.readings, |tx, r| {
            // A changed record can begin at another time, and has other minutes then.
            if r.source == paceborne_health::connect::SOURCE && r.record != last && !r.record.is_empty() {
                tx.prepare_cached("DELETE FROM reading WHERE record = ?1")?.execute([&r.record])?;
                last = &r.record;
            }
            insert(tx, r)
        })?;
        let tx = self.db.transaction()?;
        for s in &batch.sleeps {
            tx.execute(
                "INSERT OR REPLACE INTO sleep (record, start_ms, end_ms, json) VALUES (?1, ?2, ?3, ?4)",
                params![s.record, s.start_ms, s.end_ms, serde_json::to_string(s)?],
            )?;
        }
        for (activity, points) in &batch.activities {
            // What the person deleted or changed here does not come back with the next read.
            let gone: Option<bool> = tx
                .query_row("SELECT deleted <> 0 FROM activity WHERE id = ?1", [&activity.id], |r| r.get(0))
                .optional()?;
            if gone == Some(true) {
                continue;
            }
            // The route comes in a second read and must not be lost by a third one without it.
            let known: Option<i64> = tx
                .query_row("SELECT length(data) FROM track WHERE activity = ?1", [&activity.id], |r| r.get(0))
                .optional()?;
            if points.is_empty() && known.is_some_and(|n| n > 8) {
                continue;
            }
            crate::Borrowed(&tx).insert(activity, points)?;
        }
        // What the person changed or deleted here stays that way.
        let meals = batch
            .meals
            .iter()
            .map(|(record, m)| other::meal(format!("phone-{record}"), m, m.offset_min.unwrap_or_default()));
        let calm = batch.calm.iter().map(|c| {
            let minutes = (c.end_ms - c.start_ms) as f64 / 60_000.0;
            other::calm(format!("phone-{}", c.record), c.start_ms, c.offset_min, minutes, &c.title)
        });
        diary::add_new(&tx, &meals.chain(calm).collect::<Vec<_>>())?;
        let signs = batch.signs.iter().map(|s| (s.clone(), s.offset_min.unwrap_or_default()));
        diary::add_cycle(&tx, &other::days("phone", signs))?;
        tx.commit()?;
        Ok(())
    }

    fn pieces<'a, T>(&mut self, all: &'a [T], mut write: impl FnMut(&Connection, &'a T) -> Result) -> Result {
        for (i, piece) in all.chunks(PIECE).enumerate() {
            if i > 0 {
                // Whoever waits for its turn to write gets it now.
                std::thread::sleep(PAUSE);
            }
            let tx = self.db.transaction()?;
            for one in piece {
                write(&tx, one)?;
            }
            tx.commit()?;
        }
        Ok(())
    }

    pub fn add_reading(&self, r: &Reading) -> Result {
        insert(&self.db, r)
    }

    pub fn add_sleep(&self, s: &Sleep) -> Result {
        self.db.execute(
            "INSERT OR REPLACE INTO sleep (record, start_ms, end_ms, json) VALUES (?1, ?2, ?3, ?4)",
            params![s.record, s.start_ms, s.end_ms, serde_json::to_string(s)?],
        )?;
        Ok(())
    }

    pub fn delete_sleep(&self, record: &str) -> Result {
        self.db.execute("DELETE FROM sleep WHERE record = ?1", [record])?;
        Ok(())
    }

    /// Everything that overlaps the time, oldest first.
    pub fn readings(&self, from_ms: i64, to_ms: i64) -> Result<Vec<Reading>> {
        // No single record is longer than two days, which keeps the search within the index.
        let mut out = Vec::new();
        for kind in Kind::ALL {
            out.extend(self.readings_of(*kind, from_ms, to_ms)?);
        }
        out.sort_by_key(|r| r.start_ms);
        Ok(out)
    }

    pub fn readings_of(&self, kind: Kind, from_ms: i64, to_ms: i64) -> Result<Vec<Reading>> {
        let mut query = self.db.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM reading WHERE kind = ?1 AND start_ms >= ?2 AND start_ms < ?3 AND end_ms >= ?4"
        ))?;
        let rows = query.query_map(params![kind.key(), from_ms - 2 * 86_400_000, to_ms, from_ms], reading)?;
        let mut out = Vec::new();
        for row in rows {
            out.extend(row?);
        }
        Ok(out)
    }

    /// One value for each of the days, which must be in order.
    pub fn history(&self, kind: Kind, days: &[Span], order: &[String]) -> Result<History> {
        let (from, to) = match (days.first(), days.last()) {
            (Some(a), Some(b)) => (a.from_ms, b.to_ms),
            _ => (0, 0),
        };
        Ok(History::new(&self.readings_of(kind, from, to)?, kind, days, order))
    }

    /// Sleeps that ended within the time, oldest first.
    pub fn sleeps(&self, from_ms: i64, to_ms: i64) -> Result<Vec<Sleep>> {
        let mut query =
            self.db.prepare_cached("SELECT json FROM sleep WHERE end_ms > ?1 AND end_ms <= ?2 ORDER BY end_ms")?;
        let rows = query.query_map([from_ms, to_ms], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.extend(serde_json::from_str::<Sleep>(&row?).ok());
        }
        Ok(out)
    }

    /// What tells whether the readings of a day have changed, for the days that begin before the time.
    pub fn reading_marks(&self, kinds: &[Kind], until_ms: i64) -> Result<Vec<Mark>> {
        let mut query = self.db.prepare_cached(
            "SELECT start_ms / 86400000, origin, count(*), sum(value), sum(ifnull(value2, 0)), sum(end_ms - start_ms)
             FROM reading WHERE kind = ?1 AND start_ms < ?2 GROUP BY 1, 2 ORDER BY 1, 2",
        )?;
        let mut out = Vec::new();
        for kind in kinds {
            let rows = query.query_map(params![kind.key(), until_ms], |r| {
                let mut all = DefaultHasher::new();
                (kind.key(), r.get::<_, String>(1)?, r.get::<_, i64>(2)?).hash(&mut all);
                (r.get::<_, f64>(3)?.to_bits(), r.get::<_, f64>(4)?.to_bits(), r.get::<_, i64>(5)?).hash(&mut all);
                Ok(Mark { day: r.get(0)?, all: all.finish() })
            })?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    /// The same for each sleep, with its end, oldest first.
    pub fn sleep_marks(&self) -> Result<Vec<(i64, u64)>> {
        let mut query = self.db.prepare_cached("SELECT end_ms, json FROM sleep ORDER BY end_ms, record")?;
        let rows = query.query_map([], |r| {
            let mut all = DefaultHasher::new();
            r.get::<_, String>(1)?.hash(&mut all);
            Ok((r.get(0)?, all.finish()))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every origin of daily values with the end of its newest record.
    pub fn origins(&self) -> Result<Vec<(String, i64)>> {
        let mut query = self.db.prepare("SELECT origin, max(end_ms) FROM reading GROUP BY origin ORDER BY 2 DESC")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The same for what was sent lately, which is found much sooner. Without anything newer it looks at everything.
    pub fn origins_since(&self, ms: i64) -> Result<Vec<(String, i64)>> {
        let mut query = self.db.prepare_cached(
            "SELECT origin, max(end_ms) FROM reading WHERE kind = ?1 AND start_ms >= ?2 GROUP BY origin",
        )?;
        let mut newest = std::collections::BTreeMap::new();
        for kind in Kind::ALL {
            let rows =
                query.query_map(params![kind.key(), ms], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            for row in rows {
                let (origin, end) = row?;
                let known = newest.entry(origin).or_insert(end);
                *known = end.max(*known);
            }
        }
        if newest.is_empty() {
            return self.origins();
        }
        let mut out: Vec<_> = newest.into_iter().collect();
        out.sort_by_key(|(_, end)| std::cmp::Reverse(*end));
        Ok(out)
    }

    /// For each kind of value, and for `sleep`, who sent it and the end of the newest record.
    pub fn deliveries(&self) -> Result<Vec<(String, String, i64)>> {
        let mut query = self.db.prepare(
            "SELECT kind, origin, max(end_ms) FROM reading GROUP BY kind, origin
             UNION ALL SELECT 'sleep', json_extract(json, '$.origin'), max(end_ms) FROM sleep GROUP BY 2",
        )?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_health::connect::read;

    #[test]
    fn the_step_counter_goes_on_where_it_was() {
        let dir = std::env::temp_dir().join(format!("paceborne-steps-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let store = Store::in_memory().unwrap();
        let min = 60_000;
        let look = |total, at| {
            store.count_steps(&dir, counter::Look { at_ms: at * min, total, boot_ms: 0, boots: 1 }).unwrap()
        };
        assert!(!look(5000, 100) && look(5100, 101) && look(5300, 103) && !look(5300, 104));
        let all = store.readings(0, 200 * min).unwrap();
        assert_eq!((all.len(), all[0].value, all[0].end_ms), (1, 300.0, 103 * min));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn records_are_replaced_and_deleted() {
        let mut store = Store::in_memory().unwrap();
        let steps = |value: u32| {
            read(&format!(
                r#"{{"kind":"steps","records":[{{"id":"a","app":"x","start":0,"end":60000,"value":{value}}}]}}"#
            ))
            .unwrap()
        };
        store.save_batch(&steps(10)).unwrap();
        let marks = store.reading_marks(&[Kind::Steps], 1000).unwrap();
        store.save_batch(&steps(25)).unwrap();
        let all = store.readings(0, 1000).unwrap();
        assert_eq!((all.len(), all[0].value), (1, 25.0));
        assert_eq!(store.origins().unwrap(), [("x".to_string(), 60_000)]);
        assert_eq!(store.origins_since(0).unwrap(), store.origins().unwrap());
        assert_eq!(store.origins_since(1000).unwrap(), store.origins().unwrap(), "nothing newer");
        assert_eq!(store.deliveries().unwrap(), [("steps".to_string(), "x".to_string(), 60_000)]);
        let changed = store.reading_marks(&[Kind::Steps], 1000).unwrap();
        assert_eq!((marks[0].day, changed.len()), (0, 1));
        assert_ne!(marks, changed);
        let gone = read(r#"{"kind":"steps","deleted":["a"]}"#).unwrap();
        store.save_batch(&gone).unwrap();
        assert!(store.readings(0, 1000).unwrap().is_empty());
    }

    #[test]
    fn a_large_batch_is_written_in_pieces_and_a_changed_record_leaves_nothing_behind() {
        let mut store = Store::in_memory().unwrap();
        let heart = |from: usize, minutes: usize| {
            let samples: Vec<_> = (from..from + minutes).map(|i| format!("[{},60]", i * 60_000)).collect();
            let (end, samples) = ((from + minutes) * 60_000, samples.join(","));
            read(&format!(
                r#"{{"kind":"heart","records":[{{"id":"h","app":"x","start":{},"end":{end},"samples":[{samples}]}}]}}"#,
                from * 60_000
            ))
            .unwrap()
        };
        let all = |store: &Store| store.readings_of(Kind::Heart, 0, 86_400_000).unwrap().len();
        store.save_batch(&heart(0, 2 * PIECE + 7)).unwrap();
        assert_eq!(all(&store), 2 * PIECE + 7);
        store.save_batch(&heart(5, 3)).unwrap();
        assert_eq!(all(&store), 3);
    }

    #[test]
    fn values_of_an_unknown_kind_of_source_are_read_like_any_other() {
        let mut store = Store::in_memory().unwrap();
        let text = r#"{"kind":"steps","records":[{"id":"a","app":"x","start":0,"end":60000,"value":10}]}"#;
        store.save_batch(&read(text).unwrap()).unwrap();
        store.db.execute("UPDATE reading SET source = 'a kind of an older version', origin = 'Some name'", []).unwrap();
        let all = store.readings(0, 1000).unwrap();
        assert_eq!((all.len(), all[0].value, all[0].origin.as_str()), (1, 10.0, "Some name"));
        assert_eq!(store.origins().unwrap()[0].0, "Some name");
    }

    #[test]
    fn a_route_that_came_later_stays() {
        let mut store = Store::in_memory().unwrap();
        let text = |route: &str| {
            let head = r#"{"kind":"exercise","records":[{"id":"e","app":"x","start":0,"end":600000,"sport":33,"has_route":true"#;
            read(&format!("{head}{route}}}]}}")).unwrap()
        };
        store.save_batch(&text("")).unwrap();
        assert!(store.points("hc-e").unwrap().is_empty());
        store.save_batch(&text(r#","route":[[0,50.0,8.0,null],[1000,50.001,8.0,null]]"#)).unwrap();
        store.save_batch(&text("")).unwrap();
        assert_eq!(store.points("hc-e").unwrap().len(), 2);
    }
}
