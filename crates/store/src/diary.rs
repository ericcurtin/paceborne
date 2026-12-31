// SPDX-License-Identifier: Apache-2.0
//! Entries of the diary, things that are kept, and foods that were looked up.

use crate::{Result, Store};
use chrono::NaiveDate;
use paceborne_diary::{food::Food, other, Entry, Keep};
use rusqlite::{params, Connection, OptionalExtension as _};

/// The day view reads readings, so an entry with values writes them too, under its own name.
fn mirror(db: &Connection, entry: &Entry) -> Result {
    db.execute("DELETE FROM reading WHERE record = ?1 AND source = ?2", [&entry.id, paceborne_diary::SOURCE])?;
    entry.readings().iter().try_for_each(|r| crate::health::insert(db, r))
}

/// Everything but `ON CONFLICT`.
const ADD: &str = "INSERT INTO entry (id, kind, at_ms, day, json) VALUES (?1, ?2, ?3, ?4, ?5)";

pub(crate) fn add_new(db: &Connection, entries: &[Entry]) -> Result<usize> {
    let mut new = 0;
    for e in entries {
        let json = serde_json::to_string(e)?;
        let added = db.execute(
            &format!("{ADD} ON CONFLICT (id) DO NOTHING"),
            params![e.id, e.item.kind(), e.at_ms, e.day().to_string(), json],
        )?;
        if added == 1 {
            mirror(db, e)?;
            new += 1;
        }
    }
    Ok(new)
}

pub(crate) fn add_cycle(db: &Connection, days: &[Entry]) -> Result<usize> {
    let mut changed = 0;
    for new in days {
        let old: Option<String> = db
            .query_row(
                "SELECT json FROM entry WHERE kind = ?1 AND day = ?2 AND deleted = 0 ORDER BY at_ms DESC, id DESC",
                [new.item.kind(), &new.day().to_string()],
                |r| r.get(0),
            )
            .optional()?;
        let Some(old) = old.and_then(|j| serde_json::from_str::<Entry>(&j).ok()) else {
            changed += add_new(db, std::slice::from_ref(new))?;
            continue;
        };
        if let Some(both) = other::fuller(&old, new) {
            db.execute("UPDATE entry SET json = ?2 WHERE id = ?1", params![both.id, serde_json::to_string(&both)?])?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Removes for good what came from a record that is gone at its source.
pub(crate) fn forget(db: &Connection, id: &str) -> Result {
    db.execute("DELETE FROM entry WHERE id = ?1", [id])?;
    db.execute("DELETE FROM reading WHERE record = ?1 AND source = ?2", [id, paceborne_diary::SOURCE])?;
    Ok(())
}

impl Store {
    /// Adds an entry or replaces the one with the same name.
    pub fn save_entry(&mut self, entry: &Entry) -> Result {
        let tx = self.db.transaction()?;
        tx.execute(
            &format!(
                "{ADD} ON CONFLICT (id) DO UPDATE SET kind = excluded.kind, at_ms = excluded.at_ms,
                 day = excluded.day, json = excluded.json, deleted = 0"
            ),
            params![entry.id, entry.item.kind(), entry.at_ms, entry.day().to_string(), serde_json::to_string(entry)?],
        )?;
        mirror(&tx, entry)?;
        tx.commit()?;
        Ok(())
    }

    /// Adds what is not there yet and says how many that were. What the person changed or deleted stays
    /// as it is.
    pub fn add_new_entries(&mut self, entries: &[Entry]) -> Result<usize> {
        let tx = self.db.transaction()?;
        let new = add_new(&tx, entries)?;
        tx.commit()?;
        Ok(new)
    }

    /// Adds days of the cycle. A day that is there gets only what it lacks. Says how many days changed.
    pub fn add_cycle(&mut self, days: &[Entry]) -> Result<usize> {
        let tx = self.db.transaction()?;
        let changed = add_cycle(&tx, days)?;
        tx.commit()?;
        Ok(changed)
    }

    pub fn entry(&self, id: &str) -> Result<Option<Entry>> {
        let json: Option<String> =
            self.db.query_row("SELECT json FROM entry WHERE id = ?1 AND deleted = 0", [id], |r| r.get(0)).optional()?;
        Ok(json.and_then(|j| serde_json::from_str(&j).ok()))
    }

    /// Entries of the days from `from` to `to`, both included, oldest first. No kinds means all.
    pub fn entries(&self, kinds: &[&str], from: NaiveDate, to: NaiveDate) -> Result<Vec<Entry>> {
        let mut query = self.db.prepare_cached(
            "SELECT kind, json FROM entry WHERE day >= ?1 AND day <= ?2 AND deleted = 0 ORDER BY at_ms, id",
        )?;
        let rows = query
            .query_map([from.to_string(), to.to_string()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (kind, json) = row?;
            if kinds.is_empty() || kinds.contains(&kind.as_str()) {
                out.extend(serde_json::from_str::<Entry>(&json).ok());
            }
        }
        Ok(out)
    }

    /// It can be brought back until `purge_diary`.
    pub fn delete_entry(&mut self, id: &str) -> Result {
        let tx = self.db.transaction()?;
        tx.execute("UPDATE entry SET deleted = 1 WHERE id = ?1", [id])?;
        tx.execute("DELETE FROM reading WHERE record = ?1 AND source = ?2", [id, paceborne_diary::SOURCE])?;
        tx.commit()?;
        Ok(())
    }

    pub fn restore_entry(&mut self, id: &str) -> Result {
        let tx = self.db.transaction()?;
        tx.execute("UPDATE entry SET deleted = 0 WHERE id = ?1", [id])?;
        let json: Option<String> =
            tx.query_row("SELECT json FROM entry WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        if let Some(entry) = json.and_then(|j| serde_json::from_str::<Entry>(&j).ok()) {
            mirror(&tx, &entry)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Adds or replaces a medicine, a food, a recipe, a record and so on.
    pub fn keep<T: Keep>(&self, thing: &T) -> Result {
        self.db.execute(
            "INSERT OR REPLACE INTO item (kind, id, json) VALUES (?1, ?2, ?3)",
            params![T::KIND, thing.id(), serde_json::to_string(thing)?],
        )?;
        Ok(())
    }

    /// Adds those whose name is new and leaves the others as they are, deleted ones too. Says how many
    /// were new.
    pub fn keep_new<T: Keep>(&mut self, things: &[T]) -> Result<usize> {
        let tx = self.db.transaction()?;
        let mut new = 0;
        for thing in things {
            new += tx.execute(
                "INSERT OR IGNORE INTO item (kind, id, json) VALUES (?1, ?2, ?3)",
                params![T::KIND, thing.id(), serde_json::to_string(thing)?],
            )?;
        }
        tx.commit()?;
        Ok(new)
    }

    pub fn kept_one<T: Keep>(&self, id: &str) -> Result<Option<T>> {
        let sql = "SELECT json FROM item WHERE kind = ?1 AND id = ?2 AND deleted = 0";
        let json: Option<String> = self.db.query_row(sql, [T::KIND, id], |r| r.get(0)).optional()?;
        Ok(json.and_then(|j| serde_json::from_str(&j).ok()))
    }

    pub fn kept<T: Keep>(&self) -> Result<Vec<T>> {
        let mut query = self.db.prepare_cached("SELECT json FROM item WHERE kind = ?1 AND deleted = 0 ORDER BY id")?;
        let rows = query.query_map([T::KIND], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.extend(serde_json::from_str::<T>(&row?).ok());
        }
        Ok(out)
    }

    pub fn unkeep<T: Keep>(&self, id: &str) -> Result {
        self.db.execute("UPDATE item SET deleted = 1 WHERE kind = ?1 AND id = ?2", [T::KIND, id])?;
        Ok(())
    }

    pub fn restore_kept<T: Keep>(&self, id: &str) -> Result {
        self.db.execute("UPDATE item SET deleted = 0 WHERE kind = ?1 AND id = ?2", [T::KIND, id])?;
        Ok(())
    }

    /// Removes for good what was deleted.
    pub fn purge_diary(&self) -> Result {
        self.db.execute_batch("DELETE FROM entry WHERE deleted = 1; DELETE FROM item WHERE deleted = 1;")?;
        Ok(())
    }

    /// Remembers what a food service answered for a barcode. `None` means that it knows no such food.
    pub fn cache_food(&self, code: &str, food: Option<&Food>, now_ms: i64) -> Result {
        self.db.execute(
            "INSERT OR REPLACE INTO food_cache (code, read_ms, json) VALUES (?1, ?2, ?3)",
            params![code, now_ms, serde_json::to_string(&food)?],
        )?;
        Ok(())
    }

    /// The answer and when it was read, or nothing when nobody asked yet.
    pub fn cached_food(&self, code: &str) -> Result<Option<(Option<Food>, i64)>> {
        let row: Option<(String, i64)> = self
            .db
            .query_row("SELECT json, read_ms FROM food_cache WHERE code = ?1", [code], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        Ok(row.and_then(|(json, ms)| Some((serde_json::from_str(&json).ok()?, ms))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_diary::{
        body::Weighing,
        record::{Record, What},
        water::Drink,
        Item,
    };
    use paceborne_health::{Day, Kind};

    const DAY: i64 = 86_400_000;

    fn entry(id: &str, at_ms: i64, item: Item) -> Entry {
        Entry { id: id.into(), at_ms, offset_min: 60, note: String::new(), item }
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn weight(kg: f64) -> Item {
        Item::Weight(Weighing { kg, fat: Some(21.0) })
    }

    #[test]
    fn what_comes_again_changes_nothing() {
        let mut store = Store::in_memory().unwrap();
        let list = [entry("a", DAY, weight(80.0)), entry("b", DAY, weight(81.0)), entry("c", DAY, weight(82.0))];
        assert_eq!(store.add_new_entries(&list[..2]).unwrap(), 2);
        store.delete_entry("a").unwrap();
        store.save_entry(&entry("b", DAY, weight(70.0))).unwrap();
        assert_eq!(store.add_new_entries(&list).unwrap(), 1);
        let of: Vec<f64> = store.readings_of(Kind::Weight, 0, 2 * DAY).unwrap().iter().map(|r| r.value).collect();
        assert_eq!((of.len(), of.contains(&70.0), of.contains(&82.0)), (2, true, true));
        assert!(store.entry("a").unwrap().is_none());
    }

    #[test]
    fn entries_can_be_changed_deleted_and_brought_back() {
        let mut store = Store::in_memory().unwrap();
        // 23:30 UTC is the next day an hour east.
        store.save_entry(&entry("a", DAY - 1_800_000, weight(80.0))).unwrap();
        store.save_entry(&entry("b", DAY, Item::Water(Drink::new(300.0)))).unwrap();
        let of =
            |s: &Store| s.readings_of(Kind::Weight, 0, 2 * DAY).unwrap().iter().map(|r| r.value).collect::<Vec<_>>();
        assert_eq!(store.entries(&[], date("1970-01-02"), date("1970-01-02")).unwrap().len(), 2);
        assert_eq!(store.entries(&["water"], date("1970-01-01"), date("1970-01-09")).unwrap().len(), 1);
        assert_eq!(of(&store), [80.0]);
        store.save_entry(&entry("a", DAY + 5000, weight(79.0))).unwrap();
        assert_eq!(of(&store), [79.0]);
        let day = Day::new(&store.readings(DAY - 3_600_000, 2 * DAY).unwrap(), &[], DAY - 3_600_000, 2 * DAY, &[]);
        assert_eq!((day.get(Kind::BodyFat).unwrap().value, day.get(Kind::Water).unwrap().value), (21.0, 0.3));
        assert_eq!(day.get(Kind::Weight).unwrap().origins, ["paceborne"]);
        store.delete_entry("a").unwrap();
        assert!(store.entry("a").unwrap().is_none() && of(&store).is_empty());
        store.restore_entry("a").unwrap();
        assert!(store.entry("a").unwrap().is_some() && of(&store) == [79.0]);
        store.delete_entry("a").unwrap();
        store.purge_diary().unwrap();
        store.restore_entry("a").unwrap();
        assert!(store.entry("a").unwrap().is_none());
    }

    #[test]
    fn things_are_kept_as_a_list() {
        let store = Store::in_memory().unwrap();
        let record = Record {
            id: "r".into(),
            title: "Nuts".into(),
            day: None,
            note: String::new(),
            emergency: true,
            what: What::Allergy { reaction: String::new() },
        };
        store.keep(&record).unwrap();
        store.keep(&Record { title: "All nuts".into(), ..record }).unwrap();
        assert_eq!(store.kept::<Record>().unwrap()[0].title, "All nuts");
        assert!(store.kept::<Food>().unwrap().is_empty());
        store.unkeep::<Record>("r").unwrap();
        assert!(store.kept::<Record>().unwrap().is_empty());
        store.restore_kept::<Record>("r").unwrap();
        assert_eq!(store.kept::<Record>().unwrap().len(), 1);
    }

    #[test]
    fn an_unknown_barcode_is_remembered_too() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.cached_food("40").unwrap(), None);
        store.cache_food("40", None, 5).unwrap();
        assert_eq!(store.cached_food("40").unwrap(), Some((None, 5)));
        let food = Food { name: "Oats".into(), ..Food::default() };
        store.cache_food("40", Some(&food), 6).unwrap();
        assert_eq!(store.cached_food("40").unwrap().unwrap().0.unwrap().name, "Oats");
    }
}
