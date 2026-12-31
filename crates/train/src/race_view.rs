// SPDX-License-Identifier: Apache-2.0
//! A race after the race: the clock at every split, pauses included, and what each promised.

use crate::best;
use paceborne_core::{Point, Sport};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Split {
    /// Metres of the course at the end of this split.
    pub at: f64,
    pub meters: f64,
    pub seconds: f64,
    /// The race clock at the end of this split.
    pub clock: f64,
    /// The time over the whole course at the mean pace up to here.
    pub promised: f64,
}

impl Split {
    pub fn speed(&self) -> f64 {
        self.meters / self.seconds.max(0.1)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RaceView {
    /// The course: as entered, or the usual distance that the recording is close to, or as measured.
    pub meters: f64,
    pub measured: f64,
    pub seconds: f64,
    pub splits: Vec<Split>,
    pub first_half: f64,
    pub second_half: f64,
}

/// Recordings of a measured course are nearly always a little long, as nobody runs the ideal line
/// and positions scatter.
fn course(sport: Sport, measured: f64) -> f64 {
    let list = if sport.is_ride() { best::RIDES } else { best::RUNS };
    let near = |m: &f64| (0.99..=1.025).contains(&(measured / m));
    let gap = |m: &f64| (measured / m - 1.0).abs();
    list.iter().map(|r| r.0).filter(near).min_by(|a, b| gap(a).total_cmp(&gap(b))).unwrap_or(measured)
}

/// The clock when `meters` of the recording were done.
fn clock_at(points: &[Point], meters: f64) -> f64 {
    let i = points.partition_point(|p| p.dist < meters);
    let time = |p: &Point| f64::from(p.t) / 1000.0;
    match (i.checked_sub(1).map(|i| &points[i]), points.get(i)) {
        (Some(a), Some(b)) => {
            time(a) + (time(b) - time(a)) * ((meters - a.dist) / (b.dist - a.dist).max(1e-9)).clamp(0.0, 1.0)
        }
        (None, Some(p)) | (Some(p), None) => time(p),
        (None, None) => 0.0,
    }
}

/// `length` is a kilometre or a mile, `entered` the official distance.
pub fn view(sport: Sport, points: &[Point], length: f64, entered: Option<f64>) -> Option<RaceView> {
    let measured = points.last()?.dist;
    let meters = entered.filter(|m| (0.9..1.1).contains(&(measured / m))).unwrap_or_else(|| course(sport, measured));
    if meters < length * 1.5 {
        return None;
    }
    let start = clock_at(points, 0.0);
    let at = |course: f64| clock_at(points, course / meters * measured) - start;
    let seconds = at(meters);
    let mut splits = Vec::new();
    let (mut from, mut before) = (0.0, 0.0);
    while meters - from > length * 0.02 {
        let to = (from + length).min(meters);
        let clock = at(to);
        splits.push(Split { at: to, meters: to - from, seconds: clock - before, clock, promised: clock / to * meters });
        (from, before) = (to, clock);
    }
    let first_half = at(meters / 2.0);
    (seconds > 0.0).then_some(RaceView {
        meters,
        measured,
        seconds,
        splits,
        first_half,
        second_half: seconds - first_half,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `meters` at one speed after the other, each for a half, a point every second.
    fn run(meters: f64, speeds: [f64; 2]) -> Vec<Point> {
        let mut points = vec![Point { moving: true, ..Point::default() }];
        while points.last().unwrap().dist < meters - 0.01 {
            let last = *points.last().unwrap();
            let v = speeds[usize::from(last.dist >= meters / 2.0)];
            points.push(Point { t: last.t + 1000, dist: (last.dist + v).min(meters), ..last });
        }
        points
    }

    #[test]
    fn splits_of_a_long_recording_fit_the_course() {
        let v = view(Sport::Run, &run(5075.0, [4.0, 3.0]), 1000.0, None).unwrap();
        assert_eq!((v.meters, v.splits.len()), (5000.0, 5));
        assert!((v.first_half - 634.4).abs() < 1.5 && (v.second_half - 845.8).abs() < 1.5, "{v:?}");
        assert!((v.splits[0].promised - 1268.8).abs() < 1.5, "a fast start promised too much");
        assert!((v.splits[4].promised - v.seconds).abs() < 0.01 && v.splits[4].clock == v.seconds);
        assert!((v.splits.iter().map(|s| s.seconds).sum::<f64>() - v.seconds).abs() < 0.01);
    }

    #[test]
    fn standing_still_counts_and_the_rest_is_a_split() {
        let mut points = run(7400.0, [4.0, 4.0]);
        for p in points.iter_mut().filter(|p| p.dist > 3500.0) {
            p.t += 60_000;
        }
        let v = view(Sport::Run, &points, 1000.0, None).unwrap();
        assert_eq!((v.meters, v.splits.len()), (7400.0, 8));
        assert!((v.splits[3].seconds - 310.0).abs() < 1.5 && (v.splits[7].meters - 400.0).abs() < 1e-6);
        assert_eq!(view(Sport::Run, &points, 1000.0, Some(7500.0)).unwrap().meters, 7500.0);
        assert_eq!(view(Sport::Run, &points, 1000.0, Some(42_195.0)).unwrap().meters, 7400.0, "another race");
        assert_eq!(view(Sport::Run, &run(1200.0, [4.0, 4.0]), 1000.0, None), None);
        assert_eq!(view(Sport::Run, &[], 1000.0, None), None);
    }
}
