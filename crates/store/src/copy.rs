// SPDX-License-Identifier: Apache-2.0
//! Whole copies of the data: for backups, and for taking everything along.

use crate::{Result, Store};
use rusqlite::{params, Connection};
use std::path::Path;

/// What happens to the data that is there when a copy comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    /// It goes, and everything is as it was in the copy.
    Replace,
    /// It stays, and only what is missing is added.
    Add,
}

pub(crate) fn tables(db: &Connection, of: &str) -> Result<Vec<String>> {
    let mut query = db.prepare(&format!(
        "SELECT name FROM {of}.sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'
         AND name != 'quiet' ORDER BY rowid"
    ))?;
    let rows = query.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

impl Store {
    /// Writes a copy of the whole database, also while a run is recorded. The file must not exist yet.
    pub fn copy_to(&self, file: &Path) -> Result {
        self.db.execute("VACUUM INTO ?1", [file.to_string_lossy()])?;
        Ok(())
    }

    /// Takes the data of a copy that has the same version. An error changes nothing.
    pub fn take_from(&mut self, file: &Path, take: Take) -> Result {
        self.db.execute("ATTACH ?1 AS copy", [file.to_string_lossy()])?;
        let result = self.take_attached(take);
        self.db.execute_batch("DETACH copy")?;
        result
    }

    fn take_attached(&mut self, take: Take) -> Result {
        let names = tables(&self.db, "copy")?;
        let tx = self.db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.pragma_update(None, "defer_foreign_keys", true)?;
        if take == Take::Replace {
            tx.execute("INSERT INTO main.quiet VALUES (1)", [])?;
            // All of them first: removing an activity also removes its track.
            for name in &names {
                tx.execute(&format!("DELETE FROM main.{name}"), [])?;
            }
        }
        // What is added here is a change for the other devices like any other.
        for name in names.iter().filter(|n| take == Take::Replace || *n != "change") {
            // Two devices must not take each other for the same one.
            let but = if name == "kv" { format!("WHERE key != '{}'", crate::sync::KEY) } else { String::new() };
            tx.execute(&format!("INSERT OR IGNORE INTO main.{name} SELECT * FROM copy.{name} {but}"), [])?;
        }
        if take == Take::Replace {
            tx.execute_batch("UPDATE main.change SET sent = 0; DELETE FROM main.quiet;")?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Settings, diary and lists as JSON, for people who want to take them elsewhere: the name of
    /// each file and its text.
    /// Entries of the kinds in `without` stay out, and so does what opens the app, the server or the
    /// files for the other devices.
    pub fn written_by_hand(&self, without: &[&str]) -> Result<Vec<(&'static str, String)>> {
        let list = |sql: &str| -> Result<Vec<serde_json::Value>> {
            let mut query = self.db.prepare(sql)?;
            let rows = query.query_map(params![], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            let mut out = Vec::new();
            for row in rows {
                let (kind, json) = row?;
                let value: serde_json::Value = serde_json::from_str(&json)?;
                out.push(serde_json::json!({ "kind": kind, "value": value }));
            }
            Ok(out)
        };
        let mut diary = list("SELECT kind, json FROM entry WHERE deleted = 0 ORDER BY at_ms")?;
        diary.retain(|e| !e["kind"].as_str().is_some_and(|k| without.contains(&k)));
        let settings: serde_json::Map<String, serde_json::Value> = list(
            "SELECT key, json FROM kv WHERE key NOT IN ('lock-code', 'cycle-code', 'friends', 'sync') ORDER BY key",
        )?
        .into_iter()
        .filter_map(|mut v| Some((v["kind"].as_str()?.to_string(), v["value"].take())))
        .collect();
        let pretty = |v: &serde_json::Value| serde_json::to_string_pretty(v);
        Ok(vec![
            ("diary", pretty(&diary.into())?),
            ("lists", pretty(&list("SELECT kind, json FROM item WHERE deleted = 0 ORDER BY kind, id")?.into())?),
            ("settings", pretty(&settings.into())?),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FILE;
    use paceborne_core::{Activity, Point};
    use paceborne_diary::{cycle::Signs, water::Drink, Entry, Item};

    #[test]
    fn a_copy_replaces_or_adds() {
        let dir = std::env::temp_dir().join(format!("paceborne-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = Store::open(&dir).unwrap();
        let a = |id: &str, name: &str| Activity { id: id.into(), name: name.into(), ..Activity::default() };
        old.save(&a("a", "old"), Some(&[Point::default()])).unwrap();
        old.put("x", &1).unwrap();
        let copy = dir.join("copy.db");
        old.copy_to(&copy).unwrap();
        assert!(old.copy_to(&copy).is_err());

        let mut new = Store::open(&dir.join("new")).unwrap();
        new.save(&a("a", "new"), None).unwrap();
        new.save(&a("b", "new"), Some(&[Point::default()])).unwrap();
        new.take_from(&copy, Take::Add).unwrap();
        assert_eq!(new.activity("a").unwrap().unwrap().name, "new");
        assert_eq!((new.activities().unwrap().len(), new.points("a").unwrap().len()), (2, 1));
        new.take_from(&copy, Take::Replace).unwrap();
        assert_eq!(new.activity("a").unwrap().unwrap().name, "old");
        assert_eq!((new.activities().unwrap().len(), new.points("a").unwrap().len()), (1, 1));
        assert!(new.points("b").unwrap().is_empty());
        // It can be done again, and a file that is none changes nothing.
        std::fs::write(dir.join("none"), b"no database, but long enough to look at").unwrap();
        assert!(new.take_from(&dir.join("none"), Take::Replace).is_err());
        new.take_from(&dir.join(FILE), Take::Add).unwrap();
        // The archive knows no code, and leaves out what it is told to.
        new.put("cycle-code", &[1, 2]).unwrap();
        new.put("sync", &"a password").unwrap();
        for item in [Item::Cycle(Signs::default()), Item::Water(Drink::new(200.0))] {
            new.save_entry(&Entry { id: item.kind().into(), at_ms: 1, offset_min: 0, item, note: String::new() })
                .unwrap();
        }
        let out = new.written_by_hand(&["cycle"]).unwrap();
        assert_eq!(out[2].1, "{\n  \"x\": 1\n}");
        assert!(out[0].1.contains("water") && !out[0].1.contains("cycle"));
        assert!(new.written_by_hand(&[]).unwrap()[0].1.contains("cycle"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
