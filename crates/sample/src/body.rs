// SPDX-License-Identifier: Apache-2.0
//! What a phone and a wrist device would have written.

use crate::{dice, wave, Today, DAYS, HOUR, MINUTE, ORIGIN};
use chrono::{Datelike, Weekday};
use paceborne_health::{Kind, Reading, Sleep, Stage, StageKind};

/// Heart rates every two minutes are kept for this many days. That is enough for the day pages.
const HEART_DAYS: usize = 21;

fn reading(kind: Kind, from: i64, to: i64, value: f64) -> Reading {
    Reading {
        kind,
        start_ms: from,
        end_ms: to,
        value,
        value2: None,
        source: "sample".into(),
        origin: ORIGIN.into(),
        device: "Sample device".into(),
        record: format!("sample-{}-{from}", kind.key()),
    }
}

fn weekend(d: &Today) -> bool {
    matches!(d.day.weekday(), Weekday::Sat | Weekday::Sun)
}

/// Hours after midnight at which the night ended.
fn up(d: &Today) -> f64 {
    6.6 + if weekend(d) { 1.1 } else { 0.0 } + 0.35 * wave(d.n, 20) + 0.6 * d.ill
}

/// The share of the steps of a day that falls into each hour from 6 to 22.
const HOURS: [f64; 17] = [2.0, 7.0, 9.0, 4.0, 3.0, 4.0, 10.0, 8.0, 3.0, 4.0, 5.0, 10.0, 11.0, 8.0, 6.0, 4.0, 2.0];

pub fn readings(d: &Today) -> Vec<Reading> {
    let mut out = Vec::new();
    let mood = wave(d.n, 2);
    let steps =
        (7200.0 + 1500.0 * d.along + 2300.0 * mood) * (1.0 - 0.75 * d.ill) * if weekend(d) { 1.15 } else { 1.0 };
    let steps = steps.max(900.0);
    let sum: f64 = HOURS.iter().sum();
    for (i, part) in HOURS.iter().enumerate() {
        let hour = d.at(6.0 + i as f64);
        let n = (steps * part / sum * (0.4 + 1.2 * dice(d.n, 40 + i as u64))).round();
        // Steps come in a walk of some minutes and not evenly over the hour.
        let long = ((n / 95.0).ceil() as i64).clamp(1, 50) * MINUTE;
        out.push(reading(Kind::Steps, hour + 4 * MINUTE, hour + 4 * MINUTE + long, n));
        out.push(reading(Kind::Distance, hour + 4 * MINUTE, hour + 4 * MINUTE + long, (n * 0.72).round()));
        out.push(reading(Kind::ActiveEnergy, hour + 4 * MINUTE, hour + 4 * MINUTE + long, (n * 0.03).round()));
    }
    let floors = (6.0 + 4.0 * wave(d.n, 3)).max(0.0) * (1.0 - d.ill);
    out.push(reading(Kind::Floors, d.at(8.0), d.at(8.2), floors.round()));
    if let Some(run) = d.run {
        let end = run.start + (run.seconds * 1000.0) as i64;
        out.push(reading(Kind::Steps, run.start, end, (run.seconds / 60.0 * 166.0).round()));
        out.push(reading(Kind::Distance, run.start, end, run.meters.round()));
        out.push(reading(Kind::ActiveEnergy, run.start, end, (run.meters / 1000.0 * 68.0).round()));
    }
    // A walk that nobody recorded, two days ago.
    if d.n as u64 + 3 == DAYS {
        for m in 0..34 {
            let at = d.at(14.4) + m * MINUTE;
            out.push(reading(Kind::Steps, at, at + MINUTE, 104.0 + (m % 7) as f64));
        }
    }
    if d.bare {
        return out;
    }
    let morning = d.at(up(d));
    let oxygen = 96.4 + 0.6 * wave(d.n, 7) - 0.9 * d.ill;
    let mut night = |kind, value: f64, digits: i32| {
        let f = 10f64.powi(digits);
        out.push(reading(kind, morning, morning, (value * f).round() / f));
    };
    let rest = rest_heart(d);
    night(Kind::RestingHeart, rest, 0);
    night(Kind::Hrv, (41.0 + 6.0 * d.along + 4.5 * wave(d.n, 5)) * (1.0 - 0.32 * d.ill), 0);
    night(Kind::Breathing, 14.2 + 0.35 * wave(d.n, 6) + 2.4 * d.ill, 1);
    night(Kind::Oxygen, oxygen, 0);
    night(Kind::SkinTemperature, 0.18 * wave(d.n, 8) + 1.1 * d.ill, 1);
    if d.n % 7 == 6 {
        night(Kind::Vo2Max, 40.5 + 2.4 * d.along + 0.3 * wave(d.n, 9), 1);
    }
    if d.n + 3 >= DAYS as usize {
        // One value every five minutes for the last nights.
        out.extend((0..84).map(|i| {
            let at = morning - (85 - i) * 5 * MINUTE;
            reading(Kind::Oxygen, at, at, (oxygen + 1.1 * wave(d.n, 3000 + i as u64)).round().min(100.0))
        }));
    }
    if d.n + HEART_DAYS >= DAYS as usize {
        out.extend(heart(d, rest));
    }
    out
}

fn rest_heart(d: &Today) -> f64 {
    59.0 - 4.0 * d.along + 1.1 * wave(d.n, 4) + 9.0 * d.ill
}

fn heart(d: &Today, rest: f64) -> Vec<Reading> {
    (0..720)
        .map(|i| {
            let at = d.start + i * 2 * MINUTE;
            let hour = i as f64 / 30.0;
            let noise = 5.0 * wave(d.n, 1000 + i as u64);
            let slot = hour as usize;
            let busy = if (6..23).contains(&slot) { HOURS[slot - 6] } else { 0.0 };
            // The walk of the hour is in its first minutes.
            let walk = if i % 30 >= 2 && i % 30 < 10 { 3.0 * busy } else { 0.0 };
            let value = match d.run {
                Some(r) if at >= r.start && at < r.start + (r.seconds * 1000.0) as i64 => {
                    let warm = ((at - r.start) as f64 / (8 * MINUTE) as f64).min(1.0);
                    110.0 + 38.0 * warm + noise
                }
                _ if hour < up(d) => rest + 3.0 + 0.6 * noise,
                // Meetings before noon.
                _ if (9.5..11.5).contains(&hour) => rest + 21.0 + noise,
                // Bad news on the last day.
                _ if d.n + 1 == DAYS as usize && (15.4..15.75).contains(&hour) => rest + 52.0 + noise,
                // The quarter of an hour after a breathing exercise.
                _ if crate::diary::breathes(d) && (22.0..22.25).contains(&hour) => rest + 6.0 + 0.6 * noise,
                _ => rest + 12.0 + walk + noise,
            };
            reading(Kind::Heart, at, at, value.round())
        })
        .collect()
}

/// About ninety minutes each: light, deep early in the night, light, REM late in the night.
pub fn sleep(d: &Today, offset_min: i32) -> Option<Sleep> {
    if d.bare {
        return None;
    }
    let end = d.at(up(d));
    let long = (7.55 + 0.55 * wave(d.n, 21) + if weekend(d) { 0.6 } else { 0.0 } + 0.7 * d.ill).clamp(4.8, 9.8);
    let start = end - (long * HOUR as f64) as i64;
    let mut stages = Vec::new();
    let mut at = start;
    let mut add = |kind, minutes: f64| {
        let to = (at + (minutes * MINUTE as f64) as i64).min(end);
        if to > at {
            stages.push(Stage { from_ms: at, to_ms: to, kind });
        }
        at = to;
    };
    add(StageKind::Awake, 6.0 + 5.0 * dice(d.n, 22));
    for round in 0..7u64 {
        let k = round as f64;
        let change = 1.0 + 0.2 * wave(d.n, 30 + round);
        add(StageKind::Light, 28.0 * change);
        add(StageKind::Deep, (34.0 - 11.0 * k).max(0.0) * change);
        add(StageKind::Light, 18.0 * change);
        add(StageKind::Rem, (8.0 + 8.0 * k).min(34.0) * change);
        if dice(d.n, 50 + round) < 0.45 + 0.4 * d.ill {
            add(StageKind::Awake, 3.0 + 9.0 * dice(d.n, 60 + round));
        }
    }
    Some(Sleep {
        record: format!("sample-sleep-{}", d.n),
        start_ms: start,
        end_ms: end,
        offset_min,
        stages,
        source: "sample".into(),
        origin: ORIGIN.into(),
        device: "Sample device".into(),
    })
}
