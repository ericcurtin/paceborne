// SPDX-License-Identifier: Apache-2.0
//! Challenges for one person, for some days. Nobody is compared with anybody else.

use crate::{
    badges::{Badge, Scope},
    Facts, What,
};
use chrono::{Days, NaiveDate};
use paceborne_core::Units;
use paceborne_words::say;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// So much in all the days together.
    Sum(What, f64),
    /// So much on a number of the days.
    Days(What, f64, u32),
}

pub struct Challenge {
    pub key: &'static str,
    pub name: &'static str,
    pub text: &'static str,
    pub days: u32,
    pub rule: Rule,
}

pub const CHALLENGES: &[Challenge] = &[
    Challenge {
        key: "week-steps",
        name: "Seven days on foot",
        text: "50,000 steps in a week, in any mix.",
        days: 7,
        rule: Rule::Sum(What::Steps, 50_000.0),
    },
    Challenge {
        key: "weekend",
        name: "Long weekend",
        text: "30,000 steps in two days.",
        days: 2,
        rule: Rule::Sum(What::Steps, 30_000.0),
    },
    Challenge {
        key: "stairs",
        name: "Leave the lift",
        text: "10 floors on five days of a week.",
        days: 7,
        rule: Rule::Days(What::Floors, 10.0, 5),
    },
    Challenge {
        key: "every-hour",
        name: "Up and about",
        text: "A little movement in nine hours of the day, on five days of a week.",
        days: 7,
        rule: Rule::Days(What::Hours, 9.0, 5),
    },
    Challenge {
        key: "advice",
        name: "What the doctors say",
        text: "150 active minutes in each of four weeks make 600 in the month.",
        days: 28,
        rule: Rule::Sum(What::Active, 600.0),
    },
    Challenge {
        key: "early-nights",
        name: "Two weeks of sleep",
        text: "Seven hours of sleep in ten of fourteen nights.",
        days: 14,
        rule: Rule::Days(What::Sleep, 420.0, 10),
    },
    Challenge {
        key: "calm-week",
        name: "Five quiet minutes",
        text: "Five minutes of breathing or meditation on seven days in a row.",
        days: 7,
        rule: Rule::Days(What::Calm, 5.0, 7),
    },
    Challenge {
        key: "water",
        name: "Glass by glass",
        text: "1.5 litres to drink on ten of fourteen days.",
        days: 14,
        rule: Rule::Days(What::Water, 1500.0, 10),
    },
    Challenge {
        key: "month-distance",
        name: "Fifty in a month",
        text: "50 km of runs, walks or rides in 30 days.",
        days: 30,
        rule: Rule::Sum(What::Meters, 50_000.0),
    },
    Challenge {
        key: "month-ascent",
        name: "One mountain",
        text: "1,000 metres up in 30 days.",
        days: 30,
        rule: Rule::Sum(What::Ascent, 1000.0),
    },
    Challenge {
        key: "strong-month",
        name: "Strong month",
        text: "Eight days with ten sets or more in 28 days.",
        days: 28,
        rule: Rule::Days(What::Sets, 10.0, 8),
    },
    Challenge {
        key: "story-week",
        name: "Three missions",
        text: "Three missions of the story in a week.",
        days: 7,
        rule: Rule::Sum(What::Missions, 3.0),
    },
];

pub fn find(key: &str) -> Option<&'static Challenge> {
    CHALLENGES.iter().find(|c| c.key == key)
}

/// One that somebody took on. The key is that of a challenge, a journey or a thirty-day programme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Taken {
    pub key: String,
    pub from: NaiveDate,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Standing {
    pub done: f64,
    pub target: f64,
    pub last: NaiveDate,
    /// Today counts.
    pub days_left: u32,
    pub reached: Option<NaiveDate>,
    /// It is over, or can no longer be reached.
    pub lost: bool,
}

impl Challenge {
    /// What somebody gets for it.
    pub fn badge(&self, day: NaiveDate) -> Badge {
        let (what, needs) = match self.rule {
            Rule::Sum(what, needs) => (what, needs),
            Rule::Days(what, _, days) => (what, f64::from(days)),
        };
        // The golden rim.
        Badge {
            key: self.key,
            level: 3,
            name: self.name,
            what,
            scope: Scope::Ever,
            needs,
            has: needs,
            earned: Some(day),
        }
    }

    pub fn standing(&self, facts: &Facts, from: NaiveDate, today: NaiveDate) -> Standing {
        let last = from + Days::new(u64::from(self.days.max(1)) - 1);
        let days = from.iter_days().take_while(|d| *d <= today.min(last));
        let (mut done, mut reached) = (0.0, None);
        let (what, target) = match self.rule {
            Rule::Sum(what, target) => (what, target),
            Rule::Days(what, _, n) => (what, f64::from(n)),
        };
        for day in days {
            let value = facts.on(what, day);
            done += match self.rule {
                Rule::Sum(..) => value,
                Rule::Days(_, least, _) => f64::from(u8::from(value >= least)),
            };
            if done >= target {
                reached = reached.or(Some(day));
            }
        }
        let days_left = ((last - today).num_days() + 1).clamp(0, i64::from(self.days)) as u32;
        let too_late = match self.rule {
            Rule::Sum(..) => days_left == 0,
            // Today may be counted already.
            Rule::Days(..) => done + f64::from(days_left) < target,
        };
        Standing { done, target, last, days_left, reached, lost: reached.is_none() && too_late }
    }

    pub fn progress_text(&self, s: &Standing, units: Units) -> String {
        match self.rule {
            Rule::Sum(what, _) => {
                let (done, all) = (what.text(s.done, units), what.text(s.target, units));
                // The unit once: `3 of 50 km`.
                let unit = |t: &str| t.split_once(' ').map(|(_, unit)| unit.to_string());
                match done.split_once(' ') {
                    Some((n, u)) if unit(&all).as_deref() == Some(u) => say!("{n} of {all}"),
                    _ => say!("{done} of {all}"),
                }
            }
            Rule::Days(..) => say!("{} of {} days", s.done, s.target),
        }
    }
}

/// The finished challenges with the day of each, the newest first. `kept` holds the ones that were taken off the
/// list, with the day on which they were done.
pub fn won(kept: &[Taken], running: &[Taken], facts: &Facts, today: NaiveDate) -> Vec<(&'static Challenge, NaiveDate)> {
    let now = running.iter().filter_map(|t| {
        let c = find(&t.key)?;
        Some((c, c.standing(facts, t.from, today).reached?))
    });
    let mut out: Vec<_> = kept.iter().filter_map(|t| Some((find(&t.key)?, t.from))).chain(now).collect();
    out.sort_by_key(|(_, day)| std::cmp::Reverse(*day));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::tests::{date, even};

    #[test]
    fn sums_and_counts_days() {
        let f = Facts::new(vec![])
            .with(What::Steps, even("2026-03-01", 6, 9000.0))
            .with(What::Floors, even("2026-03-02", 2, 12.0));
        let steps = find("week-steps").unwrap();
        let s = steps.standing(&f, date("2026-03-01"), date("2026-03-04"));
        assert_eq!((s.done, s.days_left, s.reached, s.lost), (36_000.0, 4, None, false));
        assert_eq!(steps.progress_text(&s, Units::default()), "36,000 of 50,000 steps");
        assert_eq!(steps.standing(&f, date("2026-03-01"), date("2026-03-20")).reached, Some(date("2026-03-06")));
        let stairs = find("stairs").unwrap();
        let s = stairs.standing(&f, date("2026-03-01"), date("2026-03-04"));
        assert_eq!((s.done, s.lost), (2.0, false));
        assert!(stairs.standing(&f, date("2026-03-01"), date("2026-03-06")).lost);
        assert!(steps.standing(&f, date("2026-04-01"), date("2026-04-08")).lost);
    }

    #[test]
    fn finished_ones_stay() {
        let f = Facts::new(vec![]).with(What::Steps, even("2026-03-01", 6, 9000.0));
        let taken = |key: &str, day: &str| Taken { key: key.into(), from: date(day) };
        let kept = [taken("water", "2026-02-10"), taken("gone", "2026-02-11")];
        let running = [taken("week-steps", "2026-03-01"), taken("stairs", "2026-03-01")];
        let won = won(&kept, &running, &f, date("2026-03-20"));
        let names: Vec<_> = won.iter().map(|(c, day)| (c.key, *day)).collect();
        assert_eq!(names, [("week-steps", date("2026-03-06")), ("water", date("2026-02-10"))]);
        assert_eq!(won[0].0.badge(won[0].1).earned, Some(date("2026-03-06")));
    }

    #[test]
    fn keys_are_unique_and_goals_possible() {
        let keys: std::collections::BTreeSet<_> = CHALLENGES.iter().map(|c| c.key).collect();
        assert_eq!(keys.len(), CHALLENGES.len());
        assert!(CHALLENGES.iter().all(|c| !matches!(c.rule, Rule::Days(_, _, n) if n > c.days)));
    }
}
