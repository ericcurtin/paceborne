// SPDX-License-Identifier: Apache-2.0
//! The own best of a distance, a power or a segment, as something to beat by a date.

use crate::goals::{Target, Way};
use chrono::{Days, NaiveDate};
use paceborne_core::{units::clock, Units};
use paceborne_health::Numbers;
use paceborne_train::best::{Kind, Mark};
use paceborne_words::say;
use std::collections::BTreeMap;

/// How long a best counts as what somebody can do now.
const LATELY: u64 = 90;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// Seconds. Less is better.
    Time,
    Meters,
    Height,
    Watts,
}

/// Something with a best that can be beaten.
#[derive(Clone, Debug, PartialEq)]
pub struct Subject {
    pub key: String,
    pub name: String,
    pub measure: Measure,
    /// The best of each day.
    pub values: Numbers,
}

fn key(kind: &Kind) -> (String, Measure) {
    match kind {
        Kind::RunTime(m) => (format!("run:{m}"), Measure::Time),
        Kind::RideTime(m) => (format!("ride:{m}"), Measure::Time),
        Kind::LongestRun => ("longest-run".into(), Measure::Meters),
        Kind::LongestRide => ("longest-ride".into(), Measure::Meters),
        Kind::LongestWalk => ("longest-walk".into(), Measure::Meters),
        Kind::BiggestClimb => ("climb".into(), Measure::Height),
        Kind::MostClimbing => ("climbing".into(), Measure::Height),
        Kind::Power(s) => (format!("power:{s}"), Measure::Watts),
        Kind::SportTime(s, m) => (format!("{}:{m}", s.key()), Measure::Time),
        Kind::Longest(s) => (format!("longest-{}", s.key()), Measure::Meters),
    }
}

/// Everything that has a best, in the order of the records.
pub fn subjects<'a>(marks: impl IntoIterator<Item = &'a Mark>) -> Vec<Subject> {
    let mut all: BTreeMap<&Kind, Subject> = BTreeMap::new();
    for m in marks {
        let one = all.entry(&m.kind).or_insert_with(|| {
            let (key, measure) = key(&m.kind);
            Subject { key, name: m.kind.name(), measure, values: Numbers::new() }
        });
        one.add(m.day, m.value);
    }
    all.into_values().collect()
}

impl Subject {
    pub fn segment(id: &str, name: &str, times: impl IntoIterator<Item = (NaiveDate, f64)>) -> Subject {
        let mut out =
            Subject { key: format!("segment:{id}"), name: name.into(), measure: Measure::Time, values: Numbers::new() };
        for (day, seconds) in times {
            out.add(day, seconds);
        }
        out
    }

    pub fn smaller(&self) -> bool {
        self.measure == Measure::Time
    }

    fn better(&self, a: f64, b: f64) -> bool {
        if self.smaller() {
            a < b
        } else {
            a > b
        }
    }

    fn add(&mut self, day: NaiveDate, value: f64) {
        match self.values.get(&day) {
            Some(old) if !self.better(value, *old) => {}
            _ => drop(self.values.insert(day, value)),
        }
    }

    fn best_since(&self, from: NaiveDate) -> Option<(NaiveDate, f64)> {
        let days = self.values.range(from..).map(|(d, v)| (*d, *v));
        days.reduce(|a, b| if self.better(b.1, a.1) { b } else { a })
    }

    /// The best ever, the older one of two that are the same.
    pub fn best(&self) -> Option<(NaiveDate, f64)> {
        self.best_since(*self.values.keys().next()?)
    }

    pub fn lately(&self, today: NaiveDate) -> Option<(NaiveDate, f64)> {
        self.best_since(today - Days::new(LATELY))
    }

    /// A round value a little beyond the best one.
    pub fn idea(&self) -> Option<f64> {
        let best = self.best()?.1;
        Some(match self.measure {
            Measure::Time => {
                let step = if best < 300.0 { 1.0 } else { 5.0 };
                ((best * 0.985 / step).floor() * step).max(1.0)
            }
            Measure::Meters => ((best * 1.05 / 500.0).ceil() * 500.0).max(500.0),
            Measure::Height => ((best * 1.05 / 10.0).ceil() * 10.0).max(10.0),
            Measure::Watts => ((best * 1.03 / 5.0).ceil() * 5.0).max(5.0),
        })
    }

    pub fn text(&self, value: f64, units: Units) -> String {
        match self.measure {
            Measure::Time => clock(value),
            Measure::Meters => units.distance_named(value),
            Measure::Height => units.height(value),
            Measure::Watts => say!("{value:.0} W"),
        }
    }

    /// Whether a value is no more than what was done already.
    pub fn is_old(&self, value: f64) -> bool {
        self.best().is_some_and(|(_, b)| !self.better(value, b))
    }

    /// The way begins with what somebody can do now, or with the best ever when there is nothing newer.
    pub fn target(&self, value: f64, today: NaiveDate, by: NaiveDate) -> Option<Target> {
        let from = self.lately(today).or_else(|| self.best())?.1;
        Some(Target {
            id: self.key.clone(),
            name: self.name.clone(),
            value,
            smaller: self.smaller(),
            from,
            since: today,
            by,
        })
    }

    pub fn way_text(&self, t: &Target, way: &Way, today: NaiveDate, units: Units) -> String {
        if let Some(day) = way.reached {
            let done = self.values.get(&day).copied().unwrap_or(t.value);
            return say!("Beaten with {}.", self.text(done, units));
        }
        let since =
            self.values.range(t.since..=t.by).map(|(_, v)| *v).reduce(|a, b| if self.better(b, a) { b } else { a });
        let now = match since {
            Some(v) => say!("{} so far", self.text(v, units)),
            None => say!("It began at {}", self.text(t.from, units)),
        };
        match (today > t.by, way.days_left) {
            (true, _) => say!("{now}. The time is over."),
            (_, 0) => say!("{now}. Today is the last day."),
            (_, 1) => say!("{now}. One day left."),
            (_, n) => say!("{now}. {n} days left."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::tests::date;

    fn mark(kind: Kind, value: f64, day: &str) -> Mark {
        Mark { kind, value, activity: day.into(), day: date(day) }
    }

    #[test]
    fn a_best_to_beat() {
        let marks = [
            mark(Kind::RunTime(5000), 1530.0, "2025-05-01"),
            mark(Kind::RunTime(5000), 1610.0, "2026-02-01"),
            mark(Kind::RunTime(5000), 1590.0, "2026-02-01"),
            mark(Kind::Power(1200), 211.0, "2026-02-03"),
        ];
        let all = subjects(&marks);
        assert_eq!(all.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(), ["run:5000", "power:1200"]);
        let five = &all[0];
        let today = date("2026-02-20");
        assert_eq!(five.best(), Some((date("2025-05-01"), 1530.0)));
        assert_eq!(five.lately(today), Some((date("2026-02-01"), 1590.0)));
        assert_eq!((five.idea(), all[1].idea()), (Some(1505.0), Some(220.0)));
        assert!(five.is_old(1530.0) && !five.is_old(1529.0));
        assert!(all[1].is_old(200.0) && !all[1].is_old(212.0));

        let t = five.target(1500.0, today, date("2026-04-01")).unwrap();
        let mut later = five.clone();
        let text = |s: &Subject, day| s.way_text(&t, &t.way(&s.values, date(day)), date(day), Units::default());
        assert_eq!(text(five, "2026-02-21"), "It began at 26:30. 39 days left.");
        assert_eq!(text(five, "2026-04-02"), "It began at 26:30. The time is over.");
        later.add(date("2026-03-01"), 1545.0);
        assert_eq!(t.way(&later.values, date("2026-03-02")).share, 0.5);
        assert_eq!(text(&later, "2026-03-31"), "25:45 so far. One day left.");
        later.add(date("2026-03-20"), 1499.0);
        assert_eq!(text(&later, "2026-04-20"), "Beaten with 24:59.");
    }

    #[test]
    fn segments_count_the_best_of_a_day() {
        let day = date("2026-02-01");
        let s = Subject::segment("a", "Mill hill", [(day, 95.0), (day, 91.0), (day, 99.0)]);
        assert_eq!((s.best(), s.idea()), (Some((day, 91.0)), Some(89.0)));
    }
}
