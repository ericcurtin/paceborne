// SPDX-License-Identifier: Apache-2.0
//! An alarm that rings when somebody sleeps lightly in the last minutes before the wanted time. It
//! always rings at the wanted time, whatever the sensors say or do not say.

use crate::StageKind;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    /// The latest time to wake up.
    pub at_ms: i64,
    /// It may ring this many minutes earlier. 0 is a plain alarm.
    pub window_min: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// The wanted time has come.
    Time,
    /// Movement or a light stage in the window.
    Light,
    /// The person is up already.
    Awake,
}

/// What is known about the last minute. All of it may be missing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Minute {
    /// Clear movement, from `phone::score` or a tracker.
    pub moved: Option<bool>,
    /// The present stage, when a live source tells it.
    pub stage: Option<StageKind>,
    pub screen: bool,
}

/// Longer windows cost more sleep than they are worth.
pub const LONGEST: u32 = 45;

#[derive(Clone, Debug)]
pub struct Watch {
    alarm: Alarm,
    moves: VecDeque<(i64, bool)>,
    rang: bool,
}

impl Watch {
    pub fn new(alarm: Alarm) -> Watch {
        let alarm = Alarm { window_min: alarm.window_min.min(LONGEST), ..alarm };
        Watch { alarm, moves: VecDeque::new(), rang: false }
    }

    pub fn at_ms(&self) -> i64 {
        self.alarm.at_ms
    }

    /// The first time at which somebody has to look. The system alarm belongs on `alarm.at_ms`, set
    /// beforehand, so that it also rings when this program was stopped.
    pub fn opens_ms(&self) -> i64 {
        self.alarm.at_ms - i64::from(self.alarm.window_min) * 60_000
    }

    /// Ask about once a minute. Answers once.
    pub fn check(&mut self, now_ms: i64, minute: Minute) -> Option<Why> {
        if self.rang {
            return None;
        }
        if let Some(moved) = minute.moved {
            self.moves.push_back((now_ms, moved));
        }
        while self.moves.front().is_some_and(|m| m.0 < now_ms - 6 * 60_000 || m.0 > now_ms) {
            self.moves.pop_front();
        }
        let why = if now_ms >= self.alarm.at_ms {
            Some(Why::Time)
        } else if now_ms < self.opens_ms() {
            None
        } else if minute.screen || minute.stage == Some(StageKind::Awake) {
            Some(Why::Awake)
        } else if minute.stage == Some(StageKind::Light) || self.is_restless() {
            // REM and deep sleep are left alone.
            (minute.stage.is_none() || minute.stage == Some(StageKind::Light)).then_some(Why::Light)
        } else {
            None
        };
        self.rang = why.is_some();
        why
    }

    /// Two minutes with movement within six. One turn in bed can also be a change to deep sleep.
    fn is_restless(&self) -> bool {
        self.moves.iter().filter(|m| m.1).count() >= 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;
    const SEVEN: i64 = 420 * MIN;

    fn wakes(window_min: u32, minute: impl Fn(i64) -> Minute) -> (i64, Why) {
        let mut w = Watch::new(Alarm { at_ms: SEVEN, window_min });
        let mut out = Vec::new();
        for m in 300..460 {
            out.extend(w.check(m * MIN, minute(m)).map(|why| (m, why)));
        }
        assert_eq!(out.len(), 1, "it rings once");
        out[0]
    }

    #[test]
    fn rings_at_the_latest_time_without_any_data() {
        assert_eq!(wakes(30, |_| Minute::default()), (420, Why::Time));
        assert_eq!(wakes(30, |_| Minute { moved: Some(false), ..Minute::default() }), (420, Why::Time));
        let deep = Minute { stage: Some(StageKind::Deep), moved: Some(true), ..Minute::default() };
        assert_eq!(wakes(30, |_| deep), (420, Why::Time));
        // Asked for the first time when it is too late already.
        let mut w = Watch::new(Alarm { at_ms: SEVEN, window_min: 30 });
        assert_eq!(w.check(SEVEN + 90 * MIN, Minute::default()), Some(Why::Time));
    }

    #[test]
    fn rings_in_light_sleep_inside_of_the_window_only() {
        let light =
            |m| Minute { stage: Some(if m > 400 { StageKind::Light } else { StageKind::Rem }), ..Minute::default() };
        assert_eq!(wakes(30, light), (401, Why::Light));
        let turns = |m: i64| Minute { moved: Some(m < 380 || m == 397 || m == 400), ..Minute::default() };
        assert_eq!(wakes(30, turns), (400, Why::Light));
        assert_eq!(wakes(0, turns), (420, Why::Time));
        assert_eq!(wakes(30, |m| Minute { screen: m == 395, ..Minute::default() }), (395, Why::Awake));
        // A window of hours is cut.
        let all = |_| Minute { stage: Some(StageKind::Light), ..Minute::default() };
        assert_eq!(wakes(500, all), (375, Why::Light));
    }
}
