// SPDX-License-Identifier: Apache-2.0
//! Weight and body fat: a trend without the noise of single days, and goals within safe limits.

use chrono::{Days, NaiveDate};
use paceborne_health::{change, Figure, Missing, Numbers};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weighing {
    pub kg: f64,
    /// Per cent.
    #[serde(default)]
    pub fat: Option<f64>,
}

/// Around a part of the body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    /// `Waist`, `Hip`, `Chest`, `Thigh`, `Arm` or an own word.
    pub place: String,
    pub cm: f64,
}

pub use paceborne_core::units::POUND;

/// Days in which an old value fades to about a third.
const FADE: f64 = 10.0;

/// The trend line: each new value moves it a tenth of the way after one day, and more after a gap.
pub fn trend(days: &Numbers) -> Numbers {
    let mut out = Numbers::new();
    let mut last: Option<(NaiveDate, f64)> = None;
    for (day, value) in days {
        let smooth = match last {
            Some((before, old)) => {
                let share = 1.0 - (-((*day - before).num_days() as f64) / FADE).exp();
                old + (value - old) * share
            }
            None => *value,
        };
        out.insert(*day, smooth);
        last = Some((*day, smooth));
    }
    out
}

/// Weight over the square of the height.
pub fn mass_index(kg: f64, height_cm: Option<f64>) -> Figure {
    match height_cm.filter(|h| (100.0..=250.0).contains(h)) {
        Some(h) => Figure::new("mass-index", (kg / (h / 100.0).powi(2) * 10.0).round() / 10.0, "kg/m\u{b2}"),
        None => Figure::none("mass-index", "kg/m\u{b2}", vec![Missing::new("Body height", "enter it in the profile.")]),
    }
}

/// The bands of the World Health Organization for adults.
pub fn mass_index_word(value: f64) -> &'static str {
    match value {
        v if v < 18.5 => "Below the usual band",
        v if v < 25.0 => "In the usual band",
        v if v < 30.0 => "Above the usual band",
        _ => "Well above the usual band",
    }
}

/// Fat over the square of the height.
pub fn fat_index(w: &Weighing, height_cm: Option<f64>) -> Option<Figure> {
    let fat = w.kg * w.fat? / 100.0;
    Some(Figure { topic: "fat-index", ..mass_index(fat, height_cm) })
}

/// The usual fat index of women and men from 20 years: Kelly and others 2009, PLoS ONE 4:e7038, table 4.
pub const USUAL_FAT: [(f64, f64); 2] = [(5.0, 9.0), (3.0, 6.0)];

pub fn fat_index_word(value: f64, male: bool) -> &'static str {
    let (low, high) = USUAL_FAT[usize::from(male)];
    match value {
        v if v < low => "Below the usual band",
        v if v <= high => "In the usual band",
        _ => "Above the usual band",
    }
}

/// The waist over the height, both in centimetres.
pub fn waist_ratio(cm: f64, height_cm: Option<f64>) -> Option<Figure> {
    let height = height_cm.filter(|h| (100.0..=250.0).contains(h))?;
    Some(Figure::new("waist-height", (cm / height * 100.0).round() / 100.0, ""))
}

/// The bands for adults of NICE guideline NG246, point 1.9.14.
pub fn waist_ratio_word(value: f64) -> &'static str {
    match value {
        v if v < 0.4 => "Below the usual band",
        v if v < 0.5 => "In the healthy band",
        v if v < 0.6 => "Above the healthy band",
        _ => "Well above the healthy band",
    }
}

/// Everything but fat, in kilograms.
pub fn lean_kg(w: &Weighing) -> Option<f64> {
    w.fat.map(|f| w.kg * (1.0 - f / 100.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub kg: f64,
    /// Kilograms a week, without a sign.
    pub pace: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Way {
    /// Where the trend line is.
    pub now: f64,
    pub left: f64,
    /// The measured change of the last four weeks.
    pub change: Result<change::Change, Missing>,
    /// When the goal is reached at the wanted pace.
    pub planned: Option<NaiveDate>,
    /// When it is reached at the measured pace, if that goes the right way and is more than noise.
    pub heading: Option<NaiveDate>,
    /// Kilocalories a day less or more than the body uses.
    pub energy: f64,
}

/// More than this in a week is not planned, in kilograms: half to one kilogram is the public advice.
pub const FASTEST: f64 = 1.0;
/// About what a kilogram of body weight holds. It is less exact the longer it goes.
const KCAL_PER_KG: f64 = 7700.0;

/// Refuses goals that would harm.
pub fn check_goal(goal: &Goal, now_kg: f64, height_cm: Option<f64>, age: Option<f64>) -> Result<(), String> {
    if age.is_some_and(|a| a < 18.0) && goal.kg < now_kg {
        return Err("Under 18 years, losing weight belongs in the hands of a doctor.".into());
    }
    let index = mass_index(goal.kg, height_cm).value;
    if index.is_some_and(|i| i < 18.5) && goal.kg < now_kg {
        return Err("This goal is below the usual band for your height. Talk to a doctor before you go there.".into());
    }
    if index.is_none() && goal.kg < now_kg {
        return Err("Enter your height first, so that the goal can be checked.".into());
    }
    if !(0.05..=FASTEST).contains(&goal.pace) {
        return Err("Choose a pace of up to 1 kg a week. Half a kilogram is easier to keep.".into());
    }
    Ok(())
}

pub fn way(days: &Numbers, goal: &Goal, today: NaiveDate) -> Option<Way> {
    let line = trend(days);
    let (last, now) = line.range(..=today).next_back()?;
    if (today - *last).num_days() > 30 {
        return None;
    }
    let left = goal.kg - now;
    let measured = change::change(days, today - Days::new(27), today);
    let weeks = |pace: f64| {
        let days = (left.abs() / pace * 7.0).ceil();
        (days < 3650.0).then(|| today + Days::new(days as u64))
    };
    let heading =
        measured.as_ref().ok().filter(|c| c.sure && c.per_week * left > 0.0).and_then(|c| weeks(c.per_week.abs()));
    let planned = weeks(goal.pace.clamp(0.05, FASTEST));
    let energy = if left.abs() < 0.3 { 0.0 } else { left.signum() * goal.pace.min(FASTEST) * KCAL_PER_KG / 7.0 };
    Some(Way { now: *now, left, change: measured, planned, heading, energy: energy.round() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::date;

    fn falling() -> Numbers {
        (0..40u64)
            .filter(|i| i % 6 != 5)
            .map(|i| (date("2026-01-01") + Days::new(i), 82.0 - 0.07 * i as f64 + ((i * 7) % 5) as f64 * 0.3 - 0.6))
            .collect()
    }

    #[test]
    fn the_trend_is_calmer_than_the_scale() {
        let days = falling();
        let line = trend(&days);
        let jump = |n: &Numbers| {
            let v: Vec<f64> = n.values().copied().collect();
            v.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>()
        };
        assert!(jump(&line) < jump(&days) / 3.0);
        // After a month without a value the old one hardly counts.
        let gap = Numbers::from([(date("2026-01-01"), 90.0), (date("2026-02-10"), 80.0)]);
        assert!((trend(&gap)[&date("2026-02-10")] - 80.0).abs() < 0.3);
    }

    #[test]
    fn shows_the_way_to_a_goal() {
        let w = way(&falling(), &Goal { kg: 75.0, pace: 0.5 }, date("2026-02-09")).unwrap();
        assert!((79.0..80.5).contains(&w.now) && w.left < -3.5, "{w:?}");
        assert_eq!(w.energy, -550.0);
        assert!(w.heading.unwrap() > date("2026-03-01") && w.planned.unwrap() > w.heading.unwrap() - Days::new(60));
        assert!(way(&falling(), &Goal { kg: 75.0, pace: 0.5 }, date("2026-06-09")).is_none());
        // The wrong way has no date.
        assert_eq!(way(&falling(), &Goal { kg: 90.0, pace: 0.5 }, date("2026-02-09")).unwrap().heading, None);
    }

    #[test]
    fn harmful_goals_are_refused() {
        let goal = |kg, pace| Goal { kg, pace };
        assert!(check_goal(&goal(70.0, 0.5), 80.0, Some(175.0), Some(40.0)).is_ok());
        assert!(check_goal(&goal(50.0, 0.5), 60.0, Some(175.0), Some(40.0)).unwrap_err().contains("doctor"));
        assert!(check_goal(&goal(70.0, 2.0), 80.0, Some(175.0), None).is_err());
        assert!(check_goal(&goal(70.0, 0.5), 80.0, None, None).is_err());
        assert!(check_goal(&goal(60.0, 0.5), 65.0, Some(170.0), Some(15.0)).is_err());
        assert!(check_goal(&goal(56.0, 0.3), 50.0, Some(175.0), Some(20.0)).is_ok(), "gaining is fine");
        assert_eq!(mass_index_word(mass_index(70.0, Some(175.0)).value.unwrap()), "In the usual band");
        let index = fat_index(&Weighing { kg: 80.0, fat: Some(25.0) }, Some(200.0)).unwrap();
        assert_eq!((index.value, index.topic), (Some(5.0), "fat-index"));
        assert_eq!(
            (fat_index_word(5.0, false), fat_index_word(6.1, true)),
            ("In the usual band", "Above the usual band")
        );
        assert_eq!(fat_index(&Weighing { kg: 80.0, fat: None }, Some(200.0)), None);
        let ratio = |cm| waist_ratio(cm, Some(170.0)).unwrap().value.unwrap();
        assert_eq!((ratio(96.5), waist_ratio_word(ratio(96.5))), (0.57, "Above the healthy band"));
        assert_eq!(waist_ratio_word(ratio(80.0)), "In the healthy band");
        assert_eq!(waist_ratio(80.0, None), None);
        assert_eq!(lean_kg(&Weighing { kg: 80.0, fat: Some(25.0) }), Some(60.0));
    }
}
