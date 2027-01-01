// SPDX-License-Identifier: Apache-2.0
//! Turns samples of HealthKit, the store on an iPhone, into readings, sleeps and activities.

use crate::{
    connect::{Batch, Calm},
    Kind, Reading, Sleep, Stage, StageKind,
};
use paceborne_core::{
    track::{Activity, Summary},
    Sport,
};
use paceborne_formats::noted::{Bleeding, Mucus, Sign, What};
use std::collections::BTreeMap;

pub const SOURCE: &str = "healthkit";
pub const SLEEP: &str = "HKCategoryTypeIdentifierSleepAnalysis";
pub const SYSTOLIC: &str = "HKQuantityTypeIdentifierBloodPressureSystolic";
pub const DIASTOLIC: &str = "HKQuantityTypeIdentifierBloodPressureDiastolic";
pub const PRESSURE_UNIT: &str = "mmHg";

const FLOW: &str = "HKCategoryTypeIdentifierMenstrualFlow";
const SPOTTING: &str = "HKCategoryTypeIdentifierIntermenstrualBleeding";
const MUCUS: &str = "HKCategoryTypeIdentifierCervicalMucusQuality";
const OVULATION: &str = "HKCategoryTypeIdentifierOvulationTestResult";
const MINDFUL: &str = "HKCategoryTypeIdentifierMindfulSession";
/// Samples with a word instead of a number that become entries of the diary.
pub const NOTED: [&str; 5] = [MINDFUL, FLOW, SPOTTING, MUCUS, OVULATION];

/// A kind of number in HealthKit, the unit to ask for, and what turns it into ours.
pub struct Quantity {
    pub id: &'static str,
    pub unit: &'static str,
    pub kind: Kind,
    pub times: f64,
}

const fn quantity(id: &'static str, unit: &'static str, kind: Kind, times: f64) -> Quantity {
    Quantity { id, unit, kind, times }
}

pub const QUANTITIES: [Quantity; 18] = [
    quantity("HKQuantityTypeIdentifierStepCount", "count", Kind::Steps, 1.0),
    quantity("HKQuantityTypeIdentifierDistanceWalkingRunning", "m", Kind::Distance, 1.0),
    quantity("HKQuantityTypeIdentifierFlightsClimbed", "count", Kind::Floors, 1.0),
    quantity("HKQuantityTypeIdentifierActiveEnergyBurned", "kcal", Kind::ActiveEnergy, 1.0),
    quantity("HKQuantityTypeIdentifierHeartRate", "count/min", Kind::Heart, 1.0),
    quantity("HKQuantityTypeIdentifierRestingHeartRate", "count/min", Kind::RestingHeart, 1.0),
    quantity("HKQuantityTypeIdentifierHeartRateVariabilitySDNN", "ms", Kind::Hrv, 1.0),
    quantity("HKQuantityTypeIdentifierRespiratoryRate", "count/min", Kind::Breathing, 1.0),
    // Shares, from 0 to 1.
    quantity("HKQuantityTypeIdentifierOxygenSaturation", "%", Kind::Oxygen, 100.0),
    quantity("HKQuantityTypeIdentifierBodyFatPercentage", "%", Kind::BodyFat, 100.0),
    quantity("HKQuantityTypeIdentifierAppleSleepingWristTemperature", "degC", Kind::SkinTemperature, 1.0),
    quantity("HKQuantityTypeIdentifierBodyTemperature", "degC", Kind::BodyTemperature, 1.0),
    quantity("HKQuantityTypeIdentifierVO2Max", "ml/(kg*min)", Kind::Vo2Max, 1.0),
    quantity("HKQuantityTypeIdentifierBodyMass", "kg", Kind::Weight, 1.0),
    // Grams of sugar become millimoles with its molar mass.
    quantity("HKQuantityTypeIdentifierBloodGlucose", "mg/dL", Kind::Glucose, 1.0 / 18.0156),
    quantity("HKQuantityTypeIdentifierDietaryWater", "L", Kind::Water, 1.0),
    quantity("HKQuantityTypeIdentifierDietaryEnergyConsumed", "kcal", Kind::Food, 1.0),
    quantity("HKQuantityTypeIdentifierBasalBodyTemperature", "degC", Kind::BodyTemperature, 1.0),
];

/// One sample, whatever it is of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub id: String,
    pub app: String,
    pub device: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub offset_min: i32,
    /// The number, the phase of a sleep, or the kind of a workout.
    pub value: f64,
}

impl Sample {
    fn reading(&self, kind: Kind, value: f64) -> Reading {
        Reading {
            kind,
            start_ms: self.start_ms,
            end_ms: self.end_ms,
            value,
            value2: None,
            source: SOURCE.into(),
            origin: self.app.clone(),
            device: self.device.clone(),
            record: self.id.clone(),
        }
    }
}

pub fn readings(quantity: &Quantity, samples: &[Sample]) -> Vec<Reading> {
    if quantity.kind == Kind::Heart {
        return minutes(samples);
    }
    samples.iter().map(|s| s.reading(quantity.kind, s.value * quantity.times)).collect()
}

/// A watch writes a value every few seconds. A mean and a peak for each minute say as much.
fn minutes(samples: &[Sample]) -> Vec<Reading> {
    let mut all: BTreeMap<(&str, i64), Vec<&Sample>> = BTreeMap::new();
    for s in samples.iter().filter(|s| (25.0..=240.0).contains(&s.value)) {
        all.entry((&s.app, s.start_ms.div_euclid(60_000))).or_default().push(s);
    }
    let mean = |s: &[&Sample]| s.iter().map(|s| s.value).sum::<f64>() / s.len() as f64;
    all.into_iter()
        .map(|((app, minute), s)| Reading {
            start_ms: minute * 60_000,
            end_ms: minute * 60_000 + 60_000,
            value2: Some(s.iter().fold(0.0, |max, s| s.value.max(max))),
            // The same minute has the same name in every read.
            record: format!("{app}-{minute}"),
            ..s[0].reading(Kind::Heart, mean(&s))
        })
        .collect()
}

/// The two halves of a blood pressure are samples of their own with the same time.
pub fn pressure(systolic: &[Sample], diastolic: &[Sample]) -> Vec<Reading> {
    let low: BTreeMap<(i64, &str), f64> = diastolic.iter().map(|d| ((d.start_ms, d.app.as_str()), d.value)).collect();
    let both = |s: &Sample| {
        let value2 = Some(*low.get(&(s.start_ms, s.app.as_str()))?);
        Some(Reading { value2, ..s.reading(Kind::BloodPressure, s.value) })
    };
    systolic.iter().filter_map(both).collect()
}

/// The phase, or nothing for the time in bed.
fn phase(value: f64) -> Option<StageKind> {
    Some(match value as i64 {
        1 => StageKind::Asleep,
        2 => StageKind::Awake,
        3 => StageKind::Light,
        4 => StageKind::Deep,
        5 => StageKind::Rem,
        _ => return None,
    })
}

/// Every phase is a sample of its own. Those of one app without a long gap make one sleep.
pub fn sleeps(samples: &[Sample]) -> Vec<Sleep> {
    const GAP: i64 = 60 * 60_000;
    let mut apps: BTreeMap<&str, Vec<&Sample>> = BTreeMap::new();
    for s in samples.iter().filter(|s| s.end_ms > s.start_ms) {
        apps.entry(&s.app).or_default().push(s);
    }
    let mut out = Vec::new();
    for mut all in apps.into_values() {
        // The time in bed counts only when an app knows nothing better.
        if all.iter().any(|s| phase(s.value).is_some()) {
            all.retain(|s| phase(s.value).is_some());
        }
        all.sort_by_key(|s| (s.start_ms, s.end_ms));
        let mut nights: Vec<Sleep> = Vec::new();
        for s in all {
            let stage = phase(s.value).map(|kind| Stage { from_ms: s.start_ms, to_ms: s.end_ms, kind });
            match nights.last_mut().filter(|n| s.start_ms - n.end_ms <= GAP) {
                Some(night) => {
                    night.end_ms = night.end_ms.max(s.end_ms);
                    night.stages.extend(stage);
                }
                None => nights.push(Sleep {
                    // Named after its start: more phases may come later.
                    record: format!("{}-{}", s.app, s.start_ms),
                    start_ms: s.start_ms,
                    end_ms: s.end_ms,
                    offset_min: s.offset_min,
                    stages: stage.into_iter().collect(),
                    source: SOURCE.into(),
                    origin: s.app.clone(),
                    device: s.device.clone(),
                }),
            }
        }
        out.extend(nights);
    }
    out
}

/// What the numbers of a category in `NOTED` mean.
fn sign(id: &str, value: f64) -> Option<What> {
    Some(match (id, value as i64) {
        (FLOW, 2) => What::Bleeding(Bleeding::Light),
        (FLOW, 3) => What::Bleeding(Bleeding::Medium),
        (FLOW, 4) => What::Bleeding(Bleeding::Heavy),
        (FLOW, 5) => What::Bleeding(Bleeding::None),
        (FLOW, _) => What::Bleeding(Bleeding::Some),
        (SPOTTING, _) => What::Bleeding(Bleeding::Spotting),
        (MUCUS, 1) => What::Mucus(Mucus::Dry),
        (MUCUS, 2) => What::Mucus(Mucus::Sticky),
        (MUCUS, 3) => What::Mucus(Mucus::Creamy),
        (MUCUS, 4) => What::Mucus(Mucus::Watery),
        (MUCUS, 5) => What::Mucus(Mucus::EggWhite),
        (OVULATION, 1) => What::Ovulation(false),
        (OVULATION, 2) => What::Ovulation(true),
        // Not clear, or the rise of another hormone.
        _ => return None,
    })
}

/// Calm sessions and signs of the cycle, `id` being one of `NOTED`.
pub fn noted(id: &str, samples: &[Sample]) -> Batch {
    let mut out = Batch::default();
    for s in samples {
        if id == MINDFUL {
            let calm = Calm {
                record: s.id.clone(),
                start_ms: s.start_ms,
                end_ms: s.end_ms,
                offset_min: s.offset_min,
                title: String::new(),
            };
            out.calm.extend(Some(calm).filter(Calm::is_real));
        } else if let Some(what) = sign(id, s.value) {
            out.signs.push(Sign { start_ms: s.start_ms, offset_min: Some(s.offset_min), what, origin: s.app.clone() });
        }
    }
    out
}

/// Numbers of `HKWorkoutActivityType`, as far as there is a sport for them.
const SPORTS: [(i64, Sport); 41] = [
    (4, Sport::Badminton),
    (6, Sport::Basketball),
    (8, Sport::Boxing),
    (9, Sport::Climb),
    (13, Sport::Ride),
    (14, Sport::Dance),
    (16, Sport::Elliptical),
    (20, Sport::Strength),
    (21, Sport::Golf),
    (24, Sport::Hike),
    (25, Sport::Hockey),
    (28, Sport::Martial),
    (31, Sport::Kayak),
    (35, Sport::Row),
    (36, Sport::Rugby),
    (37, Sport::Run),
    (38, Sport::Sail),
    (39, Sport::IceSkate),
    (41, Sport::Football),
    (43, Sport::Squash),
    (44, Sport::Stairs),
    (45, Sport::Surf),
    (46, Sport::PoolSwim),
    (47, Sport::TableTennis),
    (48, Sport::Tennis),
    (49, Sport::TrackRun),
    (50, Sport::Strength),
    (51, Sport::Volleyball),
    (52, Sport::Walk),
    (57, Sport::Yoga),
    (59, Sport::Core),
    (61, Sport::AlpineSki),
    (62, Sport::Stretch),
    (63, Sport::Hiit),
    (65, Sport::Boxing),
    (66, Sport::Pilates),
    (67, Sport::Snowboard),
    (68, Sport::Stairs),
    (70, Sport::Wheelchair),
    (71, Sport::Wheelchair),
    (77, Sport::Dance),
];

/// The number to write for a sport. The first line of a sport in the table counts.
pub fn sport_number(sport: Sport) -> i64 {
    let near = match sport {
        Sport::TrailRun | Sport::Treadmill => Sport::Run,
        Sport::GravelRide
        | Sport::MountainBike
        | Sport::EBike
        | Sport::Handcycle
        | Sport::Velomobile
        | Sport::IndoorRide => Sport::Ride,
        Sport::TreadmillWalk => Sport::Walk,
        Sport::OpenSwim => Sport::PoolSwim,
        Sport::IndoorRow => Sport::Row,
        Sport::Hybrid => Sport::Hiit,
        other => other,
    };
    SPORTS.iter().find(|s| s.1 == near).map_or(3000, |s| s.0)
}

pub fn activity(sample: &Sample, meters: Option<f64>) -> Activity {
    let seconds = (sample.end_ms - sample.start_ms).max(0) as f64 / 1000.0;
    Activity {
        id: format!("hk-{}", sample.id),
        sport: SPORTS.iter().find(|s| s.0 == sample.value as i64).map_or(Sport::Other, |s| s.1),
        start_ms: sample.start_ms,
        offset_min: sample.offset_min,
        source: SOURCE.into(),
        origin: sample.app.clone(),
        summary: Summary { meters: meters.unwrap_or(0.0), moving_s: seconds, elapsed_s: seconds, ..Summary::default() }
            .whole(),
        ..Activity::default()
    }
}

/// Everything of one read, without what this app wrote itself.
pub fn foreign(mut batch: Batch, own: &str) -> Batch {
    batch.readings.retain(|r| r.origin != own);
    batch.sleeps.retain(|s| s.origin != own);
    batch.activities.retain(|(a, _)| a.origin != own);
    batch.meals.retain(|(_, m)| m.origin != own);
    batch.signs.retain(|s| s.origin != own);
    batch
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    fn sample(id: &str, app: &str, start: i64, end: i64, value: f64) -> Sample {
        Sample { id: id.into(), app: app.into(), start_ms: start, end_ms: end, value, ..Sample::default() }
    }

    fn of(kind: Kind) -> &'static Quantity {
        QUANTITIES.iter().find(|q| q.kind == kind).unwrap()
    }

    #[test]
    fn shares_and_sugar_get_our_units() {
        let one = |kind, value| readings(of(kind), &[sample("a", "x", 0, 0, value)])[0].value;
        assert_eq!(one(Kind::Oxygen, 0.97), 97.0);
        assert!((one(Kind::Glucose, 90.0) - 5.0).abs() < 0.01);
        assert_eq!(one(Kind::Steps, 412.0), 412.0);
    }

    #[test]
    fn a_minute_of_heartbeats_is_one_reading_with_a_name_that_stays() {
        let beats = [
            sample("a", "x", 1000, 1000, 60.0),
            sample("b", "x", 9000, 9000, 64.0),
            sample("c", "x", MIN, MIN, 80.0),
            sample("d", "x", MIN, MIN, 0.0),
        ];
        let all = readings(of(Kind::Heart), &beats);
        assert_eq!(
            all.iter().map(|r| (r.value, r.value2)).collect::<Vec<_>>(),
            [(62.0, Some(64.0)), (80.0, Some(80.0))]
        );
        assert_eq!(all[0].record, readings(of(Kind::Heart), &beats[1..])[0].record);
    }

    #[test]
    fn a_pressure_needs_both_halves() {
        let high = [sample("a", "x", 5, 5, 121.0), sample("b", "x", 9, 9, 130.0)];
        let all = pressure(&high, &[sample("c", "x", 5, 5, 79.0), sample("d", "y", 9, 9, 80.0)]);
        assert_eq!(all.iter().map(|r| (r.value, r.value2)).collect::<Vec<_>>(), [(121.0, Some(79.0))]);
    }

    #[test]
    fn phases_become_nights() {
        let all = [
            sample("bed", "watch", 0, 500 * MIN, 0.0),
            sample("1", "watch", 0, 100 * MIN, 3.0),
            sample("2", "watch", 100 * MIN, 160 * MIN, 4.0),
            sample("3", "watch", 165 * MIN, 200 * MIN, 5.0),
            sample("nap", "watch", 900 * MIN, 930 * MIN, 3.0),
            sample("clock", "phone", 0, 480 * MIN, 0.0),
        ];
        let nights = sleeps(&all);
        assert_eq!(nights.len(), 3);
        let phone = nights.iter().find(|n| n.origin == "phone").unwrap();
        assert!(phone.stages.is_empty() && phone.asleep() == 480.0);
        let night = nights.iter().find(|n| n.origin == "watch" && n.start_ms == 0).unwrap();
        assert_eq!((night.stages.len(), night.end_ms, night.minutes(StageKind::Deep)), (3, 200 * MIN, 60.0));
    }

    #[test]
    fn calm_sessions_and_signs_of_the_cycle() {
        let calm = noted(MINDFUL, &[sample("a", "x", 0, 10 * MIN, 0.0), sample("b", "x", 0, 1000, 0.0)]).calm;
        assert_eq!(calm.iter().map(|c| c.record.as_str()).collect::<Vec<_>>(), ["a"]);
        let of = |id, value| noted(id, &[sample("a", "x", 0, 0, value)]).signs.first().map(|s| s.what);
        assert_eq!(of(FLOW, 1.0), Some(What::Bleeding(Bleeding::Some)));
        assert_eq!(of(FLOW, 5.0), Some(What::Bleeding(Bleeding::None)));
        assert_eq!(of(MUCUS, 4.0), Some(What::Mucus(Mucus::Watery)));
        assert_eq!((of(OVULATION, 2.0), of(OVULATION, 4.0)), (Some(What::Ovulation(true)), None));
    }

    #[test]
    fn a_workout_keeps_its_sport_and_distance() {
        let run = activity(&sample("w", "x", 0, 30 * MIN, 37.0), Some(5000.0));
        assert_eq!((run.sport, run.summary.meters, run.summary.moving_s), (Sport::Run, 5000.0, 1800.0));
        assert_eq!(run.summary.avg_speed, Some(5000.0 / 1800.0));
        assert_eq!(activity(&sample("w", "x", 0, MIN, 3000.0), None).sport, Sport::Other);
        let back = |sport| activity(&sample("w", "x", 0, MIN, sport_number(sport) as f64), None).sport;
        for sport in [Sport::Run, Sport::TrackRun, Sport::Ride, Sport::Strength, Sport::Wheelchair, Sport::Other] {
            assert_eq!(back(sport), sport);
        }
        assert_eq!((back(Sport::Treadmill), back(Sport::EBike)), (Sport::Run, Sport::Ride));
    }

    #[test]
    fn what_was_written_here_stays_out() {
        let readings = readings(of(Kind::Steps), &[sample("a", "me", 0, 1, 5.0), sample("b", "you", 0, 1, 6.0)]);
        let left = foreign(Batch { readings, ..Batch::default() }, "me");
        assert_eq!(left.readings.len(), 1);
    }
}
