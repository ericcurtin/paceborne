// SPDX-License-Identifier: Apache-2.0
//! Everything in open formats, in one archive that any computer can open.

use crate::{Error, Result};
use paceborne_core::{geo::Pos, track::Activity};
use paceborne_formats::{fit, gpx, tcx, zip::ZipWriter, Recording};
use paceborne_health::{Kind, StageKind};
use paceborne_store::Store;
use std::io::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Gpx,
    Tcx,
    Fit,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::Gpx, Format::Tcx, Format::Fit];

    pub fn key(self) -> &'static str {
        match self {
            Format::Gpx => "gpx",
            Format::Tcx => "tcx",
            Format::Fit => "fit",
        }
    }

    pub fn media(self) -> &'static str {
        match self {
            Format::Gpx => "application/gpx+xml",
            Format::Tcx => "application/vnd.garmin.tcx+xml",
            Format::Fit => "application/vnd.ant.fit",
        }
    }

    /// GPX cannot hold an activity without positions.
    pub fn write(self, r: &Recording) -> Result<Vec<u8>> {
        Ok(match self {
            Format::Gpx => gpx::write(r)?.into_bytes(),
            Format::Tcx => tcx::write(r).into_bytes(),
            Format::Fit => fit::write(r),
        })
    }
}

fn wall(ms: i64, offset_min: i32) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp_millis(ms + i64::from(offset_min) * 60_000).unwrap_or_default().naive_utc()
}

/// A name that every system takes, with the start first so that a folder is in order.
pub fn file_name(a: &Activity, format: Format) -> String {
    format!("{}.{}", file_stem(a), format.key())
}

/// The name of a file about this activity, without its ending.
pub fn file_stem(a: &Activity) -> String {
    let title: String = a.title().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).take(60).collect();
    let parts: Vec<&str> = title.split('-').filter(|p| !p.is_empty()).collect();
    format!("{}-{}", wall(a.start_ms, a.offset_min).format("%Y-%m-%d-%H%M"), parts.join("-"))
}

fn utc(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn number(v: Option<f64>) -> String {
    v.map_or(String::new(), |v| format!("{}", (v * 100.0).round() / 100.0))
}

type Rows = csv::Writer<Vec<u8>>;

fn table(head: &[&str]) -> Rows {
    let mut w = csv::Writer::from_writer(Vec::new());
    let _ = w.write_record(head);
    w
}

fn close(w: Rows) -> Result<Vec<u8>> {
    w.into_inner().map_err(|e| Error::Io(e.into_error()))
}

fn row(w: &mut Rows, cells: impl IntoIterator<Item = String>) -> Result<()> {
    w.write_record(cells).map_err(|e| Error::Io(e.into()))
}

/// Writes the archive, but no entries of the kinds in `without`. `tell` hears the activities done and in all, and ends the work with `false`.
pub fn everything<W: Write>(
    store: &Store,
    out: W,
    without: &[&str],
    tell: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<W> {
    let mut zip = ZipWriter::to(out);
    zip.add("README.txt", README.as_bytes())?;
    let activities = store.activities()?;
    let mut list = table(&[
        "start_utc",
        "minutes_east_of_utc",
        "sport",
        "name",
        "note",
        "meters",
        "moving_s",
        "elapsed_s",
        "ascent_m",
        "avg_heart_bpm",
        "max_heart_bpm",
        "avg_cadence_per_min",
        "avg_power_w",
        "kcal",
        "steps",
        "gear",
        "felt_1_to_10",
        "race",
        "commute",
        "source",
        "origin",
        "file",
    ]);
    let mut names = std::collections::HashSet::new();
    for (i, a) in activities.iter().enumerate() {
        if !tell(i, activities.len()) {
            return Err(Error::Stopped);
        }
        // Activities without points are only in the table.
        let points = store.points(&a.id)?;
        let mut file = String::new();
        if !points.is_empty() {
            file = format!("activities/{}", file_name(a, Format::Fit));
            if !names.insert(file.clone()) {
                file = format!("activities/{}-{}", a.id, file_name(a, Format::Fit));
            }
            zip.add(&file, &fit::write(&Recording { activity: a.clone(), points }))?;
        }
        let s = &a.summary;
        let yes = |b: bool| if b { "yes" } else { "" }.to_string();
        row(
            &mut list,
            [
                utc(a.start_ms),
                a.offset_min.to_string(),
                a.sport.key().into(),
                a.title(),
                a.note.clone(),
                number(Some(s.meters)),
                number(Some(s.moving_s)),
                number(Some(s.elapsed_s)),
                number(s.ascent),
                number(s.avg_heart),
                s.max_heart.map_or(String::new(), |h| h.to_string()),
                number(s.avg_cadence),
                number(s.avg_power),
                number(s.kcal),
                s.steps.map_or(String::new(), |n| n.to_string()),
                a.gear.clone().unwrap_or_default(),
                a.felt.map_or(String::new(), |f| f.to_string()),
                yes(a.race),
                yes(a.commute),
                a.source.clone(),
                a.origin.clone(),
                file,
            ],
        )?;
    }
    zip.add("activities.csv", &close(list)?)?;
    let mut album = table(&["activity_start_utc", "taken_utc", "latitude", "longitude", "text", "file"]);
    let mut any = false;
    for a in &activities {
        for (i, photo) in store.photos(&a.id)?.iter().enumerate() {
            let day = wall(photo.taken_ms.unwrap_or(a.start_ms), a.offset_min).format("%Y-%m-%d");
            let name = format!("photos/{day}-{}-{}.jpg", a.id, i + 1);
            zip.add(&name, &store.photo(&photo.id)?.unwrap_or_default())?;
            let place = |part: fn(&Pos) -> f64| photo.pos.as_ref().map_or(String::new(), |p| format!("{:.6}", part(p)));
            row(
                &mut album,
                [
                    utc(a.start_ms),
                    photo.taken_ms.map_or(String::new(), utc),
                    place(|p| p.lat),
                    place(|p| p.lon),
                    photo.text.clone(),
                    name,
                ],
            )?;
            any = true;
        }
    }
    if any {
        zip.add("photos.csv", &close(album)?)?;
    }

    for (i, photo) in store.photos(paceborne_store::BODY)?.iter().enumerate() {
        let day = wall(photo.taken_ms.unwrap_or(0), 0).format("%Y-%m-%d");
        zip.add(&format!("photos/body-{day}-{}.jpg", i + 1), &store.photo(&photo.id)?.unwrap_or_default())?;
    }

    for kind in Kind::ALL {
        let all = store.readings_of(*kind, i64::MIN / 4, i64::MAX / 4)?;
        if all.is_empty() {
            continue;
        }
        let mut w = table(&["start_utc", "end_utc", "value", "second_value", "unit", "source", "origin", "device"]);
        for r in all {
            let unit = kind.unit().to_string();
            row(
                &mut w,
                [
                    utc(r.start_ms),
                    utc(r.end_ms),
                    number(Some(r.value)),
                    number(r.value2),
                    unit,
                    r.source,
                    r.origin,
                    r.device,
                ],
            )?;
        }
        zip.add(&format!("health/{}.csv", kind.key()), &close(w)?)?;
    }

    let nights = store.sleeps(i64::MIN / 4, i64::MAX / 4)?;
    if !nights.is_empty() {
        let mut w = table(&["night_start_utc", "minutes_east_of_utc", "from_utc", "to_utc", "stage", "origin"]);
        for n in &nights {
            let (start, east) = (utc(n.start_ms), n.offset_min.to_string());
            row(
                &mut w,
                [start.clone(), east.clone(), start.clone(), utc(n.end_ms), "in-bed".into(), n.origin.clone()],
            )?;
            for s in &n.stages {
                let stage = match s.kind {
                    StageKind::Awake => "awake",
                    StageKind::Light => "light",
                    StageKind::Deep => "deep",
                    StageKind::Rem => "rem",
                    StageKind::Asleep => "asleep",
                };
                row(
                    &mut w,
                    [start.clone(), east.clone(), utc(s.from_ms), utc(s.to_ms), stage.into(), n.origin.clone()],
                )?;
            }
        }
        zip.add("health/sleep.csv", &close(w)?)?;
    }
    for (name, json) in store.written_by_hand(without)? {
        zip.add(&format!("{name}.json"), json.as_bytes())?;
    }
    Ok(zip.close()?)
}

const README: &str = "Everything that Paceborne knows, in open formats.

activities.csv     one line for each activity, with the name of its file
activities/        the activities second by second, as FIT files
photos/            photos of the activities and of the body, with the day in the name
photos.csv         one line for each photo: its activity, when and where, and what is written under it
health/            measured values by kind, one line for each, as CSV; sleep.csv has the nights
diary.json         what was entered by hand: water, meals, weight, moods and so on
lists.json         medicines, foods, recipes, workouts, gear, heart traces and other lists
settings.json      the settings and the progress in the story

Times are in UTC. Metres, seconds, kilograms and litres are used everywhere.
";

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_formats::{export, zip::Zip};
    use std::io::Cursor;

    #[test]
    fn everything_goes_out_and_can_be_read_again() {
        let store = Store::in_memory().unwrap();
        let end = "2026-12-20".parse().unwrap();
        for (mut a, points) in paceborne_train::sample::history(5, end).take(6) {
            a.name = "Hill: \"steep\", / long".into();
            store.save(&a, Some(&points)).unwrap();
        }
        let at = 1_777_622_400_000;
        store
            .add_reading(&paceborne_health::Reading {
                kind: Kind::Weight,
                start_ms: at,
                end_ms: at,
                value: 70.25,
                value2: None,
                source: "manual".into(),
                origin: "paceborne".into(),
                device: String::new(),
                record: "w".into(),
            })
            .unwrap();
        let night = paceborne_health::Sleep {
            record: "tracker-1".into(),
            start_ms: at + 789,
            end_ms: at + 8 * 3_600_000 + 456,
            offset_min: 60,
            stages: Vec::new(),
            source: "health-connect".into(),
            origin: "tracker".into(),
            device: String::new(),
        };
        store.add_sleep(&night).unwrap();
        let data = everything(&store, Vec::new(), &[], &mut |_, _| true).unwrap();
        let mut store = store;
        let take = |store: &mut Store| {
            crate::take::take(store, "a.zip", Cursor::new(data.clone()), &|_| 60, &mut |_| true).unwrap()
        };
        let same = take(&mut store);
        assert_eq!((same.activities, same.known, same.readings, same.nights), (0, 6, 0, 0), "{same:?}");
        assert_eq!(store.sleeps(0, i64::MAX / 4).unwrap(), [night]);
        let mut other = Store::in_memory().unwrap();
        let new = take(&mut other);
        assert_eq!((new.activities, new.readings, new.nights, new.problems.len()), (6, 1, 1, 0), "{new:?}");
        assert_eq!(take(&mut other).nights, 0);
        assert_eq!(other.activities().unwrap()[0].name, "Hill: \"steep\", / long");
        assert_eq!(other.readings_of(Kind::Weight, at - 1, at + 1).unwrap()[0].value, 70.25);

        let mut zip = Zip::open(Cursor::new(data)).unwrap();
        let list = zip.entries().to_vec();
        let text = |zip: &mut Zip<_>, name: &str| {
            let e = list.iter().find(|e| e.name == name).unwrap_or_else(|| panic!("no {name}"));
            zip.bytes(e, 1 << 24).unwrap()
        };
        let table = text(&mut zip, "activities.csv");
        let mut read = csv::Reader::from_reader(table.as_slice());
        let rows: Vec<csv::StringRecord> = read.records().map(|r| r.unwrap()).collect();
        assert_eq!((rows.len(), &rows[0][3]), (6, "Hill: \"steep\", / long"));
        let first = rows[0].get(21).unwrap();
        let back = export::read_all("x.fit", &text(&mut zip, first), &|_| 0).unwrap();
        assert_eq!(back.recordings.len(), 1);
        assert!(String::from_utf8(text(&mut zip, "health/weight.csv")).unwrap().contains("70.25"));
        text(&mut zip, "settings.json");
        assert!(matches!(everything(&store, Vec::new(), &[], &mut |_, _| false), Err(Error::Stopped)));
    }
}
