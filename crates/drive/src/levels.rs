// SPDX-License-Identifier: Apache-2.0
//! One level across all parts of the app. Points come from moving, resting and caring, and a day has
//! a limit, so that nobody has to overdo it. The rule is open: `RULES` is shown on the page.

use crate::{Facts, What};
use chrono::NaiveDate;
use serde::Serialize;

pub struct Rule {
    pub what: What,
    /// Points for each one.
    pub each: f64,
    /// At most in a day.
    pub most: f64,
    pub text: &'static str,
}

pub const RULES: &[Rule] = &[
    Rule { what: What::Steps, each: 0.005, most: 50.0, text: "1 point for 200 steps" },
    Rule { what: What::Active, each: 0.5, most: 45.0, text: "1 point for 2 active minutes" },
    Rule { what: What::Minutes, each: 0.5, most: 45.0, text: "1 point for 2 minutes of an activity" },
    Rule { what: What::Sets, each: 2.0, most: 40.0, text: "2 points for a set" },
    Rule { what: What::Calm, each: 1.0, most: 15.0, text: "1 point for a calm minute" },
];
/// Points for a night of seven to nine hours.
pub const NIGHT: f64 = 20.0;
pub const NIGHT_TEXT: &str = "20 points for a night of 7 to 9 hours";

/// The points of one day.
pub fn points(facts: &Facts, day: NaiveDate) -> f64 {
    let of = |r: &Rule| (facts.on(r.what, day) * r.each).clamp(0.0, r.most);
    let slept = (420.0..=540.0).contains(&facts.on(What::Sleep, day));
    RULES.iter().map(of).sum::<f64>().round() + if slept { NIGHT } else { 0.0 }
}

/// Points in total at which a level begins: 100 more for each level than for the one before.
pub fn begins(level: u32) -> f64 {
    let n = f64::from(level.saturating_sub(1));
    50.0 * n * (n + 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Level {
    pub level: u32,
    pub points: f64,
    /// Points since this level began, and all that it takes.
    pub into: f64,
    pub needs: f64,
}

pub fn of_points(points: f64) -> Level {
    let mut level = 1;
    while begins(level + 1) <= points {
        level += 1;
    }
    Level { level, points, into: points - begins(level), needs: begins(level + 1) - begins(level) }
}

/// The level at the end of `day`.
pub fn level(facts: &Facts, day: NaiveDate) -> Level {
    let Some(first) = facts.first() else { return of_points(0.0) };
    of_points(first.iter_days().take_while(|d| *d <= day).map(|d| points(facts, d)).sum())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::tests::{date, even};

    #[test]
    fn a_day_has_a_limit() {
        let f = Facts::new(vec![]).with(What::Steps, even("2026-03-01", 2, 90_000.0));
        assert_eq!(points(&f, date("2026-03-01")), 50.0);
        let f = f.with(What::Sleep, even("2026-03-01", 1, 480.0)).with(What::Calm, even("2026-03-01", 1, 5.0));
        assert_eq!((points(&f, date("2026-03-01")), points(&f, date("2026-03-03"))), (75.0, 0.0));
        assert_eq!(level(&f, date("2026-03-02")).points, 125.0);
    }

    #[test]
    fn levels_take_longer_each_time() {
        assert_eq!((begins(1), begins(2), begins(3), begins(4)), (0.0, 100.0, 300.0, 600.0));
        let l = of_points(350.0);
        assert_eq!((l.level, l.into, l.needs), (3, 50.0, 300.0));
        assert_eq!(level(&Facts::default(), date("2026-03-02")).level, 1);
        // A usual day of about 90 points brings level 25 in a year.
        assert!((24..=27).contains(&of_points(90.0 * 365.0).level));
    }
}
