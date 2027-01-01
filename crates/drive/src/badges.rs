// SPDX-License-Identifier: Apache-2.0
//! Badges: for the best day, for everything together, and for firsts. Each one says what it is for
//! and when it was earned.

use crate::{Facts, What};
use chrono::NaiveDate;
use paceborne_core::Units;
use paceborne_words::say;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    /// In one day.
    Day,
    /// Since the beginning.
    Ever,
}

/// Badges of one kind, from easy to hard.
pub struct Ladder {
    pub key: &'static str,
    pub what: What,
    pub scope: Scope,
    pub steps: &'static [(f64, &'static str)],
}

pub const LADDERS: &[Ladder] = &[
    Ladder {
        key: "day-steps",
        what: What::Steps,
        scope: Scope::Day,
        steps: &[
            (5e3, "Out of the door"),
            (1e4, "Round the block and on"),
            (1.5e4, "Long way home"),
            (2e4, "Worn soles"),
            (3e4, "All day on foot"),
            (4e4, "From town to town"),
        ],
    },
    Ladder {
        key: "day-floors",
        what: What::Floors,
        scope: Scope::Day,
        steps: &[
            (10.0, "No lift today"),
            (25.0, "Bell tower"),
            (50.0, "Above the roofs"),
            (100.0, "Into the clouds"),
            (200.0, "Hill people"),
        ],
    },
    Ladder {
        key: "ever-distance",
        what: What::Distance,
        scope: Scope::Ever,
        steps: &[
            (5e4, "First fifty"),
            (2.5e5, "Across a small country"),
            (1e6, "A thousand kilometres"),
            (2.5e6, "River from source to sea"),
            (5e6, "From coast to coast"),
            (1e7, "Pole to equator"),
            (2e7, "Pole to pole"),
            (4.0075e7, "Once around the world"),
        ],
    },
    Ladder {
        key: "ever-floors",
        what: What::Floors,
        scope: Scope::Ever,
        steps: &[
            (100.0, "First hundred floors"),
            (500.0, "Five hundred up"),
            (2e3, "Two thousand up"),
            (5e3, "Mountain house"),
            (1.5e4, "Above the weather"),
        ],
    },
    Ladder {
        key: "activities",
        what: What::Activities,
        scope: Scope::Ever,
        steps: &[
            (1.0, "The first one"),
            (10.0, "Ten times out"),
            (50.0, "Fifty times out"),
            (100.0, "The hundredth"),
            (250.0, "A habit"),
            (500.0, "Five hundred"),
            (1e3, "One thousand"),
            (2.5e3, "Never at home"),
        ],
    },
    Ladder {
        key: "longest-day",
        what: What::Meters,
        scope: Scope::Day,
        steps: &[
            (5e3, "Five kilometres"),
            (1e4, "Ten kilometres"),
            (21_097.5, "Half marathon"),
            (42_195.0, "Marathon distance"),
            (1e5, "One hundred in a day"),
        ],
    },
    Ladder {
        key: "ascent",
        what: What::Ascent,
        scope: Scope::Ever,
        steps: &[
            (1e3, "One thousand metres up"),
            (5e3, "Five thousand up"),
            (8849.0, "From the sea to the highest top"),
            (5e4, "Fifty thousand up"),
            (1e5, "To the edge of space"),
        ],
    },
    Ladder {
        key: "calm",
        what: What::Calm,
        scope: Scope::Ever,
        steps: &[
            (10.0, "First quiet minutes"),
            (60.0, "An hour of calm"),
            (300.0, "Five hours of calm"),
            (1200.0, "Twenty hours of calm"),
        ],
    },
    Ladder {
        key: "sets",
        what: What::Sets,
        scope: Scope::Ever,
        steps: &[
            (1.0, "The first set"),
            (50.0, "Fifty sets"),
            (250.0, "Strong habit"),
            (1000.0, "One thousand sets"),
            (5000.0, "Made of oak"),
        ],
    },
    Ladder {
        key: "missions",
        what: What::Missions,
        scope: Scope::Ever,
        steps: &[
            (1.0, "First mission"),
            (10.0, "Known voice"),
            (25.0, "Trusted runner"),
            (50.0, "Keeper of the roads"),
            (100.0, "Legend"),
        ],
    },
];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Badge {
    pub key: &'static str,
    /// 0 is the easiest one of its ladder.
    pub level: usize,
    pub name: &'static str,
    pub what: What,
    pub scope: Scope,
    pub needs: f64,
    /// The best value until now.
    pub has: f64,
    pub earned: Option<NaiveDate>,
}

impl Badge {
    pub fn share(&self) -> f64 {
        (self.has / self.needs).clamp(0.0, 1.0)
    }

    pub fn text(&self, units: Units) -> String {
        let amount = self.what.text(self.needs, units);
        match self.scope {
            Scope::Day => say!("{amount} in one day"),
            Scope::Ever => say!("{amount} in total"),
        }
    }

    pub fn art(&self) -> Vec<crate::art::Shape> {
        crate::art::badge(self.what, self.level)
    }
}

impl Ladder {
    pub fn badges(&self, facts: &Facts, today: NaiveDate) -> Vec<Badge> {
        let mut earned = vec![None; self.steps.len()];
        let (mut sum, mut best) = (0.0f64, 0.0f64);
        for (day, value) in facts.numbers(self.what).range(..=today) {
            sum += value;
            best = best.max(if self.scope == Scope::Day { *value } else { sum });
            for (slot, step) in earned.iter_mut().zip(self.steps) {
                if slot.is_none() && best >= step.0 {
                    *slot = Some(*day);
                }
            }
        }
        let made = self.steps.iter().zip(earned).enumerate().map(|(level, ((needs, name), earned))| Badge {
            key: self.key,
            level,
            name,
            what: self.what,
            scope: self.scope,
            needs: *needs,
            has: best,
            earned,
        });
        made.collect()
    }
}

/// All badges, earned and open.
pub fn all(facts: &Facts, today: NaiveDate) -> Vec<Badge> {
    LADDERS.iter().flat_map(|l| l.badges(facts, today)).collect()
}

/// The earned ones, the newest first.
pub fn earned(facts: &Facts, today: NaiveDate) -> Vec<Badge> {
    let mut out: Vec<Badge> = all(facts, today).into_iter().filter(|b| b.earned.is_some()).collect();
    out.sort_by_key(|b| std::cmp::Reverse((b.earned, b.level)));
    out
}

/// The next open one of each kind that was begun, the nearest first.
pub fn next(facts: &Facts, today: NaiveDate) -> Vec<Badge> {
    let first = |l: &Ladder| l.badges(facts, today).into_iter().find(|b| b.earned.is_none() && b.has > 0.0);
    let mut out: Vec<Badge> = LADDERS.iter().filter_map(first).collect();
    out.sort_by(|a, b| b.share().total_cmp(&a.share()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::tests::{date, entry, even};

    #[test]
    fn earned_on_the_right_day() {
        let f = Facts::new((1..=12).map(|d| entry(&format!("2026-03-{d:02}"), 3.0)).collect())
            .with(What::Steps, even("2026-03-01", 5, 10_500.0));
        let all = earned(&f, date("2026-03-31"));
        let of = |name: &str| all.iter().find(|b| b.name == name).map(|b| b.earned.unwrap());
        assert_eq!(of("The first one"), Some(date("2026-03-01")));
        assert_eq!(of("Ten times out"), Some(date("2026-03-10")));
        assert_eq!(of("Round the block and on"), Some(date("2026-03-01")));
        assert_eq!((of("Long way home"), of("Five kilometres")), (None, None));
        assert_eq!(all[0].name, "Ten times out");
        // A look back sees only what was there by then.
        assert!(earned(&f, date("2026-03-05")).iter().all(|b| b.name != "Ten times out"));
    }

    #[test]
    fn the_next_ones_are_near() {
        let f = Facts::new(vec![entry("2026-03-01", 4.0)]).with(What::Steps, even("2026-03-01", 1, 9900.0));
        let n = next(&f, date("2026-03-02"));
        assert_eq!((n[0].name, n[0].share()), ("Round the block and on", 0.99));
        assert_eq!(n[0].text(Units::default()), "10,000 steps in one day");
        assert!(n.iter().all(|b| b.what != What::Calm) && n[0].art().len() > 8);
    }

    #[test]
    fn ladders_go_up() {
        let mut names = std::collections::BTreeSet::new();
        for l in LADDERS {
            assert!(l.steps.windows(2).all(|w| w[0].0 < w[1].0), "{}", l.key);
            assert!(l.steps.iter().all(|s| names.insert(s.1)), "{}", l.key);
        }
        assert!(names.len() >= 50);
    }
}
