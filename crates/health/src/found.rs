// SPDX-License-Identifier: Apache-2.0
//! Walks and runs that nobody recorded, found in the steps of a day.
//!
//! A minute with 80 steps is steady walking; Tudor-Locke and others (2018) put moderate walking at
//! 100 and the change to running at about 140 steps a minute. Rides leave no steps, so they are
//! never found here.

use crate::{active::cadence, Kind, Reading};
use serde::{Deserialize, Serialize};

const MIN: i64 = 60_000;
const WALKS: f64 = 80.0;
const RUNS: f64 = 140.0;
/// A red light, a gate or a shoelace does not end a walk.
const PAUSE: usize = 3;

/// The fewest minutes that are worth a suggestion. Without a number the sport is not looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Least {
    pub walk: Option<u32>,
    pub run: Option<u32>,
}

impl Default for Least {
    fn default() -> Least {
        Least { walk: Some(20), run: Some(10) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    pub from_ms: i64,
    pub to_ms: i64,
    pub run: bool,
    pub steps: f64,
    /// The minutes with steady steps, without the short stops.
    pub moving_min: u32,
    pub heart: Option<f64>,
}

impl Found {
    pub fn per_minute(&self) -> f64 {
        self.steps / f64::from(self.moving_min.max(1))
    }

    pub fn meets(&self, from_ms: i64, to_ms: i64) -> bool {
        self.from_ms < to_ms && from_ms < self.to_ms
    }
}

/// The walks and runs of one day. `busy` are the times that are known already: recorded and
/// imported activities, and what somebody refused.
pub fn found(
    readings: &[Reading],
    busy: &[(i64, i64)],
    least: Least,
    from_ms: i64,
    to_ms: i64,
    order: &[String],
) -> Vec<Found> {
    let mut steps = cadence(readings, from_ms, to_ms, order);
    for (m, cell) in steps.iter_mut().enumerate() {
        let at = from_ms + m as i64 * MIN;
        if busy.iter().any(|(a, b)| *a < at + MIN && at < *b) {
            *cell = 0.0;
        }
    }
    let mut out = Vec::new();
    let mut at = 0;
    while at < steps.len() {
        if steps[at] < WALKS {
            at += 1;
            continue;
        }
        let (first, mut last) = (at, at);
        while let Some(next) = (last + 1..steps.len().min(last + 2 + PAUSE)).find(|m| steps[*m] >= WALKS) {
            last = next;
        }
        at = last + 1;
        let steady: Vec<f64> = steps[first..=last].iter().copied().filter(|s| *s >= WALKS).collect();
        let run = steady.iter().filter(|s| **s >= RUNS).count() * 2 > steady.len();
        let wanted = if run { least.run } else { least.walk };
        let (from_ms, to_ms) = (from_ms + first as i64 * MIN, from_ms + (last as i64 + 1) * MIN);
        let one = Found {
            from_ms,
            to_ms,
            run,
            steps: steady.iter().sum(),
            moving_min: steady.len() as u32,
            heart: heart(readings, from_ms, to_ms),
        };
        // Every minute between two known activities is looked at, so what is left can touch them.
        let known = busy.iter().any(|(a, b)| one.meets(a - MIN, b + MIN));
        if wanted.is_some_and(|w| one.moving_min >= w.max(5)) && !known {
            out.push(one);
        }
    }
    out
}

fn heart(readings: &[Reading], from_ms: i64, to_ms: i64) -> Option<f64> {
    let beats: Vec<f64> = readings
        .iter()
        .filter(|r| r.kind == Kind::Heart && r.start_ms >= from_ms && r.start_ms < to_ms && r.kind.is_possible(r.value))
        .map(|r| r.value)
        .collect();
    (beats.len() as i64 * MIN * 2 >= to_ms - from_ms).then(|| beats.iter().sum::<f64>() / beats.len() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minute(kind: Kind, m: i64, value: f64) -> Reading {
        Reading {
            kind,
            start_ms: m * MIN,
            end_ms: (m + 1) * MIN,
            value,
            value2: None,
            source: "health-connect".into(),
            origin: "org.example.steps".into(),
            device: String::new(),
            record: format!("{}-{m}", kind.key()),
        }
    }

    fn walk(from: i64, to: i64, steps: f64) -> Vec<Reading> {
        (from..to).map(|m| minute(Kind::Steps, m, steps)).collect()
    }

    fn look(readings: &[Reading], busy: &[(i64, i64)], least: Least) -> Vec<Found> {
        found(readings, busy, least, 0, 1440 * MIN, &[])
    }

    #[test]
    fn a_long_walk_is_found_with_its_short_stops() {
        let mut all = walk(600, 615, 105.0);
        all.extend(walk(617, 635, 110.0));
        let found = look(&all, &[], Least::default());
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].from_ms / MIN, found[0].to_ms / MIN), (600, 635));
        assert_eq!((found[0].run, found[0].moving_min), (false, 33));
        assert!((found[0].steps - (15.0 * 105.0 + 18.0 * 110.0)).abs() < 1e-6);
        assert_eq!(found[0].heart, None);
    }

    #[test]
    fn errands_are_no_walk() {
        assert!(look(&walk(600, 612, 100.0), &[], Least::default()).is_empty());
        assert!(look(&walk(600, 700, 40.0), &[], Least::default()).is_empty());
        let mut two = walk(600, 612, 100.0);
        two.extend(walk(625, 637, 100.0));
        assert!(look(&two, &[], Least::default()).is_empty());
    }

    #[test]
    fn a_run_needs_fewer_minutes_and_has_its_heart_rate() {
        let mut all = walk(420, 435, 164.0);
        all.extend((420..435).map(|m| minute(Kind::Heart, m, 150.0)));
        let found = look(&all, &[], Least::default());
        assert_eq!((found.len(), found[0].run, found[0].heart), (1, true, Some(150.0)));
        assert!((found[0].per_minute() - 164.0).abs() < 1e-6);
        assert!(look(&all, &[], Least { run: Some(30), ..Least::default() }).is_empty());
        assert!(look(&all, &[], Least { run: None, ..Least::default() }).is_empty());
    }

    #[test]
    fn what_is_known_is_not_found_again() {
        let all = walk(600, 640, 110.0);
        assert!(look(&all, &[(598 * MIN, 641 * MIN)], Least::default()).is_empty());
        // The way to and from a recorded run belongs to it.
        assert!(look(&all, &[(630 * MIN, 660 * MIN)], Least::default()).is_empty());
        assert_eq!(look(&all, &[(700 * MIN, 720 * MIN)], Least::default()).len(), 1);
    }
}
