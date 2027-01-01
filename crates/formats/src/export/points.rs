// SPDX-License-Identifier: Apache-2.0
//! Pages of data points as an online health service hands them out: an object with a list, in which
//! every point has one named value beside its source. Times are UTC with the zone beside them, a
//! daily value has only its date, and whole numbers stand in quotes.

use super::{buckets::Buckets, table::from_wall, Item, Sink, Zone};
use crate::{
    names,
    raw::Build,
    reading::{Kind, Stage, StageKind},
    time, Reading, Recording, Result, Sleep,
};
use paceborne_core::track::Summary;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

const SOURCE: &str = "online";

/// The name of a value, its kind, where its number stands, what one unit is worth, and whether it
/// comes so often that it is joined.
const VALUES: &[(&str, Kind, &str, f64, bool)] = &[
    ("steps", Kind::Steps, "count", 1.0, true),
    ("distance", Kind::Distance, "millimeters", 0.001, true),
    ("floors", Kind::Floors, "count", 1.0, true),
    ("activeEnergyBurned", Kind::ActiveEnergy, "kcal", 1.0, true),
    ("heartRate", Kind::HeartRate, "beatsPerMinute", 1.0, true),
    ("oxygenSaturation", Kind::Oxygen, "percentage", 1.0, true),
    ("dailyRestingHeartRate", Kind::RestingHeart, "beatsPerMinute", 1.0, false),
    ("dailyHeartRateVariability", Kind::HeartVariability, "averageHeartRateVariabilityMilliseconds", 1.0, false),
    ("dailyOxygenSaturation", Kind::Oxygen, "averagePercentage", 1.0, false),
    ("dailyRespiratoryRate", Kind::Breathing, "breathsPerMinute", 1.0, false),
    ("dailyVo2Max", Kind::Vo2Max, "vo2Max", 1.0, false),
    ("weight", Kind::Weight, "weightGrams", 0.001, false),
    ("bodyFat", Kind::BodyFat, "percentage", 1.0, false),
    ("coreBodyTemperature", Kind::BodyTemperature, "temperatureCelsius", 1.0, false),
    ("bloodGlucose", Kind::Glucose, "bloodGlucoseMilligramsPerDeciliter", 1.0 / 18.0156, false),
    ("hydrationLog", Kind::Water, "amountConsumed/milliliters", 1.0, false),
];

#[derive(Deserialize)]
struct Page {
    #[serde(rename = "dataPoints")]
    points: Vec<Value>,
}

/// The value at a path such as `interval/startTime`.
fn at<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('/').try_fold(v, |v, key| v.get(key))
}

fn text<'a>(v: &'a Value, path: &str) -> Option<&'a str> {
    at(v, path)?.as_str()
}

fn num(v: &Value, path: &str) -> Option<f64> {
    match at(v, path)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => crate::xml::number(s),
        _ => None,
    }
}

fn moment(v: &Value, path: &str) -> Option<i64> {
    time::iso(text(v, path)?).map(|t| t.ms)
}

/// `3600s`, in minutes.
fn zone_of(v: &Value, path: &str) -> Option<i32> {
    Some((crate::xml::number(text(v, path)?.strip_suffix('s')?)? / 60.0).round() as i32)
}

/// What the point says about where it comes from.
fn origin(point: &Value) -> &str {
    let named = ["device/displayName", "device/manufacturer", "application/packageName"];
    let source = point.get("dataSource").unwrap_or(&Value::Null);
    named.iter().find_map(|p| text(source, p).filter(|t| !t.trim().is_empty())).unwrap_or("")
}

/// Start and end. A sample is a moment, a day its midnight on the wall.
fn when(v: &Value, zone: &Zone) -> Option<(i64, i64)> {
    if let Some(start) = moment(v, "interval/startTime") {
        return Some((start, moment(v, "interval/endTime").unwrap_or(start)));
    }
    if let Some(ms) = moment(v, "sampleTime/physicalTime") {
        return Some((ms, ms));
    }
    let part = |key: &str| num(v, key).map(|n| n as u32);
    let (y, m, d) = (part("date/year")?, part("date/month")?, part("date/day")?);
    let ms = from_wall(time::local(&format!("{y:04}-{m:02}-{d:02}"))?, zone);
    Some((ms, ms))
}

pub fn json(_: &str, data: &[u8], zone: &Zone, sink: &mut Sink) -> Result<bool> {
    // Every other object without this name is not looked at twice.
    if !data.windows(12).take(4096).any(|w| w == b"\"dataPoints\"") {
        return Ok(false);
    }
    let Ok(page) = serde_json::from_slice::<Page>(data) else { return Ok(false) };
    let mut often: BTreeMap<&str, Buckets> = BTreeMap::new();
    for point in &page.points {
        let from = origin(point);
        if let Some(v) = point.get("sleep") {
            sleep(v, from).into_iter().for_each(|s| sink(Item::Sleep(s)));
        } else if let Some(v) = point.get("exercise") {
            exercise(v, from, zone).into_iter().for_each(|r| sink(Item::Recording(Box::new(r))));
        }
        for (name, kind, path, factor, joined) in VALUES {
            let Some(v) = point.get(name) else { continue };
            let Some(((start, end), value)) = when(v, zone).zip(num(v, path)) else { continue };
            if *joined {
                let b = often.entry(name).or_insert_with(|| Buckets::new(*kind, SOURCE));
                b.origin(from);
                b.add(start, value * factor);
            } else if let Some(r) = Reading::new(*kind, start, end, value * factor, SOURCE) {
                sink(Item::Reading(r.from(from)));
            }
        }
    }
    often.into_values().for_each(|b| b.finish(sink));
    Ok(true)
}

fn stage(v: &Value) -> Option<Stage> {
    let kind = match text(v, "type")? {
        "AWAKE" => StageKind::Awake,
        "RESTLESS" => StageKind::Restless,
        "ASLEEP" => StageKind::Asleep,
        "LIGHT" => StageKind::Light,
        "DEEP" => StageKind::Deep,
        "REM" => StageKind::Rem,
        _ => return None,
    };
    Some(Stage { kind, start_ms: moment(v, "startTime")?, end_ms: moment(v, "endTime")? })
}

fn sleep(v: &Value, origin: &str) -> Option<Sleep> {
    let stages = v.get("stages").and_then(Value::as_array).map(|l| l.iter().filter_map(stage).collect());
    let (start, end) = (moment(v, "interval/startTime")?, moment(v, "interval/endTime")?);
    let mut s = Sleep::new(start, end, stages.unwrap_or_default(), SOURCE)?;
    s.offset_min = zone_of(v, "interval/startUtcOffset");
    s.nap = at(v, "metadata/nap").and_then(Value::as_bool) == Some(true);
    s.origin = origin.into();
    Some(s)
}

fn exercise(v: &Value, origin: &str, zone: &Zone) -> Option<Recording> {
    let (start, end) = (moment(v, "interval/startTime")?, moment(v, "interval/endTime")?);
    let elapsed = (end - start) as f64 / 1000.0;
    let moving = text(v, "activeDuration").and_then(|t| crate::xml::number(t.strip_suffix('s')?));
    let sum = |key: &str| num(v, &format!("metricsSummary/{key}"));
    let said = Summary {
        meters: sum("distanceMillimeters").unwrap_or(0.0) / 1000.0,
        moving_s: moving.filter(|s| *s > 0.0).unwrap_or(elapsed),
        elapsed_s: elapsed,
        ascent: sum("elevationGainMillimeters").map(|m| m / 1000.0),
        avg_heart: sum("averageHeartRateBeatsPerMinute"),
        kcal: sum("caloriesKcal"),
        steps: sum("steps").filter(|s| *s > 0.0).map(|s| s as u32),
        ..Summary::default()
    };
    Build {
        sport: names::sport_like(&text(v, "exerciseType").unwrap_or("").replace('_', " ")),
        note: text(v, "notes").unwrap_or("").into(),
        origin: if origin.is_empty() { super::ACCOUNT } else { origin }.into(),
        start_ms: Some(start),
        offset_min: zone_of(v, "interval/startUtcOffset").or(Some(zone(start))),
        said,
        ..Build::default()
    }
    .finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{export::read_all, Found};
    use paceborne_core::Sport;
    use serde_json::json;

    fn read(points: Value) -> Found {
        // An hour east of Greenwich.
        read_all("page.json", json!({ "dataPoints": points }).to_string().as_bytes(), &|_| 60).unwrap()
    }

    fn minute(n: u32, name: &str, inner: Value) -> Value {
        let mut v = inner;
        v["interval"] = json!({
            "startTime": format!("2026-05-01T08:{n:02}:00Z"), "endTime": format!("2026-05-01T08:{:02}:00Z", n + 1),
            "startUtcOffset": "3600s", "endUtcOffset": "3600s",
        });
        json!({ name: v, "dataSource": { "device": { "displayName": "Left wrist" } } })
    }

    #[test]
    fn counts_are_joined_and_whole_numbers_stand_in_quotes() {
        let steps = (0..20).map(|n| minute(n, "steps", json!({ "count": "100" }))).collect();
        let found = read(steps);
        let sums: Vec<_> = found.readings.iter().map(|r| (r.kind, r.value, r.origin.as_str())).collect();
        assert_eq!(sums, [(Kind::Steps, 1500.0, "Left wrist"), (Kind::Steps, 500.0, "Left wrist")]);
        let found = read(json!([minute(3, "distance", json!({ "millimeters": "81500" }))]));
        assert!((found.readings[0].value - 81.5).abs() < 1e-9);
    }

    #[test]
    fn a_day_starts_at_midnight_on_the_wall() {
        let found = read(json!([
            { "dailyRestingHeartRate": { "date": { "year": 2026, "month": 5, "day": 1 }, "beatsPerMinute": "52" } },
            { "weight": { "sampleTime": { "physicalTime": "2026-05-01T06:30:00Z" }, "weightGrams": 71_400.0 } },
        ]));
        let list: Vec<_> = found.readings.iter().map(|r| (r.kind, time::write(r.start_ms))).collect();
        assert_eq!(list[0].0, Kind::RestingHeart);
        assert!(list[0].1.starts_with("2026-04-30T23:00:00"), "{}", list[0].1);
        assert!(list[1].0 == Kind::Weight && (found.readings[1].value - 71.4).abs() < 1e-9);
    }

    #[test]
    fn nights_keep_their_stages() {
        let part = |kind: &str, from: &str, to: &str| json!({ "type": kind, "startTime": format!("2026-05-01T{from}:00Z"), "endTime": format!("2026-05-01T{to}:00Z") });
        let found = read(json!([{ "sleep": {
            "interval": { "startTime": "2026-05-01T00:00:00Z", "endTime": "2026-05-01T06:00:00Z", "startUtcOffset": "3600s" },
            "stages": [part("LIGHT", "00:00", "03:00"), part("DEEP", "03:00", "05:00"), part("REM", "05:00", "06:00")],
            "metadata": { "nap": false },
        } }]));
        let night = &found.sleeps[0];
        assert_eq!((night.stages.len(), night.offset_min, night.nap), (3, Some(60), false));
        assert!((night.asleep_min() - 360.0).abs() < 1e-9);
    }

    #[test]
    fn an_exercise_becomes_an_activity() {
        let found = read(json!([{ "exercise": {
            "interval": { "startTime": "2026-05-01T08:00:00Z", "endTime": "2026-05-01T08:31:00Z", "startUtcOffset": "7200s" },
            "exerciseType": "TRAIL_RUN", "activeDuration": "1800s", "notes": "Up the hill",
            "metricsSummary": { "distanceMillimeters": 5_200_000.0, "steps": "4900", "averageHeartRateBeatsPerMinute": "148" },
        } }]));
        let a = &found.recordings[0].activity;
        assert_eq!((a.sport, a.offset_min, a.note.as_str()), (Sport::TrailRun, 120, "Up the hill"));
        assert_eq!((a.summary.meters, a.summary.moving_s, a.summary.steps), (5200.0, 1800.0, Some(4900)));
    }

    #[test]
    fn damage_and_other_objects_are_left_alone() {
        assert!(read_all("a.json", b"{\"something\": []}", &|_| 0).is_err());
        let mut all =
            json!([{}, { "steps": {} }, { "steps": { "count": "x" } }, { "sleep": 3 }, null, { "exercise": {} }]);
        let page = json!({ "dataPoints": all }).to_string();
        assert!(read_all("page.json", page.as_bytes(), &|_| 0).is_err());
        all.as_array_mut().unwrap().push(minute(0, "steps", json!({ "count": "7" })));
        let found = read(all);
        assert!(found.readings.len() == 1 && found.sleeps.is_empty() && found.recordings.is_empty());
    }
}
