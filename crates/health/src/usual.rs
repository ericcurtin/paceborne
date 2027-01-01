// SPDX-License-Identifier: Apache-2.0
//! What is usual for one person, and whether a day is away from it.

use crate::{
    stats::{median, quantile, spread},
    Kind, Missing, Numbers,
};
use chrono::{Days, NaiveDate};
use paceborne_train::totals::Period;
use paceborne_words::say;
use serde::Serialize;

/// The days before the day in question that say what is usual.
pub const WINDOW: u64 = 28;
/// With fewer days than this nothing is said.
pub const LEAST: usize = 7;
/// Up to here the range is called new.
pub const SETTLED: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Usual {
    pub low: f64,
    pub middle: f64,
    pub high: f64,
    /// Days that it was made from.
    pub days: usize,
    /// Less than two weeks, so it can still move a lot.
    pub new: bool,
    /// One step of spread. On a scale of logarithms for heart-rate variability.
    step: f64,
    log: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    Below,
    Within,
    Above,
}

/// The least spread that is believed. Even a very steady person and a good device differ this much
/// from day to day.
fn least_spread(kind: Kind, middle: f64) -> f64 {
    match kind {
        Kind::RestingHeart | Kind::Heart => 1.5,
        // In logarithms: about 8 %.
        Kind::Hrv => 0.08,
        Kind::Breathing => 0.4,
        Kind::Oxygen => 0.7,
        Kind::SkinTemperature => 0.25,
        Kind::BodyTemperature => 0.2,
        Kind::Weight => 0.5,
        Kind::BodyFat => 0.8,
        Kind::Glucose => 0.5,
        Kind::BloodPressure => 5.0,
        Kind::Vo2Max => 1.0,
        _ => middle.abs() * 0.1,
    }
}

impl Usual {
    /// From the 28 days before `day`. The day itself does not count, so that it can be compared.
    pub fn of(kind: Kind, days: &Numbers, day: NaiveDate) -> Result<Usual, Missing> {
        let values: Vec<f64> = days.range(day - Days::new(WINDOW)..day).map(|(_, v)| *v).collect();
        Usual::from_values(kind, &values)
    }

    pub fn from_values(kind: Kind, values: &[f64]) -> Result<Usual, Missing> {
        let log = kind == Kind::Hrv;
        let values: Vec<f64> =
            values.iter().filter(|v| kind.is_possible(**v)).map(|v| if log { v.ln() } else { *v }).collect();
        if values.len() < LEAST {
            return Err(Missing::new(
                kind.name(),
                say!("{} of {LEAST} days are there to say what is usual for you.", values.len()),
            ));
        }
        let middle = median(&values).unwrap_or_default();
        let step = spread(&values).unwrap_or_default().max(least_spread(kind, middle));
        let (low, high) = if kind.is_sum() {
            // Steps and the like are uneven: many usual days and a few very long ones.
            (quantile(&values, 0.1).unwrap_or(middle), quantile(&values, 0.9).unwrap_or(middle))
        } else {
            (middle - 2.0 * step, middle + 2.0 * step)
        };
        let back = |v: f64| if log { v.exp() } else { v };
        let high = if kind == Kind::Oxygen { high.min(100.0) } else { high };
        Ok(Usual {
            low: back(low),
            middle: back(middle),
            high: back(high),
            days: values.len(),
            new: values.len() < SETTLED,
            step,
            log,
        })
    }

    pub fn place(&self, value: f64) -> Place {
        if value < self.low {
            Place::Below
        } else if value > self.high {
            Place::Above
        } else {
            Place::Within
        }
    }

    /// How many steps of spread a value lies above the middle, negative below it.
    pub fn steps(&self, value: f64) -> f64 {
        let (value, middle) = if self.log { (value.max(1e-6).ln(), self.middle.ln()) } else { (value, self.middle) };
        (value - middle) / self.step
    }
}

/// What a screen says about a day, without any judgement about health.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Notice {
    pub kind: Kind,
    pub place: Place,
    /// Days in a row, this one included, on the same side of the range.
    pub in_a_row: u32,
    pub usual: Usual,
    pub text: String,
    /// Present only when it matters.
    pub doctor: Option<&'static str>,
}

impl Notice {
    /// The notice in words, with the ends of the range written as the reader wants them.
    pub fn words(&self, low: &str, high: &str) -> String {
        let side = match self.place {
            Place::Within => "In",
            Place::Above => "Above",
            Place::Below => "Below",
        };
        let mut text = say!("{side} your usual range of {low} to {high}.");
        if self.in_a_row > 1 {
            text.push_str(&say!(" That is so for {} days.", self.in_a_row));
        }
        if self.usual.new {
            text.push_str(&say!(" The range is new and will still move."));
        }
        text
    }
}

fn show(kind: Kind, value: f64) -> String {
    let digits = match kind {
        Kind::Weight
        | Kind::BodyFat
        | Kind::Breathing
        | Kind::SkinTemperature
        | Kind::BodyTemperature
        | Kind::Glucose
        | Kind::Water
        | Kind::Vo2Max => 1,
        _ => 0,
    };
    if digits == 0 && value.abs() >= 1000.0 {
        return paceborne_core::units::count(value.round() as i64);
    }
    let text = format!("{value:.digits$}");
    if text.trim_start_matches(['-', '0', '.']).is_empty() {
        text.trim_start_matches('-').into()
    } else {
        text
    }
}

/// The value with its unit, such as `54 bpm` or `36.6 °C`.
pub fn write(kind: Kind, value: f64) -> String {
    let unit = kind.unit();
    let gap = if unit.is_empty() || unit == "%" { "" } else { " " };
    format!("{}{gap}{unit}", show(kind, value))
}

/// Compares a day with the own usual range. An error says why that is not possible.
pub fn notice(kind: Kind, days: &Numbers, day: NaiveDate) -> Result<Notice, Missing> {
    let today = *days.get(&day).ok_or_else(|| Missing::new(kind.name(), "there is no value for this day."))?;
    let usual = Usual::of(kind, days, day)?;
    let place = usual.place(today);
    let mut in_a_row = 1;
    if place != Place::Within {
        while in_a_row < 28 {
            let before = days.get(&(day - Days::new(u64::from(in_a_row))));
            if before.is_none_or(|v| usual.place(*v) != place) {
                break;
            }
            in_a_row += 1;
        }
    }
    let doctor = doctor(kind, place, today, in_a_row);
    let mut n = Notice { kind, place, in_a_row, usual, text: String::new(), doctor };
    n.text = n.words(&show(kind, usual.low), &write(kind, usual.high));
    Ok(n)
}

fn doctor(kind: Kind, place: Place, value: f64, in_a_row: u32) -> Option<&'static str> {
    match kind {
        Kind::Oxygen if value < 92.0 => Some(
            "Sensors on the wrist or finger are often wrong. If a second reading is also below 92 % or you are short \
             of breath, get medical help now.",
        ),
        Kind::BodyTemperature if value >= 39.5 => {
            Some("A high fever, or a fever that stays, is a reason to call a doctor.")
        }
        Kind::RestingHeart | Kind::Breathing if place == Place::Above && in_a_row >= 5 => {
            Some("When this stays, or you feel unwell, talk to a doctor.")
        }
        Kind::Weight if place != Place::Within && in_a_row >= 14 => {
            Some("A change of weight that you did not want is a reason to see a doctor.")
        }
        _ => None,
    }
}

/// The mean of one week, month or year.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Mean {
    pub start: NaiveDate,
    /// For each day that has a value. Days without one are left out and do not count as zero.
    pub mean: f64,
    /// Days with a value, and days that are over.
    pub days: u32,
    pub of: u32,
}

/// Oldest first. Periods without any value are left out.
pub fn means(days: &Numbers, period: Period, week: chrono::Weekday, today: NaiveDate) -> Vec<Mean> {
    let mut out: Vec<Mean> = Vec::new();
    for (day, value) in days.range(..=today) {
        let start = period.start(*day, week);
        match out.last_mut() {
            Some(m) if m.start == start => {
                m.mean += value;
                m.days += 1;
            }
            _ => {
                let end = period.next(start).min(today.succ_opt().unwrap_or(today));
                out.push(Mean { start, mean: *value, days: 1, of: (end - start).num_days() as u32 });
            }
        }
    }
    out.iter_mut().for_each(|m| m.mean /= f64::from(m.days));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::tests::date;
    use chrono::Weekday;

    /// Ninety days around 54 beats, with a small wave.
    fn pulse() -> Numbers {
        (0..90u64)
            .map(|i| (date("2026-01-01") + Days::new(i), 54.0 + (i as f64 * 1.7).sin() * 1.5 + (i % 3) as f64 - 1.0))
            .collect()
    }

    #[test]
    fn finds_the_day_that_is_different() {
        let mut days = pulse();
        let day = date("2026-03-31");
        let n = notice(Kind::RestingHeart, &days, day).unwrap();
        assert_eq!((n.place, n.usual.days, n.doctor), (Place::Within, 28, None));
        for i in 0..5 {
            days.insert(day - Days::new(i), 66.0);
        }
        let n = notice(Kind::RestingHeart, &days, day).unwrap();
        assert_eq!((n.place, n.in_a_row), (Place::Above, 5));
        assert!(n.usual.steps(66.0) > 3.0 && n.doctor.is_some());
        assert!(n.text.starts_with("Above your usual range of 5") && n.text.contains("for 5 days"), "{}", n.text);
    }

    #[test]
    fn nonsense_in_the_past_does_not_move_the_range() {
        let day = date("2026-03-31");
        let mut days = pulse();
        let good = Usual::of(Kind::RestingHeart, &days, day).unwrap();
        days.insert(date("2026-03-20"), 0.0);
        days.insert(date("2026-03-21"), 125.0);
        let bad = Usual::of(Kind::RestingHeart, &days, day).unwrap();
        assert!((good.middle - bad.middle).abs() < 0.5 && (good.high - bad.high).abs() < 1.0, "{good:?} {bad:?}");
    }

    #[test]
    fn says_when_it_is_too_early() {
        let days: Numbers = pulse().into_iter().take(5).collect();
        let why = Usual::of(Kind::RestingHeart, &days, date("2026-01-06")).unwrap_err();
        assert_eq!(why.text(), "Resting heart rate: 5 of 7 days are there to say what is usual for you.");
        let days: Numbers = pulse().into_iter().take(10).collect();
        assert!(notice(Kind::RestingHeart, &days, date("2026-01-10")).unwrap().text.contains("will still move"));
        assert!(notice(Kind::RestingHeart, &days, date("2026-01-12")).is_err());
    }

    #[test]
    fn variability_is_judged_by_its_share() {
        let days: Numbers =
            (0..28u64).map(|i| (date("2026-01-01") + Days::new(i), if i % 2 == 0 { 40.0 } else { 50.0 })).collect();
        let u = Usual::of(Kind::Hrv, &days, date("2026-01-29")).unwrap();
        // The same share up and down, so more milliseconds above than below.
        assert!(u.high - u.middle > u.middle - u.low && u.low > 0.0, "{u:?}");
        assert!((u.steps(u.middle * 2.0) + u.steps(u.middle / 2.0)).abs() < 1e-9);
    }

    #[test]
    fn steps_use_most_days_and_not_all() {
        let mut days: Numbers =
            (0..28u64).map(|i| (date("2026-01-01") + Days::new(i), 7000.0 + (i % 5) as f64 * 500.0)).collect();
        days.insert(date("2026-01-15"), 42_000.0);
        let u = Usual::of(Kind::Steps, &days, date("2026-01-29")).unwrap();
        assert_eq!((u.low, u.middle, u.place(42_000.0)), (7000.0, 8000.0, Place::Above));
        assert!(u.high < 10_000.0);
    }

    #[test]
    fn means_leave_missing_days_out() {
        let days = Numbers::from([
            (date("2026-01-05"), 10.0),
            (date("2026-01-07"), 20.0),
            (date("2026-01-19"), 5.0),
            (date("2026-01-20"), 7.0),
        ]);
        let m = means(&days, Period::Week, Weekday::Mon, date("2026-01-20"));
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].mean, m[0].days, m[0].of), (15.0, 2, 7));
        assert_eq!((m[1].mean, m[1].days, m[1].of), (6.0, 2, 2));
        assert_eq!(means(&days, Period::Year, Weekday::Mon, date("2026-01-20"))[0].of, 20);
    }

    #[test]
    fn writes_units() {
        assert_eq!(write(Kind::Weight, 71.25), "71.2 kg");
        assert_eq!(write(Kind::Oxygen, 97.4), "97%");
        assert_eq!(write(Kind::SkinTemperature, -0.01), "0.0 \u{b0}C");
        assert_eq!(write(Kind::Steps, 8000.0), "8,000");
    }
}
