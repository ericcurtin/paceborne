// SPDX-License-Identifier: Apache-2.0
//! Reads the records that the Android side hands over from Health Connect.

use crate::{Kind, Reading, Sleep, Stage, StageKind};
use paceborne_core::{
    geo::Pos,
    track::{Activity, Point, Summary},
    Sport,
};
use paceborne_formats::noted::{Bleeding, Meal, Mucus, Sign, Time, What};
use serde::Deserialize;
use std::collections::BTreeMap;

pub const SOURCE: &str = "health-connect";

#[derive(Debug, Default, PartialEq)]
pub struct Batch {
    pub readings: Vec<Reading>,
    pub sleeps: Vec<Sleep>,
    /// With the route, when one could be read.
    pub activities: Vec<(Activity, Vec<Point>)>,
    /// Meals of other apps with the names of their records.
    pub meals: Vec<(String, Meal)>,
    pub calm: Vec<Calm>,
    /// Signs of the cycle.
    pub signs: Vec<Sign>,
    /// Records that are gone at the source.
    pub deleted: Vec<String>,
}

/// A calm session of another app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calm {
    pub record: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub offset_min: i32,
    /// As that app calls it, often nothing.
    pub title: String,
}

/// Shorter ones were begun by mistake.
const CALM_MS: i64 = 30_000;

impl Calm {
    pub fn is_real(&self) -> bool {
        self.end_ms - self.start_ms >= CALM_MS
    }
}

#[derive(Deserialize)]
struct Answer {
    kind: String,
    #[serde(default)]
    records: Vec<Raw>,
    #[serde(default)]
    deleted: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Raw {
    id: String,
    app: String,
    device: String,
    start: i64,
    end: i64,
    offset: i32,
    value: Option<f64>,
    value2: Option<f64>,
    samples: Vec<(i64, f64)>,
    stages: Vec<(i64, i64, i32)>,
    sport: i32,
    title: String,
    has_route: bool,
    route: Vec<(i64, f64, f64, Option<f64>)>,
    name: String,
    meal: i32,
    protein: Option<f64>,
    fat: Option<f64>,
    saturated: Option<f64>,
    carbs: Option<f64>,
    sugar: Option<f64>,
    fibre: Option<f64>,
    salt: Option<f64>,
}

/// A meal with at least one value or a name.
fn meal(raw: Raw) -> Option<(String, Meal)> {
    let meal = Meal {
        start_ms: raw.start,
        offset_min: Some(raw.offset),
        name: raw.name.trim().into(),
        time: match raw.meal {
            1 => Some(Time::Breakfast),
            2 => Some(Time::Lunch),
            3 => Some(Time::Dinner),
            4 => Some(Time::Snack),
            _ => None,
        },
        kcal: raw.value,
        protein: raw.protein,
        fat: raw.fat,
        saturated: raw.saturated,
        carbs: raw.carbs,
        sugar: raw.sugar,
        fibre: raw.fibre,
        salt: raw.salt,
        origin: raw.app,
    };
    let values = [meal.kcal, meal.protein, meal.fat, meal.carbs];
    (!meal.name.is_empty() || values.iter().any(Option::is_some)).then_some((raw.id, meal))
}

/// The signs of the cycle with the numbers of Android.
fn sign(kind: &str, value: Option<f64>) -> Option<What> {
    let number = value.map_or(0, |v| v as i64);
    Some(match (kind, number) {
        ("bleeding", 1) => What::Bleeding(Bleeding::Light),
        ("bleeding", 2) => What::Bleeding(Bleeding::Medium),
        ("bleeding", 3) => What::Bleeding(Bleeding::Heavy),
        ("bleeding", _) => What::Bleeding(Bleeding::Some),
        ("spotting", _) => What::Bleeding(Bleeding::Spotting),
        ("mucus", 1) => What::Mucus(Mucus::Dry),
        ("mucus", 2) => What::Mucus(Mucus::Sticky),
        ("mucus", 3) => What::Mucus(Mucus::Creamy),
        ("mucus", 4) => What::Mucus(Mucus::Watery),
        ("mucus", 5) => What::Mucus(Mucus::EggWhite),
        ("ovulation", 1) => What::Ovulation(true),
        // Number 2 is a high value before the peak: neither of the two.
        ("ovulation", 3) => What::Ovulation(false),
        _ => return None,
    })
}

/// Stage numbers of `SleepSessionRecord.StageType`.
fn stage(number: i32) -> Option<StageKind> {
    Some(match number {
        1 | 3 | 7 => StageKind::Awake,
        2 => StageKind::Asleep,
        4 => StageKind::Light,
        5 => StageKind::Deep,
        6 => StageKind::Rem,
        _ => return None,
    })
}

/// Numbers of `ExerciseSessionType` in Android, as far as there is a sport for them.
const SPORTS: [(i32, Sport); 44] = [
    (1, Sport::Badminton),
    (3, Sport::Basketball),
    (4, Sport::Ride),
    (5, Sport::IndoorRide),
    (6, Sport::Hiit),
    (7, Sport::Boxing),
    (8, Sport::Core),
    (10, Sport::Dance),
    (16, Sport::Golf),
    (20, Sport::Hiit),
    (21, Sport::Hike),
    (22, Sport::Hockey),
    (23, Sport::IceSkate),
    (24, Sport::Martial),
    (25, Sport::Kayak),
    (27, Sport::Pilates),
    (29, Sport::Climb),
    (31, Sport::Row),
    (32, Sport::Rugby),
    (33, Sport::Run),
    (34, Sport::Treadmill),
    (35, Sport::Sail),
    (37, Sport::InlineSkate),
    (38, Sport::AlpineSki),
    (39, Sport::Snowboard),
    (40, Sport::Snowshoe),
    (41, Sport::Football),
    (43, Sport::Squash),
    (44, Sport::Stairs),
    (45, Sport::Strength),
    (46, Sport::Stretch),
    (47, Sport::Surf),
    (48, Sport::OpenSwim),
    (49, Sport::PoolSwim),
    (50, Sport::TableTennis),
    (51, Sport::Tennis),
    (52, Sport::Volleyball),
    (53, Sport::Walk),
    (55, Sport::Strength),
    (56, Sport::Wheelchair),
    (57, Sport::Yoga),
    (59, Sport::Stairs),
    (60, Sport::Elliptical),
    (61, Sport::IndoorRow),
];

const OTHER: i32 = 58;

pub fn sport_number(sport: Sport) -> i32 {
    let near = match sport {
        Sport::TrailRun | Sport::TrackRun => Sport::Run,
        Sport::GravelRide | Sport::MountainBike | Sport::EBike | Sport::Handcycle | Sport::Velomobile => Sport::Ride,
        Sport::TreadmillWalk => Sport::Walk,
        Sport::Hybrid => Sport::Hiit,
        other => other,
    };
    SPORTS.iter().find(|s| s.1 == near).map_or(OTHER, |s| s.0)
}

pub fn read(json: &str) -> Result<Batch, serde_json::Error> {
    let answer: Answer = serde_json::from_str(json)?;
    let mut out = Batch { deleted: answer.deleted, ..Batch::default() };
    for raw in answer.records {
        match answer.kind.as_str() {
            "sleep" => out.sleeps.push(Sleep {
                stages: raw
                    .stages
                    .iter()
                    .filter_map(|s| Some(Stage { from_ms: s.0, to_ms: s.1, kind: stage(s.2)? }))
                    .collect(),
                record: raw.id,
                start_ms: raw.start,
                end_ms: raw.end,
                offset_min: raw.offset,
                source: SOURCE.into(),
                origin: raw.app,
                device: raw.device,
            }),
            "exercise" => out.activities.push(activity(raw)),
            "heart" => minutes(&raw, &mut out.readings),
            "food" => out.meals.extend(meal(raw)),
            "calm" => {
                let calm = Calm {
                    record: raw.id,
                    start_ms: raw.start,
                    end_ms: raw.end,
                    offset_min: raw.offset,
                    title: raw.title,
                };
                out.calm.extend(Some(calm).filter(Calm::is_real));
            }
            kind @ ("bleeding" | "spotting" | "mucus" | "ovulation") => {
                let start_ms = raw.start;
                let of = |what| Sign { start_ms, offset_min: Some(raw.offset), what, origin: raw.app };
                out.signs.extend(sign(kind, raw.value).map(of));
            }
            kind => {
                let (Some(kind), Some(value)) = (Kind::from_key(kind), raw.value) else { continue };
                out.readings.push(Reading {
                    kind,
                    start_ms: raw.start,
                    end_ms: raw.end,
                    value,
                    value2: raw.value2,
                    source: SOURCE.into(),
                    origin: raw.app,
                    device: raw.device,
                    record: raw.id,
                });
            }
        }
    }
    Ok(out)
}

/// A tracker sends a value every few seconds, and a mean for each minute says as much.
fn minutes(raw: &Raw, out: &mut Vec<Reading>) {
    let mut all: BTreeMap<i64, (f64, f64, f64)> = BTreeMap::new();
    for (ms, bpm) in raw.samples.iter().filter(|s| (25.0..=240.0).contains(&s.1)) {
        let m = all.entry(ms.div_euclid(60_000)).or_insert((0.0, 0.0, 0.0));
        *m = (m.0 + bpm, m.1 + 1.0, m.2.max(*bpm));
    }
    out.extend(all.into_iter().map(|(minute, (sum, n, max))| Reading {
        kind: Kind::Heart,
        start_ms: minute * 60_000,
        end_ms: minute * 60_000 + 60_000,
        value: sum / n,
        value2: Some(max),
        source: SOURCE.into(),
        origin: raw.app.clone(),
        device: raw.device.clone(),
        record: raw.id.clone(),
    }));
}

fn activity(raw: Raw) -> (Activity, Vec<Point>) {
    let mut points = Vec::new();
    let mut dist = 0.0;
    let mut last: Option<Pos> = None;
    for (ms, lat, lon, alt) in &raw.route {
        let pos = Pos::new(*lat, *lon);
        dist += last.map_or(0.0, |l| l.distance(pos));
        last = Some(pos);
        points.push(Point {
            t: (ms - raw.start).max(0) as u32,
            pos: Some(pos),
            alt: alt.map(|a| a as f32),
            dist,
            moving: true,
            ..Point::default()
        });
    }
    let seconds = (raw.end - raw.start) as f64 / 1000.0;
    let summary = Summary { meters: dist, moving_s: seconds, elapsed_s: seconds, ..Summary::default() }.whole();
    let mut activity = Activity {
        id: format!("hc-{}", raw.id),
        sport: SPORTS.iter().find(|s| s.0 == raw.sport).map_or(Sport::Other, |s| s.1),
        name: raw.title,
        start_ms: raw.start,
        offset_min: raw.offset,
        source: SOURCE.into(),
        origin: raw.app,
        summary,
        ..Activity::default()
    };
    if raw.has_route && points.is_empty() {
        // Android gives routes of other apps only while Paceborne is on the screen.
        activity.extra.insert("route_waiting".into(), true.into());
    }
    (activity, points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_a_wrist_tracker_writes() {
        let steps = r#"{"kind":"steps","records":[{"id":"a","app":"com.example","device":"Band 6","start":0,"end":60000,"offset":60,"value":97}],"deleted":["old"]}"#;
        let batch = read(steps).unwrap();
        assert_eq!((batch.readings[0].kind, batch.readings[0].value), (Kind::Steps, 97.0));
        assert_eq!(batch.deleted, ["old"]);
        let heart = r#"{"kind":"heart","records":[{"id":"h","app":"x","device":"","start":0,"end":120000,
            "samples":[[1000,60],[6000,62],[61000,80],[62000,250]]}],"deleted":[]}"#;
        let batch = read(heart).unwrap();
        assert_eq!(batch.readings.iter().map(|r| r.value).collect::<Vec<_>>(), [61.0, 80.0]);
        let sleep = r#"{"kind":"sleep","records":[{"id":"s","app":"x","start":0,"end":3600000,
            "stages":[[0,600000,1],[600000,1800000,4],[1800000,3000000,5],[3000000,3600000,6]]}]}"#;
        let sleep = &read(sleep).unwrap().sleeps[0];
        assert_eq!((sleep.asleep(), sleep.minutes(StageKind::Deep), sleep.has_stages()), (50.0, 20.0, true));
    }

    #[test]
    fn an_exercise_with_and_without_its_route() {
        let text = r#"{"kind":"exercise","records":[
            {"id":"e","app":"x","start":1000,"end":601000,"sport":33,"title":"","has_route":true},
            {"id":"f","app":"x","start":1000,"end":601000,"sport":53,"has_route":true,"route":[[1000,50.0,8.0,null],[601000,50.01,8.0,12.5]]}]}"#;
        let all = read(text).unwrap().activities;
        assert_eq!(all[0].0.sport, Sport::Run);
        assert_eq!(all[0].0.extra["route_waiting"], true);
        assert!((all[1].0.summary.meters - 1112.0).abs() < 1.0 && all[1].1.len() == 2);
    }

    #[test]
    fn sports_go_out_and_come_back() {
        for sport in [Sport::Run, Sport::Walk, Sport::Ride, Sport::Treadmill, Sport::Strength, Sport::Hiit] {
            let number = sport_number(sport);
            assert!(SPORTS.contains(&(number, sport)), "{sport:?}");
        }
        assert_eq!(sport_number(Sport::Garden), OTHER);
    }

    #[test]
    fn meals_calm_sessions_and_signs_of_the_cycle() {
        let food = r#"{"kind":"food","records":[
            {"id":"m","app":"com.example","start":1000,"end":2000,"offset":60,"value":640,"name":"Rice and beans","meal":2,"protein":22,"salt":1.5},
            {"id":"empty","app":"com.example","start":1000,"end":2000,"offset":60,"name":"","meal":0}]}"#;
        let meals = read(food).unwrap().meals;
        assert_eq!(meals.len(), 1);
        let (record, m) = &meals[0];
        assert_eq!((record.as_str(), m.time, m.kcal, m.fat), ("m", Some(Time::Lunch), Some(640.0), None));
        let calm = r#"{"kind":"calm","records":[{"id":"c","app":"x","start":0,"end":600000,"offset":0,"title":"Evening"},
            {"id":"d","app":"x","start":0,"end":5000,"offset":0}]}"#;
        assert_eq!(read(calm).unwrap().calm.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Evening"]);
        let signs = |kind: &str, value: i32| {
            let text = format!(
                r#"{{"kind":"{kind}","records":[{{"id":"s","app":"x","start":5,"end":5,"offset":0,"value":{value}}}]}}"#
            );
            read(&text).unwrap().signs.first().map(|s| s.what)
        };
        assert_eq!(signs("bleeding", 0), Some(What::Bleeding(Bleeding::Some)));
        assert_eq!(signs("spotting", 0), Some(What::Bleeding(Bleeding::Spotting)));
        assert_eq!(signs("mucus", 5), Some(What::Mucus(Mucus::EggWhite)));
        assert_eq!((signs("mucus", 6), signs("ovulation", 0)), (None, None));
        assert_eq!(
            (signs("ovulation", 1), signs("ovulation", 3)),
            (Some(What::Ovulation(true)), Some(What::Ovulation(false)))
        );
    }

    #[test]
    fn damaged_answers_are_errors() {
        assert!(read("{").is_err());
        assert_eq!(read(r#"{"kind":"unheard-of","records":[{"id":"a"}]}"#).unwrap(), Batch::default());
    }
}
