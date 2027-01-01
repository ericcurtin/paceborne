// SPDX-License-Identifier: Apache-2.0
//! What a race could take, from recent best efforts. Always a range.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

pub const HALF: f64 = 21_097.5;
pub const MARATHON: f64 = 42_195.0;

/// Riegel 1981: time grows with distance to the power of 1.06.
pub fn riegel(seconds: f64, from_m: f64, to_m: f64) -> f64 {
    seconds * (to_m / from_m).powf(1.06)
}

/// Oxygen in ml per kg and minute for running at a speed in metres per minute (Daniels and Gilbert
/// 1979).
fn oxygen(per_minute: f64) -> f64 {
    -4.60 + 0.182258 * per_minute + 0.000104 * per_minute * per_minute
}

/// The speed in metres per second that needs this much oxygen.
pub fn speed_at(oxygen: f64) -> f64 {
    let (a, b, c) = (0.000104, 0.182258, -4.60 - oxygen);
    (((b * b - 4.0 * a * c).max(0.0).sqrt() - b) / (2.0 * a) / 60.0).max(0.0)
}

/// The share of the maximum that can be held for some minutes (Daniels and Gilbert 1979).
fn share(minutes: f64) -> f64 {
    0.8 + 0.1894393 * (-0.012778 * minutes).exp() + 0.2989558 * (-0.1932605 * minutes).exp()
}

/// The running fitness that a race shows: the VO2 max that would explain it with usual economy.
pub fn running_index(meters: f64, seconds: f64) -> f64 {
    let minutes = seconds / 60.0;
    oxygen(meters / minutes) / share(minutes)
}

/// The time for a distance at a running fitness. Longer times always mean a lower index, so the
/// answer is found by halving.
pub fn time_for(index: f64, meters: f64) -> f64 {
    let (mut fast, mut slow) = (meters / 12.0, meters / 0.7);
    for _ in 0..60 {
        let mid = (fast + slow) / 2.0;
        if running_index(meters, mid) > index {
            fast = mid;
        } else {
            slow = mid;
        }
    }
    (fast + slow) / 2.0
}

/// The speed that can be held for an hour.
pub fn threshold_speed(index: f64) -> f64 {
    let (mut near, mut far) = (3000.0, 30_000.0);
    for _ in 0..60 {
        let mid = (near + far) / 2.0;
        if time_for(index, mid) < 3600.0 {
            near = mid;
        } else {
            far = mid;
        }
    }
    near / 3600.0
}

/// A best effort from a race or from training.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub meters: f64,
    pub seconds: f64,
    pub day: NaiveDate,
    pub race: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prediction {
    pub meters: f64,
    /// Seconds: a very good day, the likely time, a hard day.
    pub fast: f64,
    pub likely: f64,
    pub slow: f64,
    pub from: Shown,
}

/// Best efforts older than this say little about today.
pub const FRESH_DAYS: i64 = 90;

/// An estimate is not known to the second.
pub fn rough(seconds: f64) -> String {
    paceborne_core::units::clock((seconds / 5.0).round() * 5.0)
}

/// Efforts between 1500 m and the marathon count. The one that promises the most leads, after a
/// deduction for how far away its distance is. For a flat course in good weather.
pub fn predict(shown: &[Shown], meters: f64, today: NaiveDate) -> Option<Prediction> {
    let useful = |s: &&Shown| {
        let age = (today - s.day).num_days();
        s.meters >= 1500.0 && s.seconds > 0.0 && (0..=FRESH_DAYS).contains(&age) && s.meters / s.seconds < 7.5
    };
    let doubt = |s: &Shown| 0.015 + 0.02 * (meters / s.meters).ln().abs() + if s.race { 0.0 } else { 0.01 };
    let guess = |s: &Shown| {
        let (a, b) = (riegel(s.seconds, s.meters, meters), time_for(running_index(s.meters, s.seconds), meters));
        (a.min(b), (a + b) / 2.0, a.max(b))
    };
    let best = shown.iter().filter(useful).min_by(|a, b| {
        let value = |s: &Shown| guess(s).1 * (1.0 + doubt(s));
        value(a).total_cmp(&value(b))
    })?;
    let (low, likely, high) = guess(best);
    let doubt = doubt(best);
    let mut slow = high * (1.0 + doubt * 1.5);
    let mut likely = likely;
    if meters > 30_000.0 && best.meters < 25_000.0 {
        // For most people the marathon is slower than the formulas say (Vickers and Vertosick 2016).
        likely *= 1.03;
        slow = slow.max(best.seconds * (meters / best.meters).powf(1.15));
    }
    Some(Prediction { meters, fast: low * (1.0 - doubt), likely, slow, from: *best })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::day;

    fn shown(meters: f64, minutes: f64) -> Shown {
        Shown { meters, seconds: minutes * 60.0, day: day("2026-05-01"), race: true }
    }

    #[test]
    fn the_index_matches_known_pairs() {
        // Well-known equal races of the published formula: 5 km in 19:57, 10 km in 41:21, a
        // marathon in 3:10:49 all stand for 50.
        for (m, s) in [(5000.0, 1197.0), (10_000.0, 2481.0), (MARATHON, 11_449.0)] {
            assert!((running_index(m, s) - 50.0).abs() < 0.15, "{m}: {}", running_index(m, s));
            assert!((time_for(50.0, m) - s).abs() < 25.0);
        }
        assert!((oxygen(speed_at(40.0) * 60.0) - 40.0).abs() < 1e-6);
        assert!((threshold_speed(50.0) - 3.95).abs() < 0.08, "{}", threshold_speed(50.0));
    }

    #[test]
    fn predictions_are_ranges_that_hold_the_effort() {
        let list = [shown(5000.0, 25.0), shown(10_000.0, 52.0)];
        let today = day("2026-05-20");
        let mut last = 0.0;
        for m in [5000.0, 10_000.0, HALF, MARATHON] {
            let p = predict(&list, m, today).unwrap();
            assert!(p.fast < p.likely && p.likely < p.slow, "{p:?}");
            assert!(p.likely > last);
            last = p.likely;
        }
        let five = predict(&list, 5000.0, today).unwrap();
        assert!((five.likely - 1500.0).abs() < 10.0);
        let marathon = predict(&list, MARATHON, today).unwrap();
        assert!((marathon.slow - marathon.fast) / marathon.likely > 0.1, "a long way off");
        assert!((3.9..4.5).contains(&(marathon.likely / 3600.0)), "{}", marathon.likely / 3600.0);
    }

    #[test]
    fn old_and_short_efforts_do_not_count() {
        assert_eq!(predict(&[shown(5000.0, 25.0)], 10_000.0, day("2026-12-01")), None);
        assert_eq!(predict(&[shown(400.0, 1.2)], 10_000.0, day("2026-05-02")), None);
        assert_eq!(predict(&[shown(5000.0, 5.0)], 10_000.0, day("2026-05-02")), None, "a car");
        assert_eq!(predict(&[], 10_000.0, day("2026-05-02")), None);
    }
}
