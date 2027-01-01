// SPDX-License-Identifier: Apache-2.0
//! Blood pressure measured at home, with the classes of a public guideline in plain words.

use crate::{Entry, Item};
use chrono::{Days, NaiveDate};
use paceborne_words::meant;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pressure {
    pub upper: f64,
    pub lower: f64,
    #[serde(default)]
    pub pulse: Option<u16>,
}

impl Pressure {
    pub(crate) fn check(&self) -> Result<(), String> {
        let ok = (50.0..=300.0).contains(&self.upper) && (25.0..=200.0).contains(&self.lower);
        if !ok {
            Err("The upper value lies between 50 and 300, the lower one between 25 and 200 mmHg.".into())
        } else if self.lower >= self.upper {
            Err("The upper value comes first and is the higher one.".into())
        } else {
            Ok(())
        }
    }
}

/// Classes of the European Society of Cardiology 2024 for values measured at home.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Class {
    /// Below 90 over 60. The guideline has no class for it.
    Low,
    NotElevated,
    Elevated,
    High,
}

impl Class {
    pub fn of(upper: f64, lower: f64) -> Class {
        if upper >= 135.0 || lower >= 85.0 {
            Class::High
        } else if upper >= 120.0 || lower >= 70.0 {
            Class::Elevated
        } else if upper < 90.0 || lower < 60.0 {
            // A low lower value alone, with a usual upper one, is common.
            if upper < 90.0 {
                Class::Low
            } else {
                Class::NotElevated
            }
        } else {
            Class::NotElevated
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Class::Low => meant("Low (pressure)"),
            Class::NotElevated => "Not raised",
            Class::Elevated => "A little raised",
            Class::High => meant("High (pressure)"),
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Class::Low => "Lower than most people have. Without dizziness this is usually no problem. If you feel faint, talk to a doctor.",
            Class::NotElevated => "In the range that the guideline aims for.",
            Class::Elevated => "Above the range that the guideline aims for, but not in its class of high blood pressure. Show the values at your next visit to a doctor.",
            Class::High => "In the class that the guideline calls high when it is measured at home. Only a doctor can say what it means for you, so make an appointment and bring the values.",
        }
    }
}

/// One reading that must not wait.
pub fn urgent(p: &Pressure) -> Option<&'static str> {
    (p.upper >= 180.0 || p.lower >= 110.0).then_some(
        "This is very high. Sit still for five minutes and measure again. If it stays there, get medical help today. With \
         pain in the chest, short breath, trouble to see or speak, or a numb side, call the emergency number now.",
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Week {
    pub upper: f64,
    pub lower: f64,
    pub readings: usize,
    pub days: usize,
    /// Nothing when fewer than six readings on three days are there: one reading says little.
    pub class: Option<Class>,
}

/// The mean of the last seven days. The first day is left out when there are more than three, as
/// the guideline advises, because the first readings are often too high.
pub fn week(entries: &[Entry], today: NaiveDate) -> Option<Week> {
    let from = today - Days::new(6);
    let mut mine: Vec<(NaiveDate, Pressure)> = entries
        .iter()
        .filter(|e| (from..=today).contains(&e.day()))
        .filter_map(|e| match e.item {
            Item::Pressure(p) if p.check().is_ok() => Some((e.day(), p)),
            _ => None,
        })
        .collect();
    mine.sort_by_key(|m| m.0);
    let count =
        |list: &[(NaiveDate, Pressure)]| list.iter().map(|m| m.0).collect::<std::collections::BTreeSet<_>>().len();
    let first = mine.first()?.0;
    if count(&mine) > 3 {
        mine.retain(|m| m.0 != first);
    }
    let n = mine.len() as f64;
    let mean = |f: fn(&Pressure) -> f64| mine.iter().map(|m| f(&m.1)).sum::<f64>() / n;
    let (upper, lower, days) = (mean(|p| p.upper), mean(|p| p.lower), count(&mine));
    let class = (mine.len() >= 6 && days >= 3).then(|| Class::of(upper.round(), lower.round()));
    Some(Week { upper, lower, readings: mine.len(), days, class })
}

/// How to measure so that the numbers can be compared.
pub const HOW: &str = "Sit for five minutes with your back and arm at rest and the cuff at the height of your heart. Do not \
talk. No coffee, smoke or sport in the half hour before. Measure twice with a minute in between, in the morning and in the \
evening, for three to seven days.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::at;

    fn reading(day: u32, hour: i64, upper: f64, lower: f64) -> Entry {
        at(&format!("2026-03-{day:02}"), hour, Item::Pressure(Pressure { upper, lower, pulse: None }))
    }

    #[test]
    fn classes_follow_the_guideline() {
        assert_eq!(Class::of(118.0, 68.0), Class::NotElevated);
        assert_eq!(Class::of(118.0, 72.0), Class::Elevated);
        assert_eq!(Class::of(134.0, 84.0), Class::Elevated);
        assert_eq!(Class::of(135.0, 70.0), Class::High);
        assert_eq!(Class::of(120.0, 85.0), Class::High);
        assert_eq!((Class::of(85.0, 55.0), Class::of(112.0, 58.0)), (Class::Low, Class::NotElevated));
    }

    #[test]
    fn a_week_needs_enough_readings() {
        let today = crate::tests::date("2026-03-07");
        let one = week(&[reading(7, 8, 150.0, 95.0)], today).unwrap();
        assert_eq!((one.class, one.readings), (None, 1));
        // The first day is too high and does not count.
        let mut list = vec![reading(3, 8, 170.0, 100.0), reading(3, 9, 168.0, 100.0)];
        for d in 4..=7 {
            list.extend([reading(d, 8, 128.0, 78.0), reading(d, 20, 124.0, 76.0)]);
        }
        list.push(reading(1, 8, 200.0, 120.0));
        list.remove(10);
        let w = week(&list, today).unwrap();
        assert_eq!((w.upper, w.lower, w.days, w.class), (126.0, 77.0, 4, Some(Class::Elevated)));
        assert!(week(&[], today).is_none());
    }

    #[test]
    fn swapped_and_urgent_values() {
        let p = |upper, lower| Pressure { upper, lower, pulse: None };
        assert!(p(80.0, 120.0).check().unwrap_err().contains("higher one"));
        assert!(p(900.0, 80.0).check().is_err() && p(120.0, 80.0).check().is_ok());
        assert!(urgent(&p(182.0, 95.0)).is_some() && urgent(&p(150.0, 95.0)).is_none());
    }
}
