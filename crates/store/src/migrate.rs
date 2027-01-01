// SPDX-License-Identifier: Apache-2.0
//! Each step takes the database from one version to the next. A step that was released is never
//! changed; a new one is added at the end.

use crate::{Result, StoreError};
use rusqlite::Connection;

/// Remembers when a row changed last, for the other devices. `quiet` holds a row while the changes of
/// another device come in.
macro_rules! mark {
    ($name:literal, $when:literal, $what:literal, $key:literal) => {
        concat!(
            "CREATE TRIGGER mark_",
            $name,
            " AFTER ",
            $when,
            " AND NOT EXISTS (SELECT 1 FROM quiet) BEGIN DELETE FROM change WHERE what = '",
            $what,
            "' AND key = ",
            $key,
            "; INSERT INTO change (what, key, at_ms) VALUES ('",
            $what,
            "', ",
            $key,
            ", CAST(unixepoch('subsec') * 1000 AS INTEGER)); END;\n"
        )
    };
}

/// Activities without the notes that versions up to 0.1.133 kept with them.
macro_rules! plain {
    () => {
        "UPDATE main.activity SET json = json_remove(json, '$.extra.mission', '$.extra.more_missions')
         WHERE json_type(json, '$.extra.mission') IS NOT NULL OR json_type(json, '$.extra.more_missions') IS NOT NULL;"
    };
}
pub(crate) const PLAIN: &str = plain!();

const STEPS: &[&str] = &[
    "
    CREATE TABLE kv (key TEXT PRIMARY KEY, json TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE activity (
        id TEXT PRIMARY KEY,
        start_ms INTEGER NOT NULL,
        sport TEXT NOT NULL,
        json TEXT NOT NULL,
        deleted INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX activity_start ON activity (start_ms);
    CREATE TABLE track (
        activity TEXT PRIMARY KEY REFERENCES activity (id) ON DELETE CASCADE,
        data BLOB NOT NULL
    );
",
    "
    CREATE TABLE reading (
        kind TEXT NOT NULL,
        start_ms INTEGER NOT NULL,
        end_ms INTEGER NOT NULL,
        value REAL NOT NULL,
        value2 REAL,
        source TEXT NOT NULL,
        origin TEXT NOT NULL,
        device TEXT NOT NULL,
        record TEXT NOT NULL,
        PRIMARY KEY (kind, start_ms, origin, record)
    ) WITHOUT ROWID;
    CREATE INDEX reading_record ON reading (record);
    CREATE TABLE sleep (
        record TEXT PRIMARY KEY,
        start_ms INTEGER NOT NULL,
        end_ms INTEGER NOT NULL,
        json TEXT NOT NULL
    );
    CREATE INDEX sleep_end ON sleep (end_ms);
",
    "
    CREATE TABLE entry (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        at_ms INTEGER NOT NULL,
        day TEXT NOT NULL,
        json TEXT NOT NULL,
        deleted INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX entry_day ON entry (day);
    CREATE TABLE item (
        kind TEXT NOT NULL,
        id TEXT NOT NULL,
        json TEXT NOT NULL,
        deleted INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (kind, id)
    ) WITHOUT ROWID;
    CREATE TABLE food_cache (code TEXT PRIMARY KEY, read_ms INTEGER NOT NULL, json TEXT NOT NULL) WITHOUT ROWID;
",
    // What was deleted before is given the full time in the bin.
    "
    ALTER TABLE activity ADD COLUMN deleted_ms INTEGER;
    UPDATE activity SET deleted_ms = CAST(strftime('%s', 'now') AS INTEGER) * 1000 WHERE deleted = 1;
",
    "
    CREATE TABLE photo (
        id TEXT PRIMARY KEY,
        activity TEXT NOT NULL,
        taken_ms INTEGER,
        lat REAL,
        lon REAL,
        text TEXT NOT NULL,
        small BLOB NOT NULL,
        data BLOB NOT NULL
    );
    CREATE INDEX photo_activity ON photo (activity);
",
    // `author` is empty for what this device changed itself; `sent` is the number of the file that
    // took it to the others. Measured values go by the day, because there are so many of them.
    concat!(
        "
    CREATE TABLE change (
        what TEXT NOT NULL,
        key TEXT NOT NULL,
        at_ms INTEGER NOT NULL,
        author TEXT NOT NULL DEFAULT '',
        sent INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (what, key)
    ) WITHOUT ROWID;
    CREATE TABLE quiet (it INTEGER);
",
        mark!("activity_new", "INSERT ON activity WHEN 1", "activity", "new.id"),
        mark!(
            "activity_set",
            "UPDATE ON activity WHEN (old.json IS NOT new.json OR old.deleted IS NOT new.deleted)",
            "activity",
            "new.id"
        ),
        mark!("activity_gone", "DELETE ON activity WHEN 1", "activity", "old.id"),
        mark!("track_new", "INSERT ON track WHEN 1", "activity", "new.activity"),
        mark!("track_set", "UPDATE ON track WHEN old.data IS NOT new.data", "activity", "new.activity"),
        mark!("photo_new", "INSERT ON photo WHEN 1", "photo", "new.id"),
        mark!("photo_set", "UPDATE ON photo WHEN 1", "photo", "new.id"),
        mark!("photo_gone", "DELETE ON photo WHEN 1", "photo", "old.id"),
        mark!("sleep_new", "INSERT ON sleep WHEN 1", "sleep", "new.record"),
        mark!("sleep_set", "UPDATE ON sleep WHEN old.json IS NOT new.json", "sleep", "new.record"),
        mark!("sleep_gone", "DELETE ON sleep WHEN 1", "sleep", "old.record"),
        mark!("entry_new", "INSERT ON entry WHEN 1", "entry", "new.id"),
        mark!(
            "entry_set",
            "UPDATE ON entry WHEN (old.json IS NOT new.json OR old.deleted IS NOT new.deleted)",
            "entry",
            "new.id"
        ),
        mark!("entry_gone", "DELETE ON entry WHEN 1", "entry", "old.id"),
        mark!("item_new", "INSERT ON item WHEN 1", "item", "new.kind || ' ' || new.id"),
        mark!(
            "item_set",
            "UPDATE ON item WHEN (old.json IS NOT new.json OR old.deleted IS NOT new.deleted)",
            "item",
            "new.kind || ' ' || new.id"
        ),
        mark!("item_gone", "DELETE ON item WHEN 1", "item", "old.kind || ' ' || old.id"),
        mark!("kv_new", "INSERT ON kv WHEN 1", "kv", "new.key"),
        mark!("kv_set", "UPDATE ON kv WHEN old.json IS NOT new.json", "kv", "new.key"),
        mark!("kv_gone", "DELETE ON kv WHEN 1", "kv", "old.key"),
        mark!("reading_new", "INSERT ON reading WHEN 1", "reading", "new.kind || ' ' || (new.start_ms / 86400000)"),
        mark!("reading_set", "UPDATE ON reading WHEN 1", "reading", "new.kind || ' ' || (new.start_ms / 86400000)"),
        mark!("reading_gone", "DELETE ON reading WHEN 1", "reading", "old.kind || ' ' || (old.start_ms / 86400000)"),
    ),
    // Every device does this by itself, so it is no change to send.
    concat!(
        "INSERT INTO quiet VALUES (1);
         DELETE FROM kv WHERE key IN ('story', 'own-missions', 'crossings');
         DELETE FROM change WHERE what = 'kv' AND key IN ('story', 'own-missions', 'crossings');",
        plain!(),
        "DELETE FROM quiet;"
    ),
];

fn version(db: &Connection) -> Result<usize> {
    Ok(db.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))? as usize)
}

pub fn run(db: &mut Connection) -> Result {
    // Nearly always there is nothing to do, and then nobody has to wait for whoever writes.
    if version(db)? == STEPS.len() {
        return Ok(());
    }
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version = version(&tx)?;
    if version > STEPS.len() {
        return Err(StoreError::Newer);
    }
    for step in &STEPS[version..] {
        tx.execute_batch(step)?;
    }
    tx.pragma_update(None, "user_version", STEPS.len() as u32)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::Sport;

    #[test]
    fn an_older_file_keeps_its_data() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(STEPS[0]).unwrap();
        db.execute_batch(STEPS[1]).unwrap();
        db.pragma_update(None, "user_version", 2).unwrap();
        db.execute("INSERT INTO kv (key, json) VALUES ('profile', '{}')", []).unwrap();
        run(&mut db).unwrap();
        let count = |table: &str| db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get::<_, i64>(0));
        assert_eq!((count("kv").unwrap(), count("entry").unwrap(), count("item").unwrap()), (1, 0, 0));
    }

    /// A database as version 0.1.133 left it, with a run that had two missions.
    pub(crate) fn before_134(file: &std::path::Path) {
        let db = Connection::open(file).unwrap();
        STEPS[..6].iter().for_each(|step| db.execute_batch(step).unwrap());
        db.pragma_update(None, "user_version", 6).unwrap();
        let run = r#"{"id":"m","sport":"run","name":"Over the bridge","start_ms":1000,"offset_min":60,
            "summary":{"meters":5012.25,"elapsed_s":1810.5,"moving_s":1790.25,"avg_heart":151.5,"steps":4710},
            "extra":{"mission":{"mission":"s01m01","finished":true},"more_missions":[{"mission":"s01m02"}],"tags":["x"]}}"#;
        db.execute("INSERT INTO activity (id, start_ms, sport, json) VALUES ('m', 1000, 'run', ?1)", [run]).unwrap();
        let points = paceborne_core::track::pack(&[paceborne_core::Point { heart: Some(150), ..Default::default() }]);
        db.execute("INSERT INTO track VALUES ('m', ?1)", [points]).unwrap();
        db.execute_batch(
            r#"INSERT INTO kv VALUES ('story', '{"missions":{"s01m01":{"times":1}},"caught":2}'), ('own-missions', '[]'),
                 ('profile', '{"name":"Robin","chase":{"on":true},"radio_after":true,"minds_traffic":true}');
               UPDATE change SET at_ms = 5, sent = 1;"#,
        )
        .unwrap();
    }

    pub(crate) fn is_a_plain_run(store: &crate::Store) {
        let all = store.activities().unwrap();
        let a = &all[0];
        assert_eq!((all.len(), a.name.as_str(), a.sport, a.start_ms), (1, "Over the bridge", Sport::Run, 1000));
        let sum = &a.summary;
        assert_eq!((sum.meters, sum.elapsed_s, sum.moving_s), (5012.25, 1810.5, 1790.25));
        assert_eq!((sum.avg_heart, sum.steps), (Some(151.5), Some(4710)));
        assert_eq!(a.extra.keys().collect::<Vec<_>>(), ["tags"]);
        assert_eq!(store.points("m").unwrap()[0].heart, Some(150));
        let count = |sql: &str| store.connection().query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(count("SELECT count(*) FROM kv WHERE key IN ('story', 'own-missions', 'crossings')"), 0);
    }

    #[test]
    fn runs_of_an_older_version_stay_as_they_were() {
        let dir = std::env::temp_dir().join(format!("paceborne-before-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("old.db");
        before_134(&file);

        // The update.
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::copy(&file, home.join(crate::FILE)).unwrap();
        let store = crate::Store::open(&home).unwrap();
        is_a_plain_run(&store);
        assert_eq!(store.profile().unwrap().name, "Robin");
        let unsent = "SELECT count(*) FROM change WHERE sent = 0 OR at_ms != 5";
        assert_eq!(store.connection().query_row(unsent, [], |r| r.get::<_, i64>(0)).unwrap(), 0);

        // What another device sends that was not updated.
        let mut other = crate::Store::in_memory().unwrap();
        other.take_changes(&file, "a", "b", 10).unwrap();
        is_a_plain_run(&other);
        assert_eq!(other.profile().unwrap().name, "Robin");
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn runs_once_and_refuses_the_future() {
        let mut db = Connection::open_in_memory().unwrap();
        run(&mut db).unwrap();
        run(&mut db).unwrap();
        db.pragma_update(None, "user_version", 99).unwrap();
        assert!(matches!(run(&mut db), Err(StoreError::Newer)));
    }
}
