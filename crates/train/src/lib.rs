// SPDX-License-Identifier: Apache-2.0
//! What the numbers of an activity and of a history mean, and plans for what comes next. Every
//! method is public and named in `explain` and in docs/TRAINING.md. Dates come in as arguments.

pub mod ask;
pub mod athlete;
pub mod best;
pub mod courses;
pub mod critical;
pub mod drift;
pub mod effort;
pub mod explain;
pub mod facts;
pub mod find;
pub mod fitness;
pub mod grade;
pub mod insight;
pub mod pacing;
pub mod plan;
pub mod race;
pub mod race_view;
pub mod repeats;
pub mod rest;
pub mod ride;
pub mod sample;
pub mod strengths;
pub mod suggest;
pub mod totals;
pub mod vo2;
pub mod weather;
pub mod zones;

pub use athlete::Athlete;
pub use effort::{Effort, Method};

use chrono::{DateTime, NaiveDate};
use paceborne_core::track::{Activity, Point};

/// The local day on which an activity began.
pub fn day_of(activity: &Activity) -> NaiveDate {
    day_at(activity.start_ms, activity.offset_min)
}

pub fn day_at(ms: i64, offset_min: i32) -> NaiveDate {
    DateTime::from_timestamp_millis(ms + i64::from(offset_min) * 60_000).unwrap_or_default().date_naive()
}

/// Seconds between two points, or 0 when the later one was not in motion or nothing was recorded
/// for more than a minute.
pub(crate) fn step_s(a: &Point, b: &Point) -> f64 {
    let dt = f64::from(b.t.saturating_sub(a.t)) / 1000.0;
    if b.moving && dt <= 60.0 {
        dt
    } else {
        0.0
    }
}

/// The value in the middle.
pub(crate) fn median(mut values: Vec<f64>) -> Option<f64> {
    values.retain(|v| v.is_finite());
    values.sort_by(f64::total_cmp);
    let n = values.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(values[n / 2]),
        _ => Some((values[n / 2 - 1] + values[n / 2]) / 2.0),
    }
}

/// A straight line through points by least squares: slope, height at zero, and the share of the
/// spread that it explains.
pub(crate) fn line(points: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    let n = points.len() as f64;
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let syy: f64 = points.iter().map(|p| (p.1 - my).powi(2)).sum();
    if points.len() < 2 || sxx <= 0.0 {
        return None;
    }
    let slope = sxy / sxx;
    let fit = if syy > 0.0 { sxy * sxy / (sxx * syy) } else { 1.0 };
    Some((slope, my - slope * mx, fit))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    /// Points at an even speed, one a second.
    pub fn steady(seconds: u32, speed: f64, heart: Option<u8>) -> Vec<Point> {
        (0..=seconds)
            .map(|i| Point {
                t: i * 1000,
                dist: f64::from(i) * speed,
                alt: Some(20.0),
                speed: Some(speed as f32),
                heart,
                moving: true,
                ..Point::default()
            })
            .collect()
    }

    #[test]
    fn days_follow_the_local_clock() {
        let a = Activity { start_ms: 1_777_676_400_000, ..Activity::default() };
        assert_eq!(day_of(&a), day("2026-05-01"));
        assert_eq!(day_of(&Activity { offset_min: 120, ..a }), day("2026-05-02"));
    }

    #[test]
    fn finds_the_line() {
        let (slope, zero, fit) = line(&[(0.0, 1.0), (1.0, 3.0), (2.0, 5.0)]).unwrap();
        assert!((slope - 2.0).abs() < 1e-9 && (zero - 1.0).abs() < 1e-9 && (fit - 1.0).abs() < 1e-9);
        assert_eq!(line(&[(1.0, 1.0), (1.0, 2.0)]), None);
        assert_eq!((median(vec![3.0, 1.0, 2.0]), median(vec![1.0, 2.0]), median(vec![])), (Some(2.0), Some(1.5), None));
    }
}
