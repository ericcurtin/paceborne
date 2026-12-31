// SPDX-License-Identifier: Apache-2.0
//! Photos of activities and of the body. They stay in the database, so they are in every backup.

use crate::{Result, Store};
use paceborne_core::{geo::Pos, Activity};
use rusqlite::{params, OptionalExtension as _, Transaction};

/// Photos of the body belong to no activity.
pub const BODY: &str = "body";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Photo {
    pub id: String,
    /// Or [`BODY`].
    pub activity: String,
    pub taken_ms: Option<i64>,
    /// Where the camera says it was taken.
    pub pos: Option<Pos>,
    pub text: String,
    /// A small JPEG for lists.
    pub small: Vec<u8>,
}

impl Store {
    /// `data` is the whole picture as JPEG.
    pub fn add_photo(&self, photo: &Photo, data: &[u8]) -> Result {
        self.db.execute(
            "INSERT INTO photo (id, activity, taken_ms, lat, lon, text, small, data) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                photo.id,
                photo.activity,
                photo.taken_ms,
                photo.pos.map(|p| p.lat),
                photo.pos.map(|p| p.lon),
                photo.text,
                photo.small,
                data
            ],
        )?;
        Ok(())
    }

    /// In the order in which they were taken.
    pub fn photos(&self, activity: &str) -> Result<Vec<Photo>> {
        let mut query = self.db.prepare(
            "SELECT id, activity, taken_ms, lat, lon, text, small FROM photo WHERE activity = ?1
             ORDER BY taken_ms IS NULL, taken_ms, id",
        )?;
        let rows = query.query_map([activity], |r| {
            let (lat, lon): (Option<f64>, Option<f64>) = (r.get(3)?, r.get(4)?);
            Ok(Photo {
                id: r.get(0)?,
                activity: r.get(1)?,
                taken_ms: r.get(2)?,
                pos: lat.zip(lon).map(|(lat, lon)| Pos::new(lat, lon)),
                text: r.get(5)?,
                small: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The whole picture.
    pub fn photo(&self, id: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.db.query_row("SELECT data FROM photo WHERE id = ?1", [id], |r| r.get(0)).optional()?)
    }

    pub fn write_under_photo(&self, id: &str, text: &str) -> Result {
        self.db.execute("UPDATE photo SET text = ?2 WHERE id = ?1", [id, text])?;
        Ok(())
    }

    pub fn delete_photo(&self, id: &str) -> Result {
        self.db.execute("DELETE FROM photo WHERE id = ?1", [id])?;
        Ok(())
    }
}

/// Gives the photos of some activities to those that take their place, by the time they were taken.
pub(crate) fn hand_over(tx: &Transaction, from: &[String], to: &[Activity]) -> Result {
    let Some(first) = to.first() else { return Ok(()) };
    for old in from {
        let photos: Vec<(String, Option<i64>)> = tx
            .prepare("SELECT id, taken_ms FROM photo WHERE activity = ?1")?
            .query_map([old], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<std::result::Result<_, _>>()?;
        for (id, taken) in photos {
            // How far the time is from each of them.
            let far = |a: &Activity| taken.map_or(0, |t| (a.start_ms - t).max(t - a.end_ms()).max(0));
            let new = to.iter().min_by_key(|a| far(a)).unwrap_or(first);
            tx.execute("UPDATE photo SET activity = ?2 WHERE id = ?1", [&id, &new.id])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::{edit, track::summarize, Point};

    #[test]
    fn photos_follow_their_activity() {
        let mut store = Store::in_memory().unwrap();
        let points: Vec<Point> = (0..=600)
            .map(|i| Point { t: i * 1000, dist: f64::from(i) * 3.0, moving: true, ..Point::default() })
            .collect();
        let start_ms = 1_000_000;
        let a = Activity { id: "a".into(), start_ms, summary: summarize(&points), ..Activity::default() };
        store.save(&a, Some(&points)).unwrap();
        for (id, taken) in [("early", Some(60_000)), ("late", Some(500_000)), ("after", Some(700_000)), ("none", None)]
        {
            let taken_ms = taken.map(|t: i64| t + start_ms);
            let photo = Photo { id: id.into(), activity: "a".into(), taken_ms, ..Photo::default() };
            store.add_photo(&photo, b"picture").unwrap();
        }
        let ids =
            |store: &Store, a: &str| -> Vec<String> { store.photos(a).unwrap().into_iter().map(|p| p.id).collect() };
        let (x, y) = edit::split(&a, &points, 300_000).unwrap();
        let (first, second) = (x.0.id.clone(), y.0.id.clone());
        store.replace(&["a".into()], &[x, y], 1).unwrap();
        assert_eq!(ids(&store, &first), ["early", "none"]);
        assert_eq!(ids(&store, &second), ["late", "after"]);
        store.bring_back(&first).unwrap();
        assert_eq!(ids(&store, "a"), ["early", "late", "after", "none"]);
        store.write_under_photo("late", "The pier").unwrap();
        store.delete_photo("none").unwrap();
        assert_eq!(store.photos("a").unwrap()[1].text, "The pier");
        assert_eq!(store.photo("late").unwrap().unwrap(), b"picture");
        store.delete("a", 5).unwrap();
        store.purge(6).unwrap();
        assert!(store.photos("a").unwrap().is_empty() && store.photo("late").unwrap().is_none());
    }
}
