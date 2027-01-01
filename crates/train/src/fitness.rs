// SPDX-License-Identifier: Apache-2.0
//! Fitness, fatigue and form: what training of the last weeks leaves behind. The model is that of
//! Banister and others 1975, in the simple form with averages that fade.

use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Effort scores by day.
pub type Loads = BTreeMap<NaiveDate, f64>;

pub const FITNESS_DAYS: f64 = 42.0;
pub const FATIGUE_DAYS: f64 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Day {
    pub day: NaiveDate,
    pub load: f64,
    pub fitness: f64,
    pub fatigue: f64,
    /// Fitness less fatigue of the evening before. Above zero means rested.
    pub form: f64,
    /// Made from planned and not from finished training.
    pub planned: bool,
    /// Less than six weeks of data came before, so the fitness is still too low.
    pub settling: bool,
}

/// One entry for every day from `from` to `to`. Days after `today` use the planned loads.
pub fn curve(done: &Loads, planned: &Loads, from: NaiveDate, to: NaiveDate, today: NaiveDate) -> Vec<Day> {
    let first = done.keys().chain(planned.keys()).next().copied().unwrap_or(from).min(from);
    // Twenty years are enough for anybody, and a wrong date must not take for ever.
    let first = first.max(from - Days::new(7300));
    let begun = done.range(first..).next().map_or(first, |(d, _)| *d);
    let (keep_fit, keep_tired) = ((-1.0 / FITNESS_DAYS).exp(), (-1.0 / FATIGUE_DAYS).exp());
    let (mut fitness, mut fatigue) = (0.0, 0.0);
    let mut out = Vec::new();
    for day in first.iter_days().take_while(|d| *d <= to) {
        let ahead = day > today;
        let load = if ahead { planned } else { done }.get(&day).copied().unwrap_or(0.0).max(0.0);
        let form = fitness - fatigue;
        fitness = fitness * keep_fit + load * (1.0 - keep_fit);
        fatigue = fatigue * keep_tired + load * (1.0 - keep_tired);
        if day >= from {
            let settling = (day - begun).num_days() < 42;
            out.push(Day { day, load, fitness, fatigue, form, planned: ahead, settling });
        }
    }
    out
}

/// What a form means, as a share of the fitness. The limits are habit among coaches and no law.
pub fn form_word(day: &Day) -> &'static str {
    if day.settling {
        return "Still learning about you";
    }
    match day.form / day.fitness.max(10.0) {
        f if f > 0.25 => "Very rested",
        f if f > 0.05 => "Fresh",
        f if f > -0.10 => "Balanced",
        f if f > -0.30 => "Building",
        f if f > -0.50 => "Tired",
        _ => "Very tired",
    }
}

/// The last seven days against the four weeks before today.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    pub week: f64,
    /// The mean week of the last four, this one included.
    pub usual: f64,
    pub trend: Trend,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Trend {
    /// Less than four weeks of data.
    Unknown,
    Easing,
    Keeping,
    Building,
    Jumping,
}

impl Trend {
    pub fn text(self) -> &'static str {
        match self {
            Trend::Unknown => "Four weeks of training are needed to say what is usual for you.",
            Trend::Easing => {
                "Clearly less than your usual week. Good for a break, too little to keep your fitness for long."
            }
            Trend::Keeping => "About your usual week. This keeps your fitness.",
            Trend::Building => "A bit more than usual. This is how fitness grows.",
            Trend::Jumping => {
                "Much more than your usual week. A few easy days would let your body catch up. This compares you with \
                 yourself only and does not predict injuries."
            }
        }
    }
}

pub fn balance(done: &Loads, today: NaiveDate) -> Balance {
    // An empty sum is -0, and would be shown so.
    let sum = |days: u64| done.range(today - Days::new(days - 1)..=today).map(|(_, l)| l).sum::<f64>() + 0.0;
    let (week, usual) = (sum(7), sum(28) / 4.0);
    let old = done.keys().next().is_some_and(|d| (today - *d).num_days() >= 27);
    let trend = match week / usual {
        _ if !old || usual <= 0.0 => Trend::Unknown,
        r if r < 0.8 => Trend::Easing,
        r if r <= 1.1 => Trend::Keeping,
        r if r <= 1.4 => Trend::Building,
        _ => Trend::Jumping,
    };
    Balance { week, usual, trend }
}

/// How alike the last seven days were: their mean divided by their standard deviation, 2.5 at most.
/// `None` with less than four days of training, where there is rest enough. Foster 1998.
pub fn sameness(done: &Loads, today: NaiveDate) -> Option<f64> {
    let days: Vec<f64> = (0..7).map(|i| done.get(&(today - Days::new(i))).map_or(0.0, |l| l.max(0.0))).collect();
    if days.iter().filter(|l| **l > 0.0).count() < 4 {
        return None;
    }
    let mean = days.iter().sum::<f64>() / 7.0;
    let spread = (days.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / 7.0).sqrt();
    Some((mean / spread.max(mean / 2.5)).min(2.5))
}

/// What that means. From 2 on the days hardly differ.
pub fn sameness_text(v: f64) -> &'static str {
    match v {
        v if v < 1.5 => "Hard and easy days differ well.",
        v if v < 2.0 => "The days are rather alike. An easier day between two hard ones helps you to recover.",
        _ => "Every day is about as hard as the last. Make easy days easier, or take one off.",
    }
}

/// A range for the effort of the coming week, from the mean of the last three full weeks.
pub fn week_range(done: &Loads, week_start: NaiveDate) -> Option<(f64, f64)> {
    let from = week_start - Days::new(21);
    let sum: f64 = done.range(from..week_start).map(|(_, l)| l).sum();
    let old = done.keys().next().is_some_and(|d| *d <= from + Days::new(6));
    (old && sum > 0.0).then_some((sum / 3.0 * 0.8, sum / 3.0 * 1.15))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::day;

    fn even(from: &str, days: u64, load: f64) -> Loads {
        (0..days).map(|i| (day(from) + Days::new(i), load)).collect()
    }

    #[test]
    fn an_even_load_ends_at_itself() {
        let done = even("2025-01-01", 365, 50.0);
        let today = day("2025-12-31");
        let c = curve(&done, &Loads::new(), day("2025-12-01"), today, today);
        assert_eq!(c.len(), 31);
        let last = c.last().unwrap();
        assert!((last.fitness - 50.0).abs() < 0.1 && (last.fatigue - 50.0).abs() < 0.1 && last.form.abs() < 0.1);
        assert!(!last.settling && !last.planned);
        assert_eq!(form_word(last), "Balanced");
    }

    #[test]
    fn rest_brings_form() {
        let done = even("2025-01-01", 100, 60.0);
        let today = day("2025-04-10");
        let c = curve(&done, &Loads::new(), today, today + Days::new(14), today);
        assert!(c[1].planned && c[14].form > 15.0, "{}", c[14].form);
        assert!(c[14].fitness < c[0].fitness && c[14].fatigue < c[14].fitness);
        let more = curve(&done, &even("2025-04-11", 14, 120.0), today, today + Days::new(14), today);
        assert!(more[14].form < 0.0 && more[14].fitness > c[0].fitness);
        assert_eq!(form_word(&more[14]), "Very tired");
    }

    #[test]
    fn any_range_works() {
        let none = Loads::new();
        let d = day("2026-01-01");
        assert_eq!(curve(&none, &none, d, d, d)[0].fitness, 0.0);
        assert!(curve(&none, &none, d, d - Days::new(3), d).is_empty());
        let whole = curve(&even("2025-01-01", 60, 40.0), &none, day("2025-01-01"), d, d);
        let part = curve(&even("2025-01-01", 60, 40.0), &none, day("2025-06-01"), d, d);
        assert_eq!(whole.last(), part.last(), "the range does not change the values");
        assert!(whole[10].settling);
    }

    #[test]
    fn compares_with_the_own_usual() {
        let mut done = even("2025-01-01", 90, 40.0);
        let today = day("2025-03-31");
        assert_eq!(balance(&done, today).trend, Trend::Keeping);
        (0..7).for_each(|i| *done.get_mut(&(today - Days::new(i))).unwrap() = 90.0);
        let b = balance(&done, today);
        assert_eq!((b.trend, b.week), (Trend::Jumping, 630.0));
        assert!(b.trend.text().contains("does not predict injuries"));
        assert_eq!(balance(&even("2025-03-20", 10, 40.0), today).trend, Trend::Unknown);
        let (low, high) = week_range(&even("2025-01-01", 90, 40.0), day("2025-03-31")).unwrap();
        assert!((low - 224.0).abs() < 0.1 && (high - 322.0).abs() < 0.1);
        assert_eq!(week_range(&even("2025-03-20", 10, 40.0), day("2025-03-31")), None);
    }

    #[test]
    fn days_that_are_all_alike_are_noticed() {
        let today = day("2025-03-31");
        assert_eq!(sameness(&even("2025-01-01", 90, 40.0), today), Some(2.5));
        assert_eq!(sameness(&even("2025-03-29", 3, 40.0), today), None);
        let mut week = even("2025-03-25", 7, 30.0);
        week.insert(day("2025-03-27"), 120.0);
        week.insert(day("2025-03-30"), 150.0);
        week.remove(&day("2025-03-31"));
        assert!(sameness_text(sameness(&week, today).unwrap()).starts_with("Hard and easy"));
    }

    #[test]
    fn a_week_without_training_is_a_plain_zero() {
        let day = NaiveDate::from_ymd_opt(2026, 5, 4).unwrap();
        let week = balance(&Loads::new(), day).week;
        assert!(week == 0.0 && week.is_sign_positive());
    }
}
