// SPDX-License-Identifier: Apache-2.0
//! Several devices of one person. Each writes what it changed into files of its own, and takes in
//! those of the others. The last change of a thing counts. docs/BACKUP.md tells how.

use crate::{Result, Store};
use rusqlite::{params, Connection, Transaction, TransactionBehavior::Immediate};
use std::path::Path;

/// Where the store keeps the setting. It never leaves the device.
pub const KEY: &str = "sync";

/// The settings that belong to the person. All others belong to the device.
const SHARED: &str = "('profile', 'athlete', 'training', 'daily', 'tags', 'segments', 'routes', \
     'own-workouts', 'hidden-places')";

/// Neither these, nor what every device works out by itself.
fn is_shared(row: &str) -> String {
    format!("({row}what != 'kv' OR {row}key IN {SHARED}) AND NOT ({row}what = 'item' AND {row}key LIKE 'insight %')")
}

/// What this device sent is written anew, so that the old files with what was deleted can go.
pub(crate) const ANEW: &str = "UPDATE change SET sent = 0 WHERE author = ''";

/// The tables with a name of their own, and what the name is made of.
const NAMED: [(&str, &str, &str); 6] = [
    ("activity", "activity", "id"),
    ("photo", "photo", "id"),
    ("sleep", "sleep", "record"),
    ("entry", "entry", "id"),
    ("item", "item", "kind || ' ' || id"),
    ("kv", "kv", "key"),
];

const DAY: i64 = 86_400_000;

/// What came from another device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Came {
    pub activities: usize,
    /// Everything else that is new or changed.
    pub others: usize,
}

impl Came {
    pub fn is_none(self) -> bool {
        self == Came::default()
    }

    pub fn add(&mut self, more: Came) {
        self.activities += more.activities;
        self.others += more.others;
    }
}

/// `steps 20454` as the kind and the span of the day.
fn day(key: &str) -> Option<(&str, i64, i64)> {
    let (kind, day) = key.split_once(' ')?;
    let start = day.parse::<i64>().ok()?.checked_mul(DAY)?;
    Some((kind, start, start.checked_add(DAY)?))
}

fn keys(db: &Connection, sql: &str) -> Result<Vec<String>> {
    let mut query = db.prepare(sql)?;
    let rows = query.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl Store {
    /// The first time, or once more after a pause. What was there before anybody kept count of the
    /// changes counts as old. `second`: another device was first, and its settings stay.
    pub fn begin_sync(&mut self, second: bool) -> Result {
        let tx = self.db.transaction_with_behavior(Immediate)?;
        for (what, table, key) in NAMED {
            tx.execute(
                &format!("INSERT OR IGNORE INTO change (what, key, at_ms) SELECT '{what}', {key}, 1 FROM {table}"),
                [],
            )?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO change (what, key, at_ms)
             SELECT DISTINCT 'reading', kind || ' ' || (start_ms / 86400000), 1 FROM reading",
            [],
        )?;
        // It also passes on what it once got from a device that may be gone.
        tx.execute("UPDATE change SET author = '', sent = 0", [])?;
        if second {
            tx.execute("UPDATE change SET at_ms = 0 WHERE what = 'kv'", [])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Only the files with these numbers are still there. What was in others is sent again.
    pub fn still_there(&self, numbers: &[u32]) -> Result {
        let list = numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        self.db.execute(&format!("UPDATE change SET sent = 0 WHERE sent > 0 AND sent NOT IN ({list})"), [])?;
        Ok(())
    }

    /// The numbers of the files that hold the last state of something.
    pub fn needed(&self) -> Result<Vec<u32>> {
        let mut query =
            self.db.prepare("SELECT DISTINCT sent FROM change WHERE author = '' AND sent > 0 ORDER BY sent")?;
        let rows = query.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn send_anew(&self) -> Result {
        self.db.execute(ANEW, [])?;
        Ok(())
    }

    /// Everything that came from the device `from` counts as this one's, because that one is gone.
    pub fn adopt(&self, from: &str) -> Result {
        self.db.execute("UPDATE change SET author = '', sent = 0 WHERE author = ?1", [from])?;
        Ok(())
    }

    /// Writes what this device changed and did not send yet into a new database in the folder `to`,
    /// about `room` bytes at most. The rest waits for the next number. False when there was nothing.
    pub fn give_changes(&mut self, to: &Path, number: u32, room: u64) -> Result<bool> {
        drop(Store::open(to)?);
        let file = to.join(crate::FILE);
        self.db.execute("ATTACH ?1 AS packet", [file.to_string_lossy()])?;
        let given = self.give_attached(number, room);
        self.db.execute_batch("DETACH packet")?;
        let any = given?;
        // All of it in one file.
        let packet = Connection::open(&file)?;
        packet.pragma_update(None, "journal_mode", "DELETE")?;
        Ok(any)
    }

    fn give_attached(&mut self, number: u32, room: u64) -> Result<bool> {
        let tx = self.db.transaction_with_behavior(Immediate)?;
        let chosen: Vec<(String, String)> = {
            let mut query = tx.prepare(&format!(
                "SELECT what, key, CASE what
                     WHEN 'activity' THEN coalesce((SELECT length(data) FROM main.track WHERE activity = key), 0)
                     WHEN 'photo' THEN coalesce((SELECT length(data) + length(small) FROM main.photo WHERE id = key), 0)
                     WHEN 'reading' THEN 4000 ELSE 0 END + 300
                 FROM main.change
                 WHERE author = '' AND sent = 0 AND {} ORDER BY at_ms",
                is_shared("")
            ))?;
            let mut rows = query.query([])?;
            let (mut chosen, mut size) = (Vec::new(), 0);
            while let Some(row) = rows.next()? {
                size += row.get::<_, i64>(2)?.unsigned_abs();
                if size > room && !chosen.is_empty() {
                    break;
                }
                chosen.push((row.get(0)?, row.get(1)?));
            }
            chosen
        };
        if chosen.is_empty() {
            return Ok(false);
        }
        tx.execute_batch(
            "CREATE TEMP TABLE pick (what TEXT, key TEXT, PRIMARY KEY (what, key));
             INSERT INTO packet.quiet VALUES (1);",
        )?;
        for (what, key) in &chosen {
            tx.prepare_cached("INSERT INTO temp.pick VALUES (?1, ?2)")?.execute([what, key])?;
            if let Some((kind, from, to)) = day(key).filter(|_| what == "reading") {
                tx.prepare_cached(
                    "INSERT OR IGNORE INTO packet.reading SELECT * FROM main.reading
                     WHERE kind = ?1 AND start_ms >= ?2 AND start_ms < ?3",
                )?
                .execute(params![kind, from, to])?;
            }
        }
        copy_named(&tx, "main", "packet", "pick")?;
        tx.execute(
            "UPDATE main.change SET sent = ?1 WHERE (what, key) IN (SELECT what, key FROM temp.pick)",
            [number],
        )?;
        tx.execute_batch(
            "INSERT INTO packet.change SELECT * FROM main.change WHERE (what, key) IN (SELECT what, key FROM temp.pick);
             DROP TABLE temp.pick;
             DELETE FROM packet.quiet;",
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Takes in the database that the device `from` wrote. `me` is this device. Twice does no harm.
    pub fn take_changes(&mut self, file: &Path, from: &str, me: &str, now_ms: i64) -> Result<Came> {
        self.db.execute("ATTACH ?1 AS packet", [file.to_string_lossy()])?;
        let came = self.take_packet(from, me, now_ms);
        self.db.execute_batch("DETACH packet")?;
        came
    }

    fn take_packet(&mut self, from: &str, me: &str, now_ms: i64) -> Result<Came> {
        let tx = self.db.transaction_with_behavior(Immediate)?;
        tx.pragma_update(None, "defer_foreign_keys", true)?;
        tx.execute("INSERT INTO main.quiet VALUES (1)", [])?;
        // The later change counts, and with the same time both devices have to choose the same one.
        // A clock that is ahead must not win for ever.
        tx.execute_batch("CREATE TEMP TABLE won (what TEXT, key TEXT, at_ms INTEGER, PRIMARY KEY (what, key));")?;
        tx.execute(
            &format!(
                "INSERT INTO temp.won SELECT c.what, c.key, min(c.at_ms, ?3) FROM packet.change c
                 LEFT JOIN main.change m ON m.what = c.what AND m.key = c.key
                 WHERE {}
                     AND (m.at_ms IS NULL OR min(c.at_ms, ?3) > m.at_ms
                     OR (c.at_ms = m.at_ms AND ?1 > CASE m.author WHEN '' THEN ?2 ELSE m.author END))",
                is_shared("c.")
            ),
            params![from, me, now_ms],
        )?;
        tx.execute("DELETE FROM main.track WHERE activity IN (SELECT key FROM temp.won WHERE what = 'activity')", [])?;
        for (what, table, key) in NAMED {
            tx.execute(
                &format!("DELETE FROM main.{table} WHERE {key} IN (SELECT key FROM temp.won WHERE what = '{what}')"),
                [],
            )?;
        }
        copy_named(&tx, "packet", "main", "won")?;
        // The other device may still have an older version of the app.
        tx.execute_batch(crate::migrate::PLAIN)?;
        take_days(&tx)?;
        let count =
            |sql: &str| -> Result<usize> { Ok(tx.query_row(sql, [], |r| r.get::<_, i64>(0))?.unsigned_abs() as usize) };
        let came = Came {
            activities: count("SELECT count(*) FROM temp.won WHERE what = 'activity'")?,
            others: count("SELECT count(*) FROM temp.won WHERE what != 'activity'")?,
        };
        // A day of values may hold some of this device too, and those are still its own to send.
        tx.execute_batch(
            "UPDATE main.change SET at_ms = (SELECT w.at_ms FROM temp.won w WHERE w.what = 'reading' AND w.key = change.key)
             WHERE what = 'reading' AND author = '' AND key IN (SELECT key FROM temp.won WHERE what = 'reading');
             DELETE FROM main.change WHERE (what, key) IN (SELECT what, key FROM temp.won)
                 AND NOT (what = 'reading' AND author = '');",
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO main.change (what, key, at_ms, author) SELECT what, key, at_ms, ?1 FROM temp.won",
            [from],
        )?;
        tx.execute("DELETE FROM main.quiet", [])?;
        join_twins(&tx)?;
        tx.execute("DROP TABLE temp.won", [])?;
        tx.commit()?;
        Ok(came)
    }
}

fn copy_named(tx: &Transaction, from: &str, to: &str, list: &str) -> Result {
    for (what, table, key) in NAMED {
        tx.execute(
            &format!(
                "INSERT INTO {to}.{table} SELECT * FROM {from}.{table}
                 WHERE {key} IN (SELECT key FROM temp.{list} WHERE what = '{what}')"
            ),
            [],
        )?;
        if what == "activity" {
            tx.execute(
                &format!(
                    "INSERT INTO {to}.track SELECT * FROM {from}.track
                     WHERE activity IN (SELECT key FROM temp.{list} WHERE what = 'activity')"
                ),
                [],
            )?;
        }
    }
    Ok(())
}

/// Two devices can have measured on the same day, so the values of both stay.
fn take_days(tx: &Transaction) -> Result {
    let won = keys(tx, "SELECT key FROM temp.won WHERE what = 'reading' ORDER BY key")?;
    for key in keys(tx, "SELECT key FROM packet.change WHERE what = 'reading'")? {
        let Some((kind, from, to)) = day(&key) else { continue };
        let of_day = "kind = ?1 AND start_ms >= ?2 AND start_ms < ?3";
        let later = won.binary_search(&key).is_ok();
        let how = if later { "REPLACE" } else { "IGNORE" };
        let n = tx
            .prepare_cached(&format!("INSERT OR {how} INTO main.reading SELECT * FROM packet.reading WHERE {of_day}"))?
            .execute(params![kind, from, to])?;
        // Deleted there, all of it.
        if n == 0 && later {
            tx.prepare_cached(&format!("DELETE FROM main.reading WHERE {of_day}"))?.execute(params![kind, from, to])?;
        }
    }
    Ok(())
}

/// The same outing can have been brought into both devices from the same file. Both keep the one
/// with the smaller name; that is a change like any other.
fn join_twins(tx: &Transaction) -> Result {
    let twins: Vec<(String, String)> = {
        let mut query = tx.prepare(
            "SELECT a.id, b.id FROM main.activity a JOIN main.activity b
                 ON a.start_ms = b.start_ms AND a.sport = b.sport AND a.id < b.id
             WHERE a.deleted = 0 AND b.deleted = 0
                 AND EXISTS (SELECT 1 FROM temp.won WHERE what = 'activity' AND key IN (a.id, b.id))",
        )?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for (stays, goes) in twins {
        let has: i64 = tx.query_row("SELECT count(*) FROM main.photo WHERE activity = ?1", [&stays], |r| r.get(0))?;
        if has == 0 {
            tx.execute("UPDATE main.photo SET activity = ?1 WHERE activity = ?2", [&stays, &goes])?;
        } else {
            tx.execute("DELETE FROM main.photo WHERE activity = ?1", [&goes])?;
        }
        tx.execute("DELETE FROM main.activity WHERE id = ?1", [&goes])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Profile, Span};
    use paceborne_core::{Activity, Point};
    use paceborne_health::{Kind, Reading};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

    const LATER: i64 = i64::MAX;

    struct Device {
        store: Store,
        name: &'static str,
        number: u32,
        dir: PathBuf,
    }

    impl Device {
        fn new(name: &'static str, second: bool) -> Device {
            // The tests run side by side.
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let n = COUNT.fetch_add(1, Relaxed);
            let dir = std::env::temp_dir().join(format!("paceborne-sync-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let mut store = Store::in_memory().unwrap();
            store.begin_sync(second).unwrap();
            Device { store, name, number: 0, dir }
        }

        /// Sends all there is to the other one, and says how many files that took.
        fn send(&mut self, to: &mut Device, room: u64) -> usize {
            let mut n = 0;
            loop {
                let dir = self.dir.join((self.number + 1).to_string());
                if !self.store.give_changes(&dir, self.number + 1, room).unwrap() {
                    return n;
                }
                self.number += 1;
                n += 1;
                for _ in 0..2 {
                    to.store.take_changes(&dir.join(crate::FILE), self.name, to.name, LATER).unwrap();
                }
            }
        }

        fn names(&self) -> Vec<String> {
            self.store.activities().unwrap().into_iter().map(|a| a.name).collect()
        }

        /// So that the next change is later than all before.
        fn wait(&self) {
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
    }

    impl Drop for Device {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn run(id: &str, start_ms: i64, name: &str) -> Activity {
        Activity { id: id.into(), start_ms, name: name.into(), ..Activity::default() }
    }

    fn steps(record: &str, start_ms: i64, value: f64) -> Reading {
        Reading {
            kind: Kind::Steps,
            start_ms,
            end_ms: start_ms + 60_000,
            value,
            value2: None,
            source: "x".into(),
            origin: record.into(),
            device: String::new(),
            record: record.into(),
        }
    }

    #[test]
    fn the_last_change_counts_on_both() {
        let (mut a, mut b) = (Device::new("aa", false), Device::new("bb", true));
        a.store.save(&run("1", 1000, "morning"), Some(&[Point::default()])).unwrap();
        b.store.save(&run("2", 2000, "evening"), None).unwrap();
        assert_eq!((a.send(&mut b, 1 << 20), b.send(&mut a, 1 << 20)), (1, 1));
        assert_eq!((a.names(), b.names()), (vec!["evening".into(), "morning".into()], a.names()));
        assert_eq!(b.store.points("1").unwrap().len(), 1);
        // What came is not sent back.
        assert_eq!((a.send(&mut b, 1 << 20), b.send(&mut a, 1 << 20)), (0, 0));

        a.wait();
        a.store.save(&run("1", 1000, "older name"), None).unwrap();
        a.wait();
        b.store.save(&run("1", 1000, "newer name"), None).unwrap();
        b.store.delete("2", 5).unwrap();
        b.send(&mut a, 1 << 20);
        a.send(&mut b, 1 << 20);
        assert_eq!((a.names(), b.names()), (vec!["newer name".to_string()], vec!["newer name".to_string()]));
        // The way came along with the new name, and what went for good goes everywhere.
        assert_eq!((a.store.points("1").unwrap().len(), a.store.bin().unwrap().len()), (1, 1));
        a.store.forget(crate::Part::Activities).unwrap();
        a.send(&mut b, 1 << 20);
        assert!(b.names().is_empty() && b.store.bin().unwrap().is_empty());
    }

    #[test]
    fn settings_of_the_first_device_stay_and_those_of_a_device_do_not_travel() {
        let mut a = Device::new("aa", false);
        let mut b = Device::new("bb", false);
        let called = |name: &str| Profile { name: name.into(), ..Profile::default() };
        a.store.put("profile", &called("Robin")).unwrap();
        a.wait();
        b.store.put("profile", &called("")).unwrap();
        b.store.put("maps", &1).unwrap();
        b.store.begin_sync(true).unwrap();
        b.send(&mut a, 1 << 20);
        a.send(&mut b, 1 << 20);
        assert_eq!(
            (a.store.profile().unwrap().name, b.store.profile().unwrap().name),
            ("Robin".into(), "Robin".into())
        );
        assert_eq!(a.store.get::<Option<i64>>("maps").unwrap(), None);
        b.wait();
        b.store.put("profile", &called("Kim")).unwrap();
        b.send(&mut a, 1 << 20);
        assert_eq!(a.store.profile().unwrap().name, "Kim");
    }

    #[test]
    fn values_of_one_day_add_up_and_can_go() {
        let (mut a, mut b) = (Device::new("aa", false), Device::new("bb", true));
        let put = |d: &Device, r: &Reading| crate::health::insert(&d.store.db, r).unwrap();
        let count = |d: &Device| d.store.count(crate::Part::Measured).unwrap();
        put(&a, &steps("phone", 3 * DAY, 100.0));
        put(&b, &steps("watch", 3 * DAY + 5, 50.0));
        a.send(&mut b, 1 << 20);
        b.send(&mut a, 1 << 20);
        assert_eq!((count(&a), count(&b)), (2, 2));
        a.wait();
        let day = Span { from_ms: 3 * DAY, to_ms: 4 * DAY, first: String::new(), last: String::new() };
        a.store.forget_between(&[crate::Part::Measured], &day).unwrap();
        a.send(&mut b, 1 << 20);
        assert_eq!((count(&a), count(&b)), (0, 0));
        b.send(&mut a, 1 << 20);
        assert_eq!(count(&a), 0);
    }

    #[test]
    fn much_goes_in_parts_and_old_files_are_not_needed() {
        let (mut a, mut b) = (Device::new("aa", false), Device::new("bb", true));
        for i in 0..5 {
            a.store.save(&run(&i.to_string(), i * 1000, "x"), None).unwrap();
        }
        assert_eq!(a.send(&mut b, 650), 3);
        assert_eq!((b.names().len(), a.store.needed().unwrap()), (5, vec![1, 2, 3]));
        // The first file held the first two.
        a.store.save(&run("0", 0, "y"), None).unwrap();
        a.store.save(&run("1", 1000, "y"), None).unwrap();
        a.send(&mut b, 1 << 20);
        assert_eq!(a.store.needed().unwrap(), [2, 3, 4]);
        // One was lost on the way.
        a.store.still_there(&[2, 4]).unwrap();
        assert_eq!((a.send(&mut b, 1 << 20), a.store.needed().unwrap()), (1, vec![2, 4, 5]));
        a.store.still_there(&[]).unwrap();
        assert!(a.store.needed().unwrap().is_empty());
    }

    #[test]
    fn the_same_outing_from_two_devices_is_one() {
        let (mut a, mut b) = (Device::new("aa", false), Device::new("bb", true));
        a.store.save(&run("1", 1000, "from the file"), None).unwrap();
        b.store.save(&run("2", 1000, "from the file"), None).unwrap();
        a.send(&mut b, 1 << 20);
        b.send(&mut a, 1 << 20);
        a.send(&mut b, 1 << 20);
        assert_eq!((a.names().len(), b.names().len()), (1, 1));
        assert_eq!(a.store.activities().unwrap()[0].id, b.store.activities().unwrap()[0].id);
    }
}
