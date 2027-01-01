// SPDX-License-Identifier: Apache-2.0
//! Deleting for good, one kind of data or all of it. Nothing of this comes back from the bin.

use crate::{Result, Store};
use rusqlite::{params_from_iter, Connection};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// With their tracks and photos, the ones in the bin too, and the workouts.
    Activities,
    Photos,
    /// Everything that came from trackers, watches and other apps.
    Measured,
    /// Food, water, weight, mood and everything else that was written down.
    Diary,
    /// Medicines and records.
    Medical,
    Story,
}

impl Part {
    pub const ALL: [Part; 6] =
        [Part::Activities, Part::Photos, Part::Measured, Part::Diary, Part::Medical, Part::Story];

    pub fn name(self) -> &'static str {
        match self {
            Part::Activities => "Activities",
            Part::Photos => "Photos",
            Part::Measured => "Values from trackers and other apps",
            Part::Diary => "The diary",
            Part::Medical => "Medicines and records",
            Part::Story => "Progress in the story",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Part::Activities => "With their ways and photos, the workouts you did, and the ones in the bin",
            Part::Photos => "Of activities and of the body. The activities stay",
            Part::Measured => "Steps, sleep, heart rate and more. Health Connect keeps its own copy",
            Part::Diary => {
                "Food, water, weight and photos of the body, mood, cycle, glucose, blood pressure and doses taken"
            }
            Part::Medical => {
                "The list of medicines, vaccinations, results and other records, heart traces and notices of the watch"
            }
            Part::Story => "Missions done, supplies and the base. Your own missions stay",
        }
    }
}

/// Days from midnight to midnight where the user is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// The start of the first day.
    pub from_ms: i64,
    /// The end of the last day.
    pub to_ms: i64,
    /// The same as `2026-12-31`, for what belongs to a day and not to a moment.
    pub first: String,
    pub last: String,
}

const IN_TIME: &str = "(SELECT id FROM activity WHERE start_ms >= ?1 AND start_ms < ?2)";

/// Workouts that were done, which are no activities for the database.
const WORKOUTS: &str = "FROM item WHERE kind = 'workout-log'";
const IN_TIME_TOO: &str = "AND json_extract(json, '$.start_ms') >= ?1 AND json_extract(json, '$.start_ms') < ?2";
/// The one that runs or was cut off.
const NO_OPEN: &str = "DELETE FROM kv WHERE key = 'workout-open'";

const MEDICAL: [&str; 4] = ["medicine", "record", "rhythm", "trace"];

fn count(db: &Connection, sql: &str) -> Result<u64> {
    Ok(db.query_row(sql, [], |r| r.get::<_, i64>(0))?.unsigned_abs())
}

impl Store {
    /// How many things a part holds.
    pub fn count(&self, part: Part) -> Result<u64> {
        let db = &self.db;
        match part {
            Part::Activities => {
                count(db, &format!("SELECT (SELECT count(*) FROM activity) + (SELECT count(*) {WORKOUTS})"))
            }
            Part::Photos => count(db, "SELECT count(*) FROM photo"),
            Part::Measured => count(db, "SELECT (SELECT count(*) FROM reading) + (SELECT count(*) FROM sleep)"),
            Part::Diary => count(db, "SELECT count(*) FROM entry"),
            Part::Medical => {
                count(db, "SELECT count(*) FROM item WHERE kind IN ('medicine', 'record', 'rhythm', 'trace')")
            }
            Part::Story => Ok(self.story()?.missions.len() as u64),
        }
    }

    pub fn forget(&mut self, part: Part) -> Result {
        let tx = self.db.transaction()?;
        match part {
            // What was worked out from them goes too.
            Part::Activities => {
                tx.execute_batch("DELETE FROM track; DELETE FROM photo WHERE activity <> 'body'; DELETE FROM activity; DELETE FROM item WHERE kind = 'insight';")?;
                tx.execute(&format!("DELETE {WORKOUTS}"), [])?;
                tx.execute(NO_OPEN, [])?;
            }
            Part::Photos => tx.execute_batch("DELETE FROM photo;")?,
            Part::Measured => tx.execute_batch("DELETE FROM reading; DELETE FROM sleep;")?,
            Part::Diary => tx.execute_batch("DELETE FROM entry; DELETE FROM photo WHERE activity = 'body';")?,
            Part::Medical => {
                tx.execute("DELETE FROM item WHERE kind IN (?1, ?2, ?3, ?4)", params_from_iter(MEDICAL))?;
            }
            Part::Story => tx.execute_batch("DELETE FROM kv WHERE key = 'story';")?,
        }
        tx.execute("DELETE FROM kv WHERE key = ?1", [crate::PAST])?;
        tx.execute(crate::sync::ANEW, [])?;
        tx.commit()?;
        self.tidy()
    }

    /// How many things of a part lie in a span. Medicines and the story belong to no time: `None`.
    pub fn count_between(&self, part: Part, span: &Span) -> Result<Option<u64>> {
        let times = [span.from_ms, span.to_ms];
        let count =
            |sql: &str| -> Result<u64> { Ok(self.db.query_row(sql, times, |r| r.get::<_, i64>(0))?.unsigned_abs()) };
        Ok(Some(match part {
            Part::Activities => {
                count(&format!("SELECT count(*) FROM {IN_TIME}"))?
                    + count(&format!("SELECT count(*) {WORKOUTS} {IN_TIME_TOO}"))?
            }
            Part::Photos => count(&format!("SELECT count(*) FROM photo WHERE activity IN {IN_TIME}"))?,
            Part::Measured => {
                count("SELECT count(*) FROM reading WHERE start_ms >= ?1 AND start_ms < ?2")?
                    + count("SELECT count(*) FROM sleep WHERE end_ms >= ?1 AND end_ms < ?2")?
            }
            Part::Diary => self
                .db
                .query_row("SELECT count(*) FROM entry WHERE day BETWEEN ?1 AND ?2", [&span.first, &span.last], |r| {
                    r.get::<_, i64>(0)
                })?
                .unsigned_abs(),
            Part::Medical | Part::Story => return Ok(None),
        }))
    }

    /// Deletes the chosen parts for good, as far as they lie in the span. A night counts for the
    /// day it ended.
    pub fn forget_between(&mut self, parts: &[Part], span: &Span) -> Result {
        let times = [span.from_ms, span.to_ms];
        let tx = self.db.transaction()?;
        for part in parts {
            match part {
                Part::Activities => {
                    tx.execute(&format!("DELETE FROM track WHERE activity IN {IN_TIME}"), times)?;
                    tx.execute(&format!("DELETE FROM photo WHERE activity IN {IN_TIME}"), times)?;
                    tx.execute("DELETE FROM activity WHERE start_ms >= ?1 AND start_ms < ?2", times)?;
                    tx.execute("DELETE FROM item WHERE kind = 'insight'", [])?;
                    tx.execute(&format!("DELETE {WORKOUTS} {IN_TIME_TOO}"), times)?;
                    tx.execute(
                        &format!("{NO_OPEN} AND json_extract(json, '$.begun_ms') BETWEEN ?1 AND ?2 - 1"),
                        times,
                    )?;
                }
                Part::Photos => {
                    tx.execute(&format!("DELETE FROM photo WHERE activity IN {IN_TIME}"), times)?;
                }
                Part::Measured => {
                    tx.execute("DELETE FROM reading WHERE start_ms >= ?1 AND start_ms < ?2", times)?;
                    tx.execute("DELETE FROM sleep WHERE end_ms >= ?1 AND end_ms < ?2", times)?;
                }
                Part::Diary => {
                    tx.execute("DELETE FROM entry WHERE day BETWEEN ?1 AND ?2", [&span.first, &span.last])?;
                }
                Part::Medical | Part::Story => {}
            }
        }
        tx.execute("DELETE FROM kv WHERE key = ?1", [crate::PAST])?;
        tx.execute(crate::sync::ANEW, [])?;
        tx.commit()?;
        self.tidy()
    }

    /// Everything, the settings too. The empty database stays.
    pub fn wipe(&mut self) -> Result {
        let names = crate::copy::tables(&self.db, "main")?;
        let tx = self.db.transaction()?;
        tx.pragma_update(None, "defer_foreign_keys", true)?;
        tx.execute("INSERT INTO quiet VALUES (1)", [])?;
        for name in names {
            tx.execute(&format!("DELETE FROM {name}"), [])?;
        }
        tx.execute("DELETE FROM quiet", [])?;
        tx.commit()?;
        self.tidy()
    }

    /// Without this the old bytes would stay in the file.
    fn tidy(&self) -> Result {
        self.db.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::{Activity, Point};

    #[test]
    fn what_was_deleted_is_not_in_the_file_any_more() {
        let dir = std::env::temp_dir().join(format!("paceborne-wipe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = Store::open(&dir).unwrap();
        let named = |id: &str, name: &str| Activity { id: id.into(), name: name.into(), ..Activity::default() };
        store.save(&named("a", "a very secret way"), Some(&[Point::default()])).unwrap();
        store.put("note", &"a hidden setting").unwrap();
        let holds = |text: &str| {
            std::fs::read_dir(&dir).unwrap().any(|f| {
                let bytes = std::fs::read(f.unwrap().path()).unwrap();
                bytes.windows(text.len()).any(|w| w == text.as_bytes())
            })
        };
        assert!(holds("a very secret way"));
        assert_eq!(store.count(Part::Activities).unwrap(), 1);
        store.forget(Part::Activities).unwrap();
        assert_eq!(store.count(Part::Activities).unwrap(), 0);
        assert!(!holds("a very secret way") && holds("a hidden setting"));
        store.wipe().unwrap();
        assert!(!holds("a hidden setting"));
        // The empty database works on.
        store.save(&named("b", "new"), None).unwrap();
        for part in Part::ALL {
            store.count(part).unwrap();
            store.forget(part).unwrap();
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_stretch_of_time_goes_and_the_rest_stays() {
        const DAY: i64 = 86_400_000;
        let mut store = Store::in_memory().unwrap();
        for (id, day) in [("before", 9), ("first", 10), ("last", 11), ("after", 12)] {
            let start_ms = day * DAY + if id == "last" { DAY - 1 } else { 0 };
            let one = Activity { id: id.into(), start_ms, ..Activity::default() };
            store.save(&one, Some(&[Point::default()])).unwrap();
            store
                .db
                .execute(
                    "INSERT INTO entry (id, kind, at_ms, day, json) VALUES (?1, 'x', 0, ?2, '{}')",
                    [id, &format!("1970-01-{:02}", day + 1)],
                )
                .unwrap();
            store
                .db
                .execute(
                    "INSERT INTO sleep (record, start_ms, end_ms, json) VALUES (?1, ?2, ?3, '{}')",
                    (id, start_ms - DAY / 3, start_ms),
                )
                .unwrap();
        }
        for (id, day) in [("old", 9), ("new", 11)] {
            let sql = "INSERT INTO item (kind, id, json) VALUES ('workout-log', ?1, ?2)";
            store.db.execute(sql, [id, &format!("{{\"start_ms\":{}}}", day * DAY)]).unwrap();
        }
        store.put("workout-open", &None::<u8>).unwrap();
        let span = Span { from_ms: 10 * DAY, to_ms: 12 * DAY, first: "1970-01-11".into(), last: "1970-01-12".into() };
        let counts = |store: &Store| Part::ALL.map(|p| store.count_between(p, &span).unwrap());
        assert_eq!(counts(&store), [Some(3), Some(0), Some(2), Some(2), None, None]);
        store.forget_between(&[Part::Activities, Part::Diary], &span).unwrap();
        assert_eq!(counts(&store), [Some(0), Some(0), Some(2), Some(0), None, None]);
        assert_eq!([Part::Activities, Part::Diary, Part::Measured].map(|p| store.count(p).unwrap()), [3, 2, 4]);
        let tracks: i64 = store.db.query_row("SELECT count(*) FROM track", [], |r| r.get(0)).unwrap();
        assert_eq!(tracks, 2);
        store.forget(Part::Activities).unwrap();
        assert_eq!(store.count(Part::Activities).unwrap(), 0);
    }
}
