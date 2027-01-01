// SPDX-License-Identifier: Apache-2.0
//! The values by day that goals, badges and look-backs are made from.

use chrono::NaiveDate;
use paceborne_core::{units, Units};
use paceborne_health::Numbers;
use paceborne_train::totals::Entry;
use paceborne_words::say;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Something that adds up over a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum What {
    Steps,
    /// Metres of the whole day, from steps or the tracker.
    Distance,
    Floors,
    /// Minutes that count for the weekly advice, vigorous ones twice.
    Active,
    /// Hours of the day with some steps.
    Hours,
    /// Kilocalories from movement, as a source counted them.
    Energy,
    /// Minutes asleep in the night that ended on this day.
    Sleep,
    /// Millilitres.
    Water,
    /// Minutes of breathing exercises and meditation.
    Calm,
    /// Sets of guided workouts.
    Sets,
    /// Missions of the story.
    Missions,
    /// The next ones come from the activities.
    Activities,
    Meters,
    Minutes,
    Ascent,
}

impl What {
    pub const ALL: [What; 15] = [
        What::Steps,
        What::Distance,
        What::Floors,
        What::Active,
        What::Hours,
        What::Energy,
        What::Sleep,
        What::Water,
        What::Calm,
        What::Sets,
        What::Missions,
        What::Activities,
        What::Meters,
        What::Minutes,
        What::Ascent,
    ];

    pub fn name(self) -> &'static str {
        match self {
            What::Steps => "Steps",
            What::Distance => "Distance of the day",
            What::Floors => "Floors",
            What::Active => "Active minutes",
            What::Hours => "Hours with movement",
            What::Energy => "Energy from movement",
            What::Sleep => "Sleep",
            What::Water => "Water",
            What::Calm => "Calm minutes",
            What::Sets => "Sets",
            What::Missions => "Missions",
            What::Activities => "Activities",
            What::Meters => "Distance of activities",
            What::Minutes => "Time of activities",
            What::Ascent => "Climbed in activities",
        }
    }

    /// Values that come from a phone, a tracker or another app. Without any of them, zero would be a guess.
    pub fn is_measured(self) -> bool {
        matches!(self, What::Steps | What::Distance | What::Floors | What::Energy | What::Active | What::Sleep)
    }

    /// Things that only come whole.
    pub fn is_counted(self) -> bool {
        matches!(self, What::Activities | What::Missions | What::Sets | What::Floors | What::Hours)
    }

    /// The amount with its unit.
    pub fn text(self, value: f64, units: Units) -> String {
        let many = |one: &str, more: &str| {
            let n = value.round() as i64;
            format!("{} {}", units::count(n), if n == 1 { one } else { more })
        };
        match self {
            What::Steps => many("step", "steps"),
            What::Distance | What::Meters => units.distance_named(value),
            What::Floors => many("floor", "floors"),
            What::Active => many("active minute", "active minutes"),
            What::Calm => many("calm minute", "calm minutes"),
            What::Hours => many("hour", "hours"),
            What::Energy => say!("{} kcal", units::count(value.round() as i64)),
            What::Sleep | What::Minutes => units::duration(value * 60.0),
            What::Water => say!("{:.1} l", value / 1000.0),
            What::Sets => many("set", "sets"),
            What::Missions => many("mission", "missions"),
            What::Activities => many("activity", "activities"),
            What::Ascent => units.height(value),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    days: BTreeMap<What, Numbers>,
    pub entries: Vec<Entry>,
}

impl Facts {
    /// Takes the activities and adds them up by day.
    pub fn new(mut entries: Vec<Entry>) -> Facts {
        entries.sort_by_key(|e| e.day);
        let mut days: BTreeMap<What, Numbers> = BTreeMap::new();
        for e in &entries {
            let values = [
                (What::Activities, 1.0),
                (What::Meters, e.meters),
                (What::Minutes, e.moving_s / 60.0),
                (What::Ascent, e.ascent),
            ];
            for (what, value) in values {
                *days.entry(what).or_default().entry(e.day).or_default() += value;
            }
        }
        Facts { days, entries }
    }

    /// The values of the days for one kind. Those of activities are there already.
    pub fn with(mut self, what: What, numbers: Numbers) -> Facts {
        self.days.insert(what, numbers);
        self
    }

    /// Sets the values of some days and leaves the others.
    pub fn put(&mut self, what: What, numbers: impl IntoIterator<Item = (NaiveDate, f64)>) {
        self.days.entry(what).or_default().extend(numbers);
    }

    pub fn numbers(&self, what: What) -> &Numbers {
        static NONE: Numbers = Numbers::new();
        self.days.get(&what).unwrap_or(&NONE)
    }

    pub fn on(&self, what: What, day: NaiveDate) -> f64 {
        self.numbers(what).get(&day).copied().unwrap_or(0.0)
    }

    /// The sum over days, both ends counted.
    pub fn sum(&self, what: What, from: NaiveDate, to: NaiveDate) -> f64 {
        if from > to {
            return 0.0;
        }
        // An empty sum is -0, and would be shown so.
        self.numbers(what).range(from..=to).map(|(_, v)| v).sum::<f64>() + 0.0
    }

    /// The first day that knows anything.
    pub fn first(&self) -> Option<NaiveDate> {
        self.days.values().filter_map(|n| n.keys().next()).min().copied()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use chrono::Days;
    use paceborne_core::Sport;

    pub fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    pub fn entry(on: &str, km: f64) -> Entry {
        Entry { id: on.into(), day: date(on), meters: km * 1000.0, moving_s: km * 360.0, ..Entry::default() }
    }

    /// The same value on `n` days in a row.
    pub fn even(first: &str, n: u64, value: f64) -> Numbers {
        (0..n).map(|i| (date(first) + Days::new(i), value)).collect()
    }

    #[test]
    fn adds_up_activities_by_day() {
        let f = Facts::new(vec![entry("2026-03-02", 5.0), entry("2026-03-01", 3.0), entry("2026-03-02", 2.0)])
            .with(What::Steps, even("2026-02-27", 3, 8000.0));
        assert_eq!((f.on(What::Meters, date("2026-03-02")), f.on(What::Activities, date("2026-03-02"))), (7000.0, 2.0));
        assert_eq!(f.sum(What::Steps, date("2026-02-28"), date("2026-03-09")), 16_000.0);
        assert_eq!(f.sum(What::Water, date("2026-02-28"), date("2026-02-01")), 0.0);
        assert_eq!((f.first(), f.entries[0].sport), (Some(date("2026-02-27")), Sport::Run));
        assert_eq!(What::Steps.text(1.0, Units::default()), "1 step");
        assert_eq!(What::Sleep.text(425.0, Units::default()), "7\u{a0}h 05\u{a0}min");
    }
}
