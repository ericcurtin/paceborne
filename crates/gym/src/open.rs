// SPDX-License-Identifier: Apache-2.0
//! A workout that runs, written down at every step. A phone that stops the app takes nothing away.

use crate::{
    log::{Log, Pulse, Set},
    Workout,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// After this long nobody goes on with it. It is kept as it was.
const LONGEST_MS: i64 = 3 * 3_600_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Open {
    pub workout: Workout,
    pub begun_ms: i64,
    /// When it was written down.
    pub at_ms: i64,
    /// The stage that ran.
    pub place: usize,
    /// The sets with the place of their stage.
    pub sets: Vec<(usize, Set)>,
    /// The heart rate of every second that had one.
    #[serde(default)]
    pub beats: Vec<u8>,
}

impl Open {
    pub fn can_go_on(&self, now_ms: i64) -> bool {
        (0..LONGEST_MS).contains(&(now_ms - self.at_ms))
    }

    /// As if it had ended at `end_ms`.
    pub fn log(&self, id: String, day: NaiveDate, end_ms: i64) -> Log {
        Log {
            id,
            workout: self.workout.id.clone(),
            name: self.workout.name.clone(),
            day,
            start_ms: self.begun_ms,
            end_ms,
            sets: self.sets.iter().map(|s| s.1.clone()).collect(),
            note: String::new(),
            rehab: self.workout.rehab,
            pain: None,
            heart: Pulse::of(&self.beats),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ready, timer::Timer};
    use paceborne_core::units::Units;

    #[test]
    fn goes_on_where_it_was() {
        let workout = ready::find("before-run").unwrap();
        let mut t = Timer::new(&workout, 0.0, Units::Metric);
        t.next(10.0);
        let set = Set::of(t.stage().unwrap()).unwrap();
        let open = Open { workout, begun_ms: 0, at_ms: 60_000, place: 2, sets: vec![(1, set)], beats: vec![] };
        let open: Open = serde_json::from_str(&serde_json::to_string(&open).unwrap()).unwrap();
        assert!(open.can_go_on(120_000) && !open.can_go_on(4 * 3_600_000) && !open.can_go_on(0));
        let day = NaiveDate::from_ymd_opt(2026, 5, 4).unwrap();
        let log = open.log("a".into(), day, open.at_ms);
        assert_eq!((log.sets.len(), log.end_ms, log.workout.as_str()), (1, 60_000, "before-run"));
        let again = Timer::at(&open.workout, open.place, 500.0, Units::Metric);
        assert_eq!(again.place(), 2);
        // A clock waits until the person is ready, repetitions need no clock.
        assert_eq!(again.is_paused(), again.stage().unwrap().seconds.is_some());
        assert!(Timer::at(&open.workout, 10_000, 500.0, Units::Metric).finished());
    }
}
