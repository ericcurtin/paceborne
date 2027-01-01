// SPDX-License-Identifier: Apache-2.0
//! Goals for a day, week, month or year, and targets with a date.

use crate::{Facts, What};
use chrono::{Days, NaiveDate, Weekday};
use paceborne_core::Units;
use paceborne_health::stats::quantile;
use paceborne_train::totals::{day_streak, Period, Streak};
use paceborne_words::say;
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Every {
    Day,
    Week,
    Month,
    Year,
}

impl Every {
    fn period(self) -> Option<Period> {
        match self {
            Every::Day => None,
            Every::Week => Some(Period::Week),
            Every::Month => Some(Period::Month),
            Every::Year => Some(Period::Year),
        }
    }

    pub fn start(self, day: NaiveDate, week: Weekday) -> NaiveDate {
        self.period().map_or(day, |p| p.start(day, week))
    }

    /// The first day after the one that begins with `start`.
    pub fn next(self, start: NaiveDate) -> NaiveDate {
        self.period().map_or(start + Days::new(1), |p| p.next(start))
    }

    pub fn name(self) -> &'static str {
        match self {
            Every::Day => "a day",
            Every::Week => "a week",
            Every::Month => "a month",
            Every::Year => "a year",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub what: What,
    pub every: Every,
    pub target: f64,
}

/// Reads a saved list and leaves out what this version does not know, so that one such entry does not cost
/// all the others.
pub fn known<'de, T: DeserializeOwned, D: Deserializer<'de>>(from: D) -> Result<Vec<T>, D::Error> {
    let all = Vec::<serde_json::Value>::deserialize(from)?;
    Ok(all.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Progress {
    pub done: f64,
    pub target: f64,
    /// 0 to 1.
    pub share: f64,
    /// What an even pace brings by the end of today.
    pub even: f64,
    /// Today counts.
    pub days_left: u32,
    /// What each of these days needs.
    pub per_day: f64,
}

impl Progress {
    pub fn is_reached(&self) -> bool {
        self.done >= self.target
    }
}

impl Goal {
    pub fn progress(&self, facts: &Facts, week: Weekday, today: NaiveDate) -> Progress {
        let start = self.every.start(today, week);
        let end = self.every.next(start);
        let done = facts.sum(self.what, start, today);
        let target = self.target.max(f64::MIN_POSITIVE);
        let days_left = (end - today).num_days().max(1) as u32;
        let gone = (today - start).num_days() as f64 + 1.0;
        Progress {
            done,
            target: self.target,
            share: (done / target).clamp(0.0, 1.0),
            even: self.target * gone / (end - start).num_days().max(1) as f64,
            days_left,
            per_day: (self.target - done).max(0.0) / f64::from(days_left),
        }
    }

    /// How often in a row it was reached. Two of twelve periods may be free, for illness and holidays.
    pub fn streak(&self, facts: &Facts, week: Weekday, today: NaiveDate) -> Streak {
        let Some(first) = facts.numbers(self.what).keys().next() else { return Streak::default() };
        // Each period stands for one day in a calendar of its own.
        let (mut at, mut reached) = (self.every.start(*first, week), Vec::new());
        let zero = NaiveDate::default();
        while at <= today {
            let next = self.every.next(at);
            let done = facts.sum(self.what, at, next - Days::new(1));
            reached.push((zero + Days::new(reached.len() as u64), done >= self.target));
            at = next;
        }
        let last = reached.last().map_or(zero, |r| r.0);
        day_streak(&reached, last, true)
    }

    /// A short line for the moment when it is reached. Nothing before and nothing twice.
    pub fn celebrate(&self, before: f64, after: f64, units: Units) -> Option<String> {
        let now = before < self.target && after >= self.target;
        now.then(|| say!("Goal reached: {} {}.", self.what.text(self.target, units), self.every.name()))
    }

    /// Nothing has ever arrived that could count for it.
    pub fn is_blind(&self, facts: &Facts) -> bool {
        self.what.is_measured() && facts.numbers(self.what).is_empty()
    }

    /// What is left, in words.
    pub fn text(&self, p: &Progress, units: Units) -> String {
        if p.is_reached() {
            return say!("Reached with {}.", self.what.text(p.done, units));
        }
        let left = self.what.text(p.target - p.done, units);
        match (self.every, p.days_left) {
            (Every::Day, _) => say!("{left} to go today."),
            (_, 1) => say!("{left} to go, and today is the last day."),
            // Half an activity a day says nothing.
            (_, n) if self.what.is_counted() && p.per_day < 1.0 => say!("{left} to go in {n} days."),
            (_, n) => say!("{left} to go in {n} days, {} each day.", self.what.text(p.per_day, units)),
        }
    }
}

/// The step in which a goal is given.
fn step(what: What) -> f64 {
    match what {
        What::Steps => 250.0,
        What::Distance | What::Meters => 500.0,
        What::Water => 100.0,
        What::Sleep | What::Minutes => 15.0,
        What::Energy => 25.0,
        What::Active | What::Calm | What::Ascent => 5.0,
        What::Floors | What::Hours | What::Sets | What::Activities => 1.0,
    }
}

/// A goal that somebody reached in four of ten of the last periods: nine days, or eight weeks or
/// months. Of years the last two, and one of them is enough. Nothing when less than half have a value.
pub fn suggest(facts: &Facts, what: What, every: Every, week: Weekday, today: NaiveDate) -> Option<f64> {
    let count = match every {
        Every::Day => 9,
        Every::Week | Every::Month => 8,
        Every::Year => 2,
    };
    let mut start = every.start(today, week);
    let mut values = Vec::new();
    for _ in 0..count {
        let end = start - Days::new(1);
        start = every.start(end, week);
        if facts.first().is_none_or(|f| f > start) {
            break;
        }
        values.push(facts.sum(what, start, end));
    }
    let there = values.iter().filter(|v| **v > 0.0).count();
    if there * 2 < count {
        return None;
    }
    let step = step(what);
    let goal = (quantile(&values, 0.6)? / step).ceil() * step;
    // More sleep and more water are not better without end.
    Some(match what {
        What::Steps if every == Every::Day => goal.clamp(2000.0, 12_000.0),
        What::Sleep if every == Every::Day => goal.clamp(420.0, 540.0),
        What::Water if every == Every::Day => goal.clamp(1200.0, 2500.0),
        _ => goal.max(step),
    })
}

/// Something to reach once, such as a power over an hour or a time on a route.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub value: f64,
    /// A time gets better when it gets smaller.
    pub smaller: bool,
    pub from: f64,
    pub since: NaiveDate,
    pub by: NaiveDate,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Way {
    /// 0 to 1 of the way from the first value to the target.
    pub share: f64,
    pub reached: Option<NaiveDate>,
    /// The share of the time that is gone.
    pub time: f64,
    pub days_left: i64,
}

impl Target {
    /// `values` are the results by day; the best one counts.
    pub fn way(&self, values: &paceborne_health::Numbers, today: NaiveDate) -> Way {
        let good = |v: f64| if self.smaller { v <= self.value } else { v >= self.value };
        let mine = || values.range(self.since..=today.max(self.since));
        let best = mine().map(|(_, v)| *v).fold(self.from, if self.smaller { f64::min } else { f64::max });
        let whole = self.value - self.from;
        let share = if whole == 0.0 { 1.0 } else { ((best - self.from) / whole).clamp(0.0, 1.0) };
        let days = (self.by - self.since).num_days().max(1) as f64;
        Way {
            share: if good(best) { 1.0 } else { share },
            reached: mine().find(|(d, v)| **d <= self.by && good(**v)).map(|(d, _)| *d),
            time: ((today - self.since).num_days() as f64 / days).clamp(0.0, 1.0),
            days_left: (self.by - today).num_days().max(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::tests::{date, entry, even};

    #[test]
    fn a_goal_this_version_does_not_know_costs_no_other() {
        let saved = r#"[{"what":"missions","every":"week","target":2},{"what":"steps","every":"day","target":8000}]"#;
        let goals: Vec<Goal> = known(&mut serde_json::Deserializer::from_str(saved)).unwrap();
        assert_eq!(goals, [Goal { what: What::Steps, every: Every::Day, target: 8000.0 }]);
    }

    #[test]
    fn a_week_goal_says_what_is_left() {
        let f = Facts::new(vec![entry("2026-03-02", 5.0), entry("2026-03-04", 7.0)]);
        let goal = Goal { what: What::Meters, every: Every::Week, target: 20_000.0 };
        let p = goal.progress(&f, Weekday::Mon, date("2026-03-04"));
        assert_eq!((p.done, p.share, p.days_left, p.per_day), (12_000.0, 0.6, 5, 1600.0));
        assert!((p.even - 60_000.0 / 7.0).abs() < 1e-6);
        assert_eq!(goal.text(&p, Units::default()), "8.00 km to go in 5 days, 1.60 km each day.");
        assert_eq!(goal.celebrate(19_000.0, 20_500.0, Units::default()).unwrap(), "Goal reached: 20.00 km a week.");
        assert_eq!(goal.celebrate(20_500.0, 21_000.0, Units::default()), None);
        // Nothing sent is not the same as nothing done.
        let energy = Goal { what: What::Energy, ..goal.clone() };
        assert!(energy.is_blind(&f) && !goal.is_blind(&f));
        assert!(!Goal { what: What::Water, ..goal }.is_blind(&f));
    }

    #[test]
    fn streaks_of_days_and_weeks_forgive_a_little() {
        let mut steps = even("2026-02-01", 20, 9000.0);
        steps.insert(date("2026-02-10"), 100.0);
        let f = Facts::new(vec![]).with(What::Steps, steps);
        let day = Goal { what: What::Steps, every: Every::Day, target: 8000.0 };
        let s = day.streak(&f, Weekday::Mon, date("2026-02-21"));
        assert_eq!((s.now, s.open), (19, true));
        let week = Goal { what: What::Steps, every: Every::Week, target: 50_000.0 };
        // The first week has one day only.
        assert_eq!(week.streak(&f, Weekday::Mon, date("2026-02-20")).now, 2);
        assert_eq!(week.streak(&Facts::default(), Weekday::Mon, date("2026-02-20")), Streak::default());
    }

    #[test]
    fn suggests_from_what_was_done() {
        let today = date("2026-02-20");
        let steps = (0..20).map(|i| (date("2026-01-31") + Days::new(i), 5000.0 + 100.0 * i as f64)).collect();
        let f = Facts::new(vec![]).with(What::Steps, steps);
        let goal = suggest(&f, What::Steps, Every::Day, Weekday::Mon, today).unwrap();
        assert!((6500.0..=6750.0).contains(&goal), "{goal}");
        assert_eq!(suggest(&f, What::Water, Every::Day, Weekday::Mon, today), None);
        assert_eq!(suggest(&f, What::Steps, Every::Week, Weekday::Mon, today), None);
        // One whole year is enough, a part of one is not.
        let f = Facts::new(vec![]).with(What::Steps, even("2025-01-01", 400, 8000.0));
        let year = |day| suggest(&f, What::Steps, Every::Year, Weekday::Mon, date(day));
        assert_eq!((year("2026-02-04"), year("2025-12-31")), (Some(2_920_000.0), None));
    }

    #[test]
    fn a_target_for_a_time() {
        let t = Target {
            id: "t".into(),
            name: "5 km".into(),
            value: 1500.0,
            smaller: true,
            from: 1700.0,
            since: date("2026-01-01"),
            by: date("2026-04-11"),
        };
        let runs = [(date("2026-01-20"), 1650.0), (date("2026-02-10"), 1600.0)].into();
        let w = t.way(&runs, date("2026-02-20"));
        assert_eq!((w.share, w.reached, w.time, w.days_left), (0.5, None, 0.5, 50));
        let runs = [(date("2026-02-10"), 1490.0)].into();
        assert_eq!(t.way(&runs, date("2026-02-20")).reached, Some(date("2026-02-10")));
    }
}
