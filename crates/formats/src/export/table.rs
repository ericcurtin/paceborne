// SPDX-License-Identifier: Apache-2.0
//! Tables with a line of names, separated by commas, semicolons or tabs. First the parts that all
//! readers share, then a reader for tables of unknown origin.

use super::{Item, Sink, Zone};
use crate::{names, raw::Build, reading::Kind, time, xml::number, Error, Reading, Result};
use csv::{ReaderBuilder, StringRecord};
use paceborne_core::{sport::Sport, track::Summary};

pub struct Table {
    /// In small letters.
    pub names: Vec<String>,
    pub rows: Vec<StringRecord>,
}

pub struct Row<'a> {
    table: &'a Table,
    row: &'a StringRecord,
}

impl Table {
    pub fn read(data: &[u8]) -> Result<Table> {
        let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
        let first = data.split(|b| *b == b'\n').next().unwrap_or(data);
        let count = |c: u8| first.iter().filter(|b| **b == c).count();
        let mark = (*b",;\t").into_iter().max_by_key(|c| (count(*c), *c == b',')).unwrap_or(b',');
        let mut reader = ReaderBuilder::new().delimiter(mark).flexible(true).has_headers(false).from_reader(data);
        let mut names = Vec::new();
        let mut rows = Vec::new();
        for (i, record) in reader.byte_records().enumerate() {
            let record = StringRecord::from_byte_record_lossy(record.map_err(crate::damaged)?);
            if i == 0 {
                names = record.iter().map(|n| n.trim().to_lowercase()).collect();
            } else {
                rows.push(record);
            }
        }
        if names.is_empty() {
            return Err(Error::Empty);
        }
        Ok(Table { names, rows })
    }

    pub fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        self.rows.iter().map(|row| Row { table: self, row })
    }

    pub fn place(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.place(name).is_some()
    }
}

impl<'a> Row<'a> {
    /// The text in the first column with this name.
    pub fn text(&self, name: &str) -> Option<&'a str> {
        self.at(self.table.place(name)?)
    }

    pub fn at(&self, column: usize) -> Option<&'a str> {
        self.row.get(column).map(str::trim).filter(|t| !t.is_empty())
    }

    /// The day, with the time of day from a column of its own.
    fn when(&self, day: usize, clock: Option<usize>) -> Option<String> {
        let day = self.at(day)?;
        let clock = clock.and_then(|c| self.at(c)).filter(|_| time::day(day).is_some());
        Some(clock.map_or_else(|| day.to_string(), |c| format!("{day} {c}")))
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        number(self.text(name)?)
    }

    /// The last column with this name. Some tables have the same name twice, first rounded for
    /// people and later exact.
    pub fn last_number(&self, name: &str) -> Option<f64> {
        let mut places = (0..self.table.names.len()).rev().filter(|i| self.table.names[*i] == name);
        places.find_map(|i| number(self.at(i)?))
    }
}

/// A time with a zone, or one on the wall for which `zone` is asked.
pub fn moment(text: &str, zone: &Zone) -> Option<i64> {
    let named = text.trim_end().ends_with(['Z', 'z']) || text.trim_end().ends_with("UTC");
    let t = time::iso(text)?;
    Some(if named || t.offset_min.is_some() { t.ms } else { from_wall(t.ms, zone) })
}

pub fn from_wall(wall_ms: i64, zone: &Zone) -> i64 {
    wall_ms - i64::from(zone(wall_ms)) * 60_000
}

/// Parts of a column name, the kind it stands for, and what one unit is worth.
const COLUMNS: &[(&[&str], Kind, f64)] = &[
    (&["resting", "heart"], Kind::RestingHeart, 1.0),
    (&["resting", "hr"], Kind::RestingHeart, 1.0),
    (&["rhr"], Kind::RestingHeart, 1.0),
    (&["hrv"], Kind::HeartVariability, 1.0),
    (&["rmssd"], Kind::HeartVariability, 1.0),
    (&["heart", "variability"], Kind::HeartVariability, 1.0),
    (&["steps"], Kind::Steps, 1.0),
    (&["step count"], Kind::Steps, 1.0),
    (&["floors"], Kind::Floors, 1.0),
    (&["heart", "rate"], Kind::HeartRate, 1.0),
    (&["bpm"], Kind::HeartRate, 1.0),
    (&["pulse"], Kind::HeartRate, 1.0),
    (&["spo2"], Kind::Oxygen, 1.0),
    (&["oxygen"], Kind::Oxygen, 1.0),
    (&["respiratory"], Kind::Breathing, 1.0),
    (&["breathing"], Kind::Breathing, 1.0),
    (&["body fat"], Kind::BodyFat, 1.0),
    (&["fat", "%"], Kind::BodyFat, 1.0),
    (&["weight", "lb"], Kind::Weight, 0.453_592_37),
    (&["weight", "gram"], Kind::Weight, 0.001),
    (&["weight"], Kind::Weight, 1.0),
    (&["water", "oz"], Kind::Water, 29.5735),
    (&["water", "(l)"], Kind::Water, 1000.0),
    (&["water"], Kind::Water, 1.0),
    (&["glucose", "mg"], Kind::Glucose, 1.0 / 18.0156),
    (&["glucose"], Kind::Glucose, 1.0),
    (&["vo2"], Kind::Vo2Max, 1.0),
    (&["distance", "km"], Kind::Distance, 1000.0),
    (&["distance", "mi"], Kind::Distance, 1609.344),
    (&["distance", "m)"], Kind::Distance, 1.0),
    (&["active", "calories"], Kind::ActiveEnergy, 1.0),
    (&["calories", "burned"], Kind::TotalEnergy, 1.0),
];

fn kind_of(name: &str) -> Option<(Kind, f64)> {
    let plain = name.replace('_', " ");
    COLUMNS.iter().find(|(parts, ..)| parts.iter().all(|p| plain.contains(p))).map(|(_, k, f)| (*k, *f))
}

const TIMES: &[&str] =
    &["timestamp", "datetime", "date time", "date/time", "start time", "start", "start date", "date", "day", "time"];

/// Columns that name a run.
const RUNS: &[&str] = &["mission", "episode", "workout", "pace", "title", "name", "route"];

/// Daily values or activities from any table whose column names can be understood.
pub fn read(data: &[u8], zone: &Zone, sink: &mut Sink) -> Result<()> {
    let table = Table::read(data)?;
    let when = TIMES.iter().find_map(|n| table.place(n)).ok_or(Error::Unknown)?;
    // The day and the time of day may stand in two columns.
    let clock = table.place("time").filter(|t| *t != when && table.names[when].contains("date"));
    let sport = ["sport", "activity type", "type", "activity"].iter().find_map(|n| table.place(n));
    let has = |parts: &[&str]| table.names.iter().any(|n| parts.iter().any(|p| n.contains(p)));
    if sport.is_some() && has(&["distance", "duration", "time"]) {
        return activities(&table, when, clock, sport, zone, sink);
    }
    // A log of a running app has no column for the sport, but it says what each run was.
    if has(&["distance"]) && has(&["duration", "moving", "elapsed"]) && has(RUNS) {
        return activities(&table, when, clock, None, zone, sink);
    }
    let columns: Vec<(usize, Kind, f64)> = table
        .names
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != when)
        .filter_map(|(i, n)| kind_of(n).map(|(k, f)| (i, k, f)))
        .collect();
    if columns.is_empty() {
        return Err(Error::Unknown);
    }
    for row in table.rows() {
        let Some(text) = row.when(when, clock) else { continue };
        let Some(ms) = moment(&text, zone) else { continue };
        let day = time::day(&text).is_some();
        for (i, kind, factor) in &columns {
            let sums = matches!(
                kind,
                Kind::Steps | Kind::Floors | Kind::Distance | Kind::ActiveEnergy | Kind::TotalEnergy | Kind::Water
            );
            // A line for a day alone holds the sum of that day.
            let end = if day && sums { ms + 86_400_000 } else { ms };
            let value = row.at(*i).and_then(number).map(|v| v * factor);
            if let Some(r) = value.and_then(|v| Reading::new(*kind, ms, end, v, "csv")) {
                sink(Item::Reading(r));
            }
        }
    }
    Ok(())
}

fn activities(
    table: &Table,
    when: usize,
    clock: Option<usize>,
    sport: Option<usize>,
    zone: &Zone,
    sink: &mut Sink,
) -> Result<()> {
    let find = |parts: &[&str]| table.names.iter().position(|n| parts.iter().all(|p| n.contains(p)));
    let distance = find(&["distance"]);
    let length = find(&["moving"]).or(find(&["duration"])).or(find(&["elapsed"]));
    // Without any of these, a column "time" beside a date is how long it took.
    let (length, clock) = if length.is_none() { (clock, None) } else { (length, clock) };
    let whole = find(&["elapsed"]);
    let title = ["title", "name", "mission", "episode", "workout"].iter().find_map(|n| find(&[*n]));
    let words = find(&["note"]).or(find(&["comment"])).or(find(&["description"]));
    let energy = find(&["calories"]).or(find(&["kcal"]));
    let heart = find(&["av", "h", "r"]).filter(|i| table.names[*i].contains("hr") || table.names[*i].contains("heart"));
    // Without a unit in the name, a mean above 1000 can only be metres.
    let mean = {
        let all: Vec<f64> = table.rows().filter_map(|r| number(r.at(distance?)?)).filter(|d| *d > 0.0).collect();
        all.iter().sum::<f64>() / all.len().max(1) as f64
    };
    let factor = match distance.map(|i| table.names[i].as_str()) {
        Some(n) if n.contains("km") || n.contains("kilomet") => 1000.0,
        Some(n) if n.contains("(m)") || n.contains("meters") || n.contains("metres") => 1.0,
        Some(n) if n.contains("mi") => 1609.344,
        _ if mean > 1000.0 => 1.0,
        _ => 1000.0,
    };
    let minutes = length.is_some_and(|i| table.names[i].contains("min"));
    let seconds = |text: &str| {
        let v = time::clock(text)?;
        Some(if minutes && !text.contains(':') { v * 60.0 } else { v })
    };
    for row in table.rows() {
        let Some(start) = row.when(when, clock).and_then(|t| moment(&t, zone)) else { continue };
        let moving = length.and_then(|i| seconds(row.at(i)?)).unwrap_or(0.0);
        let said = Summary {
            meters: distance.and_then(|i| number(row.at(i)?)).unwrap_or(0.0).max(0.0) * factor,
            moving_s: moving,
            elapsed_s: whole.and_then(|i| seconds(row.at(i)?)).unwrap_or(moving),
            kcal: energy.and_then(|i| number(row.at(i)?)).filter(|k| *k > 0.0),
            avg_heart: heart.and_then(|i| number(row.at(i)?)).filter(|h| (30.0..240.0).contains(h)),
            ..Summary::default()
        };
        let build = Build {
            sport: sport.map_or(Sport::Run, |i| names::sport_like(row.at(i).unwrap_or(""))),
            note: words.and_then(|i| row.at(i)).unwrap_or("").into(),
            name: title.filter(|t| Some(*t) != sport).and_then(|i| row.at(i)).unwrap_or("").into(),
            start_ms: Some(start),
            offset_min: Some(zone(start)),
            said,
            ..Build::default()
        };
        if let Some(r) = build.finish() {
            sink(Item::Recording(Box::new(r)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{
        export::{read_all, tests::UTC},
        reading::Kind,
        Error,
    };
    use paceborne_core::sport::Sport;

    #[test]
    fn daily_values_from_any_table() {
        let text = "Date;Steps;Resting heart rate;Weight (lbs);Mood\n2026-05-01;8123;54;160,5;good\n2026-05-02;;55;;\nrubbish;1;2;3;4\n";
        let found = read_all("my.csv", text.as_bytes(), &|_| 120).unwrap();
        let get = |k| found.readings.iter().filter(|r| r.kind == k).map(|r| r.value).collect::<Vec<_>>();
        assert_eq!((get(Kind::Steps), get(Kind::RestingHeart)), (vec![8123.0], vec![54.0, 55.0]));
        assert!((get(Kind::Weight)[0] - 72.8).abs() < 0.01);
        let r = &found.readings[0];
        // Midnight on the wall, two hours east.
        assert_eq!((r.start_ms, r.end_ms - r.start_ms), (1_777_593_600_000 - 7_200_000, 86_400_000));
    }

    #[test]
    fn day_and_time_in_two_columns() {
        let text = "Date,Time,Heart rate (bpm)\n05/01/26,08:00:00,61\n";
        let found = read_all("my.csv", text.as_bytes(), UTC).unwrap();
        assert_eq!((found.readings[0].start_ms, found.readings[0].value), (1_777_622_400_000, 61.0));
    }

    #[test]
    fn activities_from_any_table() {
        let text = "Activity Type,Date,Title,Distance,Moving Time,Elapsed Time,Avg HR\nTrail Running,2026-05-01 08:00:00,Hill,10.5,1:02:03,1:10:00,151\nCycling,2026-05-02 08:00:00,,40.0,1:30:00,1:30:00,--\n";
        let found = read_all("my.csv", text.as_bytes(), UTC).unwrap();
        let a = &found.recordings[0].activity;
        assert_eq!((a.sport, a.name.as_str(), a.summary.meters), (Sport::TrailRun, "Hill", 10_500.0));
        assert_eq!((a.summary.moving_s, a.summary.elapsed_s, a.summary.avg_heart), (3723.0, 4200.0, Some(151.0)));
        assert_eq!(found.recordings[1].activity.sport, Sport::Ride);
    }

    #[test]
    fn a_log_of_runs_needs_no_column_for_the_sport() {
        let text = "Date,Time,Mission,Distance (km),Duration,Average pace,Calories,Notes\n2026-05-01,18:10:00,The first one,4.25,00:26:12,6:10,309,Rain\n2026-05-02,18:10,,3,00:20:00,,,\n";
        let found = read_all("log.csv", text.as_bytes(), UTC).unwrap();
        assert_eq!((found.recordings.len(), found.readings.len()), (2, 0));
        let a = &found.recordings[0].activity;
        assert_eq!((a.sport, a.name.as_str(), a.note.as_str()), (Sport::Run, "The first one", "Rain"));
        assert_eq!((a.summary.meters, a.summary.moving_s, a.summary.kcal), (4250.0, 1572.0, Some(309.0)));
        assert_eq!(a.start_ms, 1_777_659_000_000);
    }

    #[test]
    fn unknown_tables_say_so() {
        assert!(matches!(read_all("x.csv", b"a,b\n1,2\n", UTC), Err(Error::Unknown)));
        assert!(matches!(read_all("x.csv", b"date,mood\n2026-05-01,2\n", UTC), Err(Error::Unknown)));
    }
}
