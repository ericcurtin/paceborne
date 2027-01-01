// SPDX-License-Identifier: Apache-2.0
//! Blood glucose. The app keeps and counts, it advises nothing about food or insulin.

use paceborne_health::{Figure, Missing};
use paceborne_words::say;
use serde::{Deserialize, Serialize};

/// Milligrams a decilitre for one millimole a litre.
pub const MG: f64 = 18.0182;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Moment {
    #[default]
    Any,
    Fasting,
    BeforeMeal,
    /// About two hours after the first bite.
    AfterMeal,
    Bedtime,
    Night,
    Sport,
}

impl Moment {
    pub const ALL: [Moment; 7] = [
        Moment::Any,
        Moment::Fasting,
        Moment::BeforeMeal,
        Moment::AfterMeal,
        Moment::Bedtime,
        Moment::Night,
        Moment::Sport,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Moment::Any => "Any time",
            Moment::Fasting => "Fasting",
            Moment::BeforeMeal => "Before a meal",
            Moment::AfterMeal => "2 h after a meal",
            Moment::Bedtime => "At bedtime",
            Moment::Night => "At night",
            Moment::Sport => "Around sport",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Glucose {
    pub mmol: f64,
    #[serde(default)]
    pub moment: Moment,
}

/// The range to stay in. It is a matter between a person and the care team.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Range {
    pub low: f64,
    pub high: f64,
}

impl Default for Range {
    fn default() -> Self {
        // For most adults with diabetes: Battelino and others 2019.
        Range { low: 3.9, high: 10.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Shares {
    pub count: usize,
    pub below: f64,
    pub within: f64,
    pub above: f64,
    pub mean: f64,
}

/// The shares of values below, in and above the range, 0 to 1.
pub fn shares(values: &[f64], range: Range) -> Option<Shares> {
    let good: Vec<f64> = values.iter().copied().filter(|v| (0.5..=56.0).contains(v)).collect();
    if good.is_empty() {
        return None;
    }
    let part = |f: &dyn Fn(f64) -> bool| good.iter().filter(|v| f(**v)).count() as f64 / good.len() as f64;
    Some(Shares {
        count: good.len(),
        below: part(&|v| v < range.low),
        within: part(&|v| v >= range.low && v <= range.high),
        above: part(&|v| v > range.high),
        mean: good.iter().sum::<f64>() / good.len() as f64,
    })
}

/// The glucose management indicator in per cent, only for a sensor that is worn all the time.
/// `values` come with their time, and at least 70 % of 14 days must be there.
pub fn indicator(values: &[(i64, f64)]) -> Figure {
    let quarters: std::collections::BTreeSet<i64> = values.iter().map(|v| v.0.div_euclid(900_000)).collect();
    let share = quarters.len() as f64 / (14.0 * 96.0);
    if share < 0.7 {
        let why = say!("a sensor worn for 14 days is needed. {:.0}% of that time is there.", share * 100.0);
        return Figure::none("glucose-indicator", "%", vec![Missing::new("Glucose values", why)]);
    }
    let mean = values.iter().map(|v| v.1).sum::<f64>() / values.len() as f64;
    Figure::new("glucose-indicator", ((3.31 + 0.02392 * mean * MG) * 10.0).round() / 10.0, "%").estimate()
}

/// Said at once when a value is far off. `None` for all others.
pub fn urgent(mmol: f64) -> Option<&'static str> {
    if mmol < 3.0 {
        Some("This is very low. Act on it now as your care team taught you, and do not stay alone. If somebody faints, call the emergency number.")
    } else if mmol < 3.9 {
        Some("This is low. Act on it as your care team taught you, and measure again after 15 minutes.")
    } else if mmol >= 16.7 {
        Some("This is very high. Measure again. If it stays, or you vomit, are very thirsty or breathe fast, get medical help now.")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_shares() {
        let s = shares(&[3.5, 5.0, 6.0, 7.0, 12.0, 0.0, f64::NAN], Range::default()).unwrap();
        assert_eq!((s.count, s.below, s.within, s.above), (5, 0.2, 0.6, 0.2));
        assert!(shares(&[], Range::default()).is_none());
    }

    #[test]
    fn the_indicator_needs_a_sensor() {
        let line: Vec<(i64, f64)> = (0..14 * 288).map(|i| (i * 300_000, 154.0 / MG)).collect();
        assert_eq!(indicator(&line).value, Some(7.0));
        let few = indicator(&line[..500]);
        assert!(few.value.is_none() && few.missing[0].why.contains("12%"), "{few:?}");
    }

    #[test]
    fn far_off_values_have_words() {
        assert!(urgent(2.8).unwrap().contains("very low") && urgent(3.5).is_some());
        assert!(urgent(18.0).unwrap().contains("medical help") && urgent(6.0).is_none());
    }
}
