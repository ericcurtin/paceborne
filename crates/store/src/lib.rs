// SPDX-License-Identifier: Apache-2.0
//! Everything that is kept: one SQLite file in the data folder.

mod copy;
mod diary;
mod edits;
mod health;
mod migrate;
pub mod people;
mod photos;
pub mod profile;
pub mod progress;
pub mod sync;
mod wipe;

pub use copy::Take;
pub use health::{Mark, COUNTER};
pub use photos::{Photo, BODY};
pub use profile::Profile;
pub use progress::{MissionDone as MissionProgress, StoryProgress, Walk};
pub use wipe::{Part, Span};

use paceborne_core::{
    track::{pack, unpack, Activity, Point},
    Sport,
};
use paceborne_session::Recording;
use rusqlite::{params, Connection, OptionalExtension as _};
use serde::{de::DeserializeOwned, Serialize};
use std::{path::Path, time::Duration};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("the database: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("a stored value: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("this data was written by a newer version of Paceborne")]
    Newer,
}

pub type Result<T = ()> = std::result::Result<T, StoreError>;

pub const FILE: &str = "paceborne.db";
/// Where the app keeps what it worked out from the values of earlier days. Deletions take it along.
pub const PAST: &str = "daily-past";

pub struct Store {
    db: Connection,
}

/// A name that no other recording has: the start in milliseconds and what the clock says below them.
pub fn new_id(start_ms: i64) -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    format!("{start_ms:011x}{:08x}", nanos ^ std::process::id().rotate_left(12))
}

impl Store {
    pub fn open(dir: &Path) -> Result<Store> {
        std::fs::create_dir_all(dir)?;
        Store::set_up(Connection::open(dir.join(FILE))?)
    }

    pub fn in_memory() -> Result<Store> {
        Store::set_up(Connection::open_in_memory()?)
    }

    fn set_up(mut db: Connection) -> Result<Store> {
        // The tracker and the app are two processes on Android and use the file together.
        db.busy_timeout(Duration::from_secs(10))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        migrate::run(&mut db)?;
        Ok(Store { db })
    }

    pub fn get<T: DeserializeOwned + Default>(&self, key: &str) -> Result<T> {
        let text: Option<String> =
            self.db.query_row("SELECT json FROM kv WHERE key = ?1", [key], |r| r.get(0)).optional()?;
        Ok(text.map(|t| serde_json::from_str(&t)).transpose()?.unwrap_or_default())
    }

    pub fn put<T: Serialize>(&self, key: &str, value: &T) -> Result {
        self.db.execute(
            "INSERT INTO kv (key, json) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET json = excluded.json",
            params![key, serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    pub fn profile(&self) -> Result<Profile> {
        self.get("profile")
    }

    pub fn story(&self) -> Result<StoryProgress> {
        self.get("story")
    }

    /// Adds or replaces an activity. Its points are only touched when they are given.
    pub fn save(&self, activity: &Activity, points: Option<&[Point]>) -> Result {
        self.db.execute(
            "INSERT INTO activity (id, start_ms, sport, json) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET start_ms = excluded.start_ms, sport = excluded.sport,
                 json = excluded.json, deleted = 0",
            params![activity.id, activity.start_ms, activity.sport.key(), serde_json::to_string(activity)?],
        )?;
        if let Some(points) = points {
            self.db.execute(
                "INSERT INTO track (activity, data) VALUES (?1, ?2)
                 ON CONFLICT (activity) DO UPDATE SET data = excluded.data",
                params![activity.id, pack(points)],
            )?;
        }
        Ok(())
    }

    /// Saves a run together with what the story gained by it, or neither.
    pub fn save_recording(&mut self, recording: &Recording, now_ms: i64) -> Result {
        let tx = self.db.transaction()?;
        {
            let this = Borrowed(&tx);
            this.insert(&recording.activity, &recording.points)?;
            if !recording.outcomes.is_empty() {
                let mut story: StoryProgress = this.get("story")?;
                recording.outcomes.iter().for_each(|o| story.add(o, now_ms));
                this.put("story", &story)?;
            }
            if let Some(stride) = recording.learned_stride {
                let mut profile: Profile = this.get("profile")?;
                profile.learn_stride(recording.activity.sport, stride);
                this.put("profile", &profile)?;
            }
            health::save_floors(&tx, &recording.activity.id, &recording.floors)?;
        }
        tx.commit()?;
        Ok(())
    }

    fn read(json: String) -> Option<Activity> {
        let all: Activity = serde_json::from_str(&json).ok()?;
        Some(Activity { summary: all.summary.clone().whole(), ..all })
    }

    pub fn activity(&self, id: &str) -> Result<Option<Activity>> {
        let json: Option<String> = self
            .db
            .query_row("SELECT json FROM activity WHERE id = ?1 AND deleted = 0", [id], |r| r.get(0))
            .optional()?;
        Ok(json.and_then(Store::read))
    }

    /// Newest first.
    pub fn activities(&self) -> Result<Vec<Activity>> {
        let mut query = self.db.prepare("SELECT json FROM activity WHERE deleted = 0 ORDER BY start_ms DESC")?;
        let rows = query.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.extend(Store::read(row?));
        }
        Ok(out)
    }

    pub fn points(&self, id: &str) -> Result<Vec<Point>> {
        let data: Option<Vec<u8>> =
            self.db.query_row("SELECT data FROM track WHERE activity = ?1", [id], |r| r.get(0)).optional()?;
        Ok(data.and_then(|d| unpack(&d)).unwrap_or_default())
    }

    /// Changes whenever another process or connection has written.
    pub fn version(&self) -> Result<i64> {
        Ok(self.db.query_row("PRAGMA data_version", [], |r| r.get(0))?)
    }

    pub fn connection(&self) -> &Connection {
        &self.db
    }
}

/// The same few commands inside a transaction.
struct Borrowed<'a>(&'a Connection);

impl Borrowed<'_> {
    fn insert(&self, activity: &Activity, points: &[Point]) -> Result {
        self.0.execute(
            "INSERT OR REPLACE INTO activity (id, start_ms, sport, json) VALUES (?1, ?2, ?3, ?4)",
            params![activity.id, activity.start_ms, activity.sport.key(), serde_json::to_string(activity)?],
        )?;
        self.0.execute(
            "INSERT OR REPLACE INTO track (activity, data) VALUES (?1, ?2)",
            params![activity.id, pack(points)],
        )?;
        Ok(())
    }

    fn get<T: DeserializeOwned + Default>(&self, key: &str) -> Result<T> {
        let text: Option<String> =
            self.0.query_row("SELECT json FROM kv WHERE key = ?1", [key], |r| r.get(0)).optional()?;
        Ok(text.map(|t| serde_json::from_str(&t)).transpose()?.unwrap_or_default())
    }

    fn put<T: Serialize>(&self, key: &str, value: &T) -> Result {
        self.0.execute(
            "INSERT OR REPLACE INTO kv (key, json) VALUES (?1, ?2)",
            params![key, serde_json::to_string(value)?],
        )?;
        Ok(())
    }
}

/// The sports used most, for the start screen.
pub fn favourites(activities: &[Activity]) -> Vec<Sport> {
    let mut counts: Vec<(Sport, usize)> = Vec::new();
    for a in activities.iter().take(60) {
        match counts.iter_mut().find(|c| c.0 == a.sport) {
            Some(c) => c.1 += 1,
            None => counts.push((a.sport, 1)),
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.1));
    counts.into_iter().map(|c| c.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::floors::Climbed;
    use paceborne_story::director::Outcome;

    const QUARTER: i64 = 900_000;

    fn recording(id: &str, start_ms: i64) -> Recording {
        Recording {
            activity: Activity { id: id.into(), start_ms, ..Activity::default() },
            points: (0..10)
                .map(|i| Point { t: i * 1000, dist: f64::from(i), moving: true, ..Point::default() })
                .collect(),
            outcomes: vec![Outcome {
                mission: "s01m01".into(),
                finished: true,
                items: [("rope".to_string(), 2)].into(),
                ..Outcome::default()
            }],
            learned_stride: Some(1.1),
            floors: [1000, 2000, QUARTER + 1].map(|ms| Climbed { ms: start_ms + ms, floors: 1 }).to_vec(),
        }
    }

    #[test]
    fn opens_and_reads_while_another_process_writes() {
        let dir = std::env::temp_dir().join(format!("paceborne-store-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir).unwrap();
        store.save(&recording("a", 1000).activity, None).unwrap();
        store.db.execute_batch("BEGIN IMMEDIATE; INSERT INTO kv (key, json) VALUES ('x', '1')").unwrap();
        let begin = std::time::Instant::now();
        let other = Store::open(&dir).unwrap();
        assert_eq!(other.activities().unwrap().len(), 1);
        assert!(begin.elapsed() < Duration::from_secs(5), "it waited for the one that writes");
        store.db.execute_batch("ROLLBACK").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_activities_over_a_restart() {
        let dir = std::env::temp_dir().join(format!("paceborne-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = Store::open(&dir).unwrap();
        store.save_recording(&recording("a", 1000), 5).unwrap();
        store.save_recording(&recording("b", 2000), 6).unwrap();
        health::save_floors(&store.db, "b", &recording("b", 2000).floors).unwrap();
        let floors = store.readings_of(paceborne_health::Kind::Floors, 0, 2 * QUARTER).unwrap();
        assert_eq!(
            floors.iter().map(|r| r.value).collect::<Vec<_>>(),
            [2.0, 2.0, 1.0, 1.0],
            "once, though saved twice"
        );
        drop(store);
        let mut store = Store::open(&dir).unwrap();
        let all = store.activities().unwrap();
        assert_eq!(all.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(store.points("a").unwrap(), recording("a", 0).points);
        let story = store.story().unwrap();
        assert_eq!((story.missions["s01m01"].times, story.base.items["rope"]), (2, 4));
        assert!(store.profile().unwrap().stride_for(Sport::Run) > 1.0);
        store.delete("a", 10).unwrap();
        assert!(store.activity("a").unwrap().is_none());
        assert_eq!(store.bin().unwrap()[0].1, 10);
        store.bring_back("a").unwrap();
        assert!(store.activity("a").unwrap().is_some());
        store.delete("a", 10).unwrap();
        store.purge(10).unwrap();
        assert_eq!(store.bin().unwrap().len(), 1);
        store.purge(11).unwrap();
        assert!(store.bin().unwrap().is_empty());
        assert!(store.points("a").unwrap().is_empty());
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn two_connections_see_each_other() {
        let dir = std::env::temp_dir().join(format!("paceborne-store-two-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (a, mut b) = (Store::open(&dir).unwrap(), Store::open(&dir).unwrap());
        let before = a.version().unwrap();
        b.save_recording(&recording("x", 1), 1).unwrap();
        assert_ne!(a.version().unwrap(), before);
        assert_eq!(a.activities().unwrap().len(), 1);
        drop((a, b));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ids_differ() {
        assert_ne!(new_id(5), new_id(6));
        assert!(new_id(1_700_000_000_000) < new_id(1_700_000_001_000));
    }
}
