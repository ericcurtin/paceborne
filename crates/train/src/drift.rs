// SPDX-License-Identifier: Apache-2.0
//! Whether the heart kept in step with the pace or the power of a long even session.

use crate::{grade, insight::Insight, step_s};
use paceborne_core::{sport::Sport, track::Point};
use serde::{Deserialize, Serialize};

/// What each heartbeat brought, in the first and in the second half: metres on level ground, or
/// kilojoules on a ride with a power meter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Drift {
    pub first: f64,
    pub second: f64,
}

impl Drift {
    /// Percent that a heartbeat brought less in the second half.
    pub fn percent(&self) -> f64 {
        (1.0 - self.second / self.first) * 100.0
    }

    pub fn mean(&self) -> f64 {
        (self.first + self.second) / 2.0
    }

    pub fn words(&self) -> &'static str {
        match self.percent() {
            p if p < -2.0 => "You got more out of each heartbeat in the second half than in the first.",
            p if p < 5.0 => "Your heart kept in step to the end.",
            p if p < 10.0 => "Your heart had to work a little more for the same in the second half.",
            _ => "Your heart had to work clearly more for the same in the second half. Heat, thirst, tired legs or a quick start do that.",
        }
    }
}

/// The heart needs this long to settle.
const WARM_S: f64 = 600.0;
/// The least that is left after it.
const LEAST_S: f64 = 2100.0;
const PIECE_S: f64 = 120.0;

/// `None` for short or uneven sessions, without a heart rate, and for rides without power.
pub fn drift(sport: Sport, points: &[Point]) -> Option<Drift> {
    let ride = sport.is_ride();
    if !(ride || sport.is_run() || sport.is_walk()) {
        return None;
    }
    let flat = if ride { None } else { grade::adjust(sport, points) };
    let way = |i: usize| flat.as_ref().map_or(points[i].dist, |f| f.dist[i]);
    // For every piece: seconds, seconds with a heart rate, beats in those, and what they brought.
    let mut pieces: Vec<[f64; 4]> = Vec::new();
    let mut clock = 0.0;
    for i in 1..points.len() {
        let dt = step_s(&points[i - 1], &points[i]);
        clock += dt;
        if dt <= 0.0 || clock <= WARM_S {
            continue;
        }
        let at = ((clock - WARM_S) / PIECE_S) as usize;
        pieces.resize(pieces.len().max(at + 1), [0.0; 4]);
        let piece = &mut pieces[at];
        piece[0] += dt;
        let brought = if ride {
            points[i].power.map(|w| f64::from(w) * dt / 1000.0)
        } else {
            Some((way(i) - way(i - 1)).max(0.0))
        };
        if let (Some(heart), Some(brought)) = (points[i].heart.filter(|h| *h > 40), brought) {
            piece[1] += dt;
            piece[2] += f64::from(heart) / 60.0 * dt;
            piece[3] += brought;
        }
    }
    let sum = |from: &[[f64; 4]], n: usize| from.iter().map(|p| p[n]).sum::<f64>();
    let all = sum(&pieces, 0);
    if all < LEAST_S || sum(&pieces, 1) < all * 0.8 {
        return None;
    }
    let rates: Vec<f64> = pieces.iter().filter(|p| p[1] > PIECE_S / 2.0).map(|p| p[3] / p[1]).collect();
    let mean = rates.iter().sum::<f64>() / rates.len() as f64;
    let spread = (rates.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / rates.len() as f64).sqrt();
    if mean <= 0.0 || spread > mean * if ride { 0.2 } else { 0.1 } {
        return None;
    }
    let (a, b) = pieces.split_at(pieces.len() / 2);
    let each = |half| sum(half, 3) / sum(half, 2);
    let out = Drift { first: each(a), second: each(b) };
    (out.first > 0.0 && out.second > 0.0 && out.first.is_finite() && out.second.is_finite()).then_some(out)
}

/// The even long sessions of the same sort as `id` before it, the newest first.
pub fn before<'a>(all: &'a [Insight], id: &str) -> Vec<(&'a Insight, Drift)> {
    let Some(this) = all.iter().find(|i| i.id == id) else { return Vec::new() };
    let sort = |s: Sport| (s.is_ride(), s.is_run());
    let mut out: Vec<_> = all
        .iter()
        .filter(|i| i.id != id && i.entry.day <= this.entry.day && sort(i.entry.sport) == sort(this.entry.sport))
        .filter_map(|i| Some((i, i.drift?)))
        .collect();
    out.sort_by_key(|(i, _)| std::cmp::Reverse(i.entry.day));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::steady;

    fn rising(seconds: u32, by: f64) -> Vec<Point> {
        let mut points = steady(seconds, 3.0, Some(140));
        for p in &mut points {
            p.heart = Some((140.0 + by * f64::from(p.t) / 1000.0 / f64::from(seconds)).round() as u8);
        }
        points
    }

    #[test]
    fn an_even_heart_does_not_drift() {
        let d = drift(Sport::Run, &rising(3600, 0.0)).unwrap();
        assert!(d.percent().abs() < 0.5, "{d:?}");
        assert!((d.mean() - 3.0 / (140.0 / 60.0)).abs() < 0.01);
    }

    #[test]
    fn a_rising_heart_does() {
        let d = drift(Sport::Run, &rising(3600, 24.0)).unwrap();
        assert!((6.0..8.0).contains(&d.percent()), "{}", d.percent());
        assert!(d.words().contains("a little more"));
    }

    #[test]
    fn short_uneven_and_silent_sessions_say_nothing() {
        assert_eq!(drift(Sport::Run, &rising(2400, 10.0)), None);
        assert_eq!(drift(Sport::Run, &steady(3600, 3.0, None)), None);
        assert_eq!(drift(Sport::Ride, &rising(3600, 10.0)), None);
        assert_eq!(drift(Sport::PoolSwim, &rising(3600, 10.0)), None);
        let mut points = rising(3600, 10.0);
        let mut dist = 0.0;
        for p in &mut points {
            dist += if p.t / 1000 % 480 < 240 { 4.0 } else { 2.2 };
            p.dist = dist;
        }
        assert_eq!(drift(Sport::Run, &points), None);
    }

    #[test]
    fn rides_go_by_power() {
        let mut points = rising(4000, 20.0);
        points.iter_mut().for_each(|p| p.power = Some(180));
        let d = drift(Sport::Ride, &points).unwrap();
        assert!(d.percent() > 4.0 && (d.first - 0.18 / (145.0 / 60.0)).abs() < 0.003, "{d:?}");
    }
}
