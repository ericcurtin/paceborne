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

    #[test]
    fn runs_once_and_refuses_the_future() {
        let mut db = Connection::open_in_memory().unwrap();
        run(&mut db).unwrap();
        run(&mut db).unwrap();
        db.pragma_update(None, "user_version", 99).unwrap();
        assert!(matches!(run(&mut db), Err(StoreError::Newer)));
    }
}
