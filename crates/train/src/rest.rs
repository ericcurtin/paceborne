// SPDX-License-Identifier: Apache-2.0
//! How quickly the heart calms down when an effort ends.

use paceborne_core::track::Point;
use serde::{Deserialize, Serialize};

/// Beats per minute at the end of an effort, and a minute later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fall {
    pub from: u8,
    pub to: u8,
}

impl Fall {
    pub fn beats(&self) -> i32 {
        i32::from(self.from) - i32::from(self.to)
    }
}

const MINUTE_MS: u32 = 60_000;
/// How far a point may be from the time that is looked for.
const NEAR_MS: u32 = 5000;
/// The least share of the maximum heart rate for a real effort.
const HARD: f64 = 0.8;
/// The least heart rate for one when the maximum is not known.
const HARD_BPM: f64 = 145.0;

/// The largest fall within a minute after a hard minute, when the speed fell at least by half.
pub fn fall(points: &[Point], max_heart: Option<f64>) -> Option<Fall> {
    let hard = max_heart.map_or(HARD_BPM, |m| m * HARD);
    let near = |i: usize, t: u32| points[i].t.abs_diff(t) <= NEAR_MS;
    let speed = |a: usize, b: usize| {
        (points[b].dist - points[a].dist) / (f64::from(points[b].t.saturating_sub(points[a].t)) / 1000.0).max(1.0)
    };
    let (mut before, mut after) = (0, 0);
    let mut best: Option<Fall> = None;
    for (i, p) in points.iter().enumerate() {
        while points[before].t + MINUTE_MS < p.t {
            before += 1;
        }
        while after + 1 < points.len() && points[after].t < p.t.saturating_add(MINUTE_MS) {
            after += 1;
        }
        let Some(from) = p.heart.filter(|h| f64::from(*h) >= hard) else { continue };
        if p.t < MINUTE_MS || !near(before, p.t - MINUTE_MS) || !near(after, p.t + MINUTE_MS) {
            continue;
        }
        let (Some(began), Some(to)) = (points[before].heart, points[after].heart.filter(|h| *h > 40)) else { continue };
        // One wrong value is no effort.
        if f64::from(began) < hard * 0.9 || speed(i, after) > speed(before, i) * 0.5 {
            continue;
        }
        let this = Fall { from, to };
        if speed(before, i) > 0.5 && this.beats() > best.map_or(0, |b| b.beats()) {
            best = Some(this);
        }
    }
    best
}

/// What it says beside the last ten before it. Nothing with fewer than three of them.
pub fn words(this: Fall, before: &[Fall]) -> Option<&'static str> {
    let last = &before[..before.len().min(10)];
    if last.len() < 3 {
        return None;
    }
    let mean = last.iter().map(|f| f64::from(f.beats())).sum::<f64>() / last.len() as f64;
    Some(match f64::from(this.beats()) - mean {
        d if d > 6.0 => "Your heart calmed down more quickly than it usually does.",
        d if d < -6.0 => {
            "Your heart calmed down more slowly than it usually does. Heat, little sleep or tired legs can do that."
        }
        _ => "Your heart calmed down as quickly as it usually does.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::steady;

    /// Ten minutes at `hard`, then two at a walk while the heart falls by `by` in a minute.
    fn effort(hard: u8, by: f64, walk: f64) -> Vec<Point> {
        let mut points = steady(720, 3.5, Some(hard));
        let end = 600_000;
        let at = points.iter().find(|p| p.t >= end).unwrap().dist;
        for p in points.iter_mut().filter(|p| p.t > end) {
            let s = f64::from(p.t - end) / 1000.0;
            p.dist = at + walk * s;
            p.heart = Some((f64::from(hard) - by * (s / 60.0).min(1.0)).round() as u8);
        }
        points
    }

    #[test]
    fn the_heart_falls_when_the_effort_ends() {
        assert_eq!(fall(&effort(170, 32.0, 1.0), Some(190.0)), Some(Fall { from: 170, to: 138 }));
        assert_eq!(fall(&effort(170, 32.0, 0.0), None).map(|f| f.beats()), Some(32));
    }

    #[test]
    fn easy_efforts_and_those_that_go_on_say_nothing() {
        assert_eq!(fall(&effort(140, 32.0, 1.0), Some(190.0)), None);
        assert_eq!(fall(&effort(170, 32.0, 3.3), Some(190.0)), None);
        assert_eq!(fall(&steady(720, 3.5, None), Some(190.0)), None);
        assert_eq!(fall(&[], None), None);
    }

    #[test]
    fn a_single_wrong_value_is_no_effort() {
        let mut points = steady(720, 3.5, Some(100));
        points[300].heart = Some(190);
        assert_eq!(fall(&points, Some(190.0)), None);
    }

    #[test]
    fn compares_with_what_is_usual() {
        let of = |beats: u8| Fall { from: 170, to: 170 - beats };
        assert_eq!(words(of(30), &[of(30), of(28)]), None);
        assert!(words(of(30), &[of(30), of(28), of(33)]).unwrap().contains(" as quickly"));
        assert!(words(of(40), &[of(30), of(28), of(33)]).unwrap().contains("more quickly"));
        assert!(words(of(20), &[of(30), of(28), of(33)]).unwrap().contains("more slowly"));
    }
}
