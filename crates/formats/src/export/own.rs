// SPDX-License-Identifier: Apache-2.0
//! The archive that this app writes itself: `activities.csv` with one line for each activity, its
//! files, and a table for each measured value under `health/`.

use super::{all_bytes, base, table::Table, track, Item, Picture, Sink, OWN};
use crate::{
    raw::Build,
    reading::{Kind, Stage, StageKind},
    time,
    zip::{Entry, Zip},
    Reading, Recording, Result, Sleep,
};
use paceborne_core::{geo::Pos, sport::Sport, track::Summary};
use std::{
    collections::HashMap,
    io::{Read, Seek},
};

/// The names of the tables, the kinds they stand for, and what one unit is worth.
const TABLES: &[(&str, Kind, f64)] = &[
    ("steps", Kind::Steps, 1.0),
    ("distance", Kind::Distance, 1.0),
    ("floors", Kind::Floors, 1.0),
    ("active-energy", Kind::ActiveEnergy, 1.0),
    ("energy", Kind::TotalEnergy, 1.0),
    ("heart", Kind::HeartRate, 1.0),
    ("resting-heart", Kind::RestingHeart, 1.0),
    ("hrv", Kind::HeartVariability, 1.0),
    ("oxygen", Kind::Oxygen, 1.0),
    ("breathing", Kind::Breathing, 1.0),
    ("skin-temperature", Kind::SkinTemperatureChange, 1.0),
    ("body-temperature", Kind::BodyTemperature, 1.0),
    ("weight", Kind::Weight, 1.0),
    ("body-fat", Kind::BodyFat, 1.0),
    ("water", Kind::Water, 1000.0),
    ("food", Kind::Food, 1.0),
    ("glucose", Kind::Glucose, 1.0),
    ("blood-pressure", Kind::BloodPressure, 1.0),
    ("vo2max", Kind::Vo2Max, 1.0),
];

/// Whether the first line of `activities.csv` is one of ours.
pub fn has_columns(head: &[u8]) -> bool {
    head.starts_with(b"start_utc,minutes_east_of_utc,sport,")
}

fn moment(text: Option<&str>) -> Option<i64> {
    time::iso(text?).map(|t| t.ms)
}

/// The photos of `photos.csv` without their data, by the start of their activity.
type Photos = HashMap<i64, Vec<(String, Picture)>>;

fn photos(data: &[u8]) -> Result<Photos> {
    let mut all = Photos::new();
    for row in Table::read(data)?.rows() {
        let (Some(start), Some(file)) = (moment(row.text("activity_start_utc")), row.text("file")) else { continue };
        let pos = row.number("latitude").zip(row.number("longitude")).map(|(lat, lon)| Pos::new(lat, lon));
        let text = row.text("text").unwrap_or("").into();
        let picture = Picture { text, taken_ms: moment(row.text("taken_utc")), pos, data: Vec::new() };
        all.entry(start).or_default().push((file.into(), picture));
    }
    Ok(all)
}

fn activities<R: Read + Seek>(
    zip: &mut Zip<R>,
    table: &Entry,
    list: &[Entry],
    done: &mut dyn FnMut(&mut Sink),
    sink: &mut Sink,
) -> Result<()> {
    let root = table.name.trim_end_matches("activities.csv");
    let data = all_bytes(&mut zip.read(table)?)?;
    let mut photos = match list.iter().find(|e| e.name.strip_prefix(root) == Some("photos.csv")) {
        Some(e) => photos(&all_bytes(&mut zip.read(e)?)?)?,
        None => Photos::new(),
    };
    for row in Table::read(&data)?.rows() {
        let file = row.text("file").map(|f| format!("{root}{f}"));
        let entry = file.and_then(|f| list.iter().find(|e| e.name == f));
        let points = match entry.map(|e| zip.read(e).and_then(|mut from| all_bytes(&mut from)).and_then(|d| track(&d)))
        {
            Some(Ok(found)) => found.recordings.into_iter().next(),
            Some(Err(err)) => {
                sink(Item::Problem(format!("{}: {err}", entry.map_or("", |e| base(&e.name)))));
                None
            }
            None => None,
        };
        if entry.is_some() {
            done(sink);
        }
        let heart = |name| row.number(name).filter(|h| (20.0..=250.0).contains(h));
        let build = Build {
            start_ms: moment(row.text("start_utc")),
            said: Summary {
                meters: row.number("meters").unwrap_or(0.0),
                moving_s: row.number("moving_s").unwrap_or(0.0),
                elapsed_s: row.number("elapsed_s").unwrap_or(0.0),
                ascent: row.number("ascent_m"),
                avg_heart: heart("avg_heart_bpm"),
                max_heart: heart("max_heart_bpm"),
                avg_cadence: row.number("avg_cadence_per_min"),
                avg_power: row.number("avg_power_w"),
                kcal: row.number("kcal"),
                ..Summary::default()
            },
            ..Build::default()
        };
        // An activity without points has only its line in the table.
        let Some(mut r): Option<Recording> = points.or_else(|| build.finish()) else { continue };
        let a = &mut r.activity;
        a.sport = row.text("sport").and_then(Sport::from_key).unwrap_or(a.sport);
        a.name = row.text("name").unwrap_or("").into();
        a.note = row.text("note").unwrap_or("").into();
        a.offset_min = row.number("minutes_east_of_utc").map_or(a.offset_min, |m| m as i32);
        a.origin = row.text("origin").unwrap_or("").into();
        a.felt = row.number("felt_1_to_10").filter(|f| (1.0..=10.0).contains(f)).map(|f| f as u8);
        a.race = row.text("race").is_some();
        a.commute = row.text("commute").is_some();
        let start = moment(row.text("start_utc")).unwrap_or(r.activity.start_ms);
        sink(Item::Recording(Box::new(r)));
        for (file, picture) in photos.remove(&start).unwrap_or_default() {
            let Some(e) = list.iter().find(|e| e.name.strip_prefix(root) == Some(file.as_str())) else { continue };
            match zip.read(e).and_then(|mut from| all_bytes(&mut from)) {
                Ok(data) => sink(Item::Picture(Box::new(Picture { data, ..picture }))),
                Err(err) => sink(Item::Problem(format!("{}: {err}", base(&file)))),
            }
        }
    }
    Ok(())
}

fn readings(kind: Kind, factor: f64, data: &[u8], sink: &mut Sink) -> Result<()> {
    for row in Table::read(data)?.rows() {
        let (Some(start), Some(value)) = (moment(row.text("start_utc")), row.number("value")) else { continue };
        let end = moment(row.text("end_utc")).unwrap_or(start);
        if let Some(r) = Reading::new(kind, start, end, value * factor, OWN) {
            let second = row.number("second_value");
            sink(Item::Reading(Reading { second, ..r.from(row.text("origin").unwrap_or("")) }));
        }
    }
    Ok(())
}

/// One night while its lines are read.
struct Night {
    from: i64,
    to: i64,
    east: Option<i32>,
    origin: String,
    stages: Vec<Stage>,
}

impl Night {
    fn give(self, sink: &mut Sink) {
        if let Some(s) = Sleep::new(self.from, self.to, self.stages, OWN) {
            sink(Item::Sleep(Sleep { offset_min: self.east, origin: self.origin, ..s }));
        }
    }
}

fn nights(data: &[u8], sink: &mut Sink) -> Result<()> {
    let mut night: Option<Night> = None;
    for row in Table::read(data)?.rows() {
        let (Some(from), Some(to)) = (moment(row.text("from_utc")), moment(row.text("to_utc"))) else { continue };
        let kind = match row.text("stage") {
            // Each night begins with the line of the whole time in bed.
            Some("in-bed") => {
                let east = row.number("minutes_east_of_utc").map(|m| m as i32);
                let next =
                    Night { from, to, east, origin: row.text("origin").unwrap_or("").into(), stages: Vec::new() };
                if let Some(n) = night.replace(next) {
                    n.give(sink);
                }
                continue;
            }
            Some("awake") => StageKind::Awake,
            Some("light") => StageKind::Light,
            Some("deep") => StageKind::Deep,
            Some("rem") => StageKind::Rem,
            Some("asleep") => StageKind::Asleep,
            _ => continue,
        };
        if let Some(n) = &mut night {
            n.stages.push(Stage { kind, start_ms: from, end_ms: to });
        }
    }
    if let Some(n) = night {
        n.give(sink);
    }
    Ok(())
}

pub fn read<R: Read + Seek>(zip: &mut Zip<R>, list: &[Entry], table: &Entry, sink: &mut Sink) -> Result<()> {
    let health: Vec<&Entry> =
        list.iter().filter(|e| super::in_folder(&e.name, "health") && e.name.ends_with(".csv")).collect();
    let files = list.iter().filter(|e| super::in_folder(&e.name, "activities")).count();
    let (mut n, all) = (0, files + health.len());
    let mut done = |sink: &mut Sink| {
        n += 1;
        sink(Item::Progress(n, all));
    };
    activities(zip, table, list, &mut done, sink)?;
    for e in health {
        let name = base(&e.name).trim_end_matches(".csv");
        let data = zip.read(e).and_then(|mut from| all_bytes(&mut from));
        let result = match (data, TABLES.iter().find(|t| t.0 == name)) {
            (Ok(data), _) if name == "sleep" => nights(&data, sink),
            (Ok(data), Some((_, kind, factor))) => readings(*kind, *factor, &data, sink),
            (Ok(_), None) => Ok(()),
            (Err(err), _) => Err(err),
        };
        if let Err(err) = result {
            sink(Item::Problem(format!("{}: {err}", base(&e.name))));
        }
        done(sink);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::export::{
        read_all,
        tests::{zip, UTC},
    };
    use crate::reading::{Kind, StageKind};
    use paceborne_core::sport::Sport;

    const HEAD: &str = "start_utc,minutes_east_of_utc,sport,name,note,meters,moving_s,elapsed_s,race,commute,file\n";

    #[test]
    fn the_own_archive_comes_back() {
        let table = format!("{HEAD}2026-05-01T08:00:00Z,60,run,\"Hill, long\",wet,5000,1500,1600,yes,,\n");
        let weight = b"start_utc,end_utc,value,second_value,unit,source,origin,device\n2026-05-01T06:00:00Z,2026-05-01T06:00:00Z,70.25,,kg,manual,paceborne,\n";
        let sleep = b"night_start_utc,minutes_east_of_utc,from_utc,to_utc,stage,origin
2026-05-01T22:00:00Z,60,2026-05-01T22:00:00Z,2026-05-02T06:00:00Z,in-bed,x
2026-05-01T22:00:00Z,60,2026-05-01T22:10:00Z,2026-05-02T05:50:00Z,deep,x
2026-05-02T22:00:00Z,60,2026-05-02T22:00:00Z,2026-05-03T06:00:00Z,in-bed,x
";
        let data = zip(&[
            ("activities.csv", table.as_bytes()),
            ("activities/none.txt", b""),
            ("health/weight.csv", weight),
            ("health/sleep.csv", sleep),
            ("diary.json", b"[]"),
        ]);
        let found = read_all("a.zip", &data, &UTC).unwrap();
        assert_eq!(found.problems, Vec::<String>::new());
        let a = &found.recordings[0].activity;
        assert_eq!((a.sport, a.name.as_str(), a.note.as_str()), (Sport::Run, "Hill, long", "wet"));
        assert_eq!((a.offset_min, a.race, a.commute, a.summary.meters), (60, true, false, 5000.0));
        let r = &found.readings[0];
        assert_eq!((r.kind, r.value, r.origin.as_str()), (Kind::Weight, 70.25, "paceborne"));
        assert_eq!(found.sleeps.len(), 2);
        assert_eq!((found.sleeps[0].stages.len(), found.sleeps[0].stages[0].kind), (1, StageKind::Deep));
    }
}
