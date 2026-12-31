// SPDX-License-Identifier: Apache-2.0
//! Deleting for good, one kind of data or all of it. Nothing of this comes back from the bin.

use crate::{Result, Store};
use rusqlite::{params_from_iter, Connection};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// With their tracks and photos, the ones in the bin too.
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
            Part::Activities => "With their ways and photos, and the ones in the bin",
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

const MEDICAL: [&str; 4] = ["medicine", "record", "rhythm", "trace"];

fn count(db: &Connection, sql: &str) -> Result<u64> {
    Ok(db.query_row(sql, [], |r| r.get::<_, i64>(0))?.unsigned_abs())
}

impl Store {
    /// How many things a part holds.
    pub fn count(&self, part: Part) -> Result<u64> {
        let db = &self.db;
        match part {
            Part::Activities => count(db, "SELECT count(*) FROM activity"),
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
            }
            Part::Photos => tx.execute_batch("DELETE FROM photo;")?,
            Part::Measured => tx.execute_batch("DELETE FROM reading; DELETE FROM sleep;")?,
            Part::Diary => tx.execute_batch("DELETE FROM entry; DELETE FROM photo WHERE activity = 'body';")?,
            Part::Medical => {
                tx.execute("DELETE FROM item WHERE kind IN (?1, ?2, ?3, ?4)", params_from_iter(MEDICAL))?;
            }
            Part::Story => tx.execute_batch("DELETE FROM kv WHERE key = 'story';")?,
        }
        tx.commit()?;
        self.tidy()
    }

    /// Everything, the settings too. The empty database stays.
    pub fn wipe(&mut self) -> Result {
        let names = crate::copy::tables(&self.db, "main")?;
        let tx = self.db.transaction()?;
        tx.pragma_update(None, "defer_foreign_keys", true)?;
        for name in names {
            tx.execute(&format!("DELETE FROM {name}"), [])?;
        }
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
}
