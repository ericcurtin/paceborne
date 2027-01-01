// SPDX-License-Identifier: Apache-2.0
//! Energy that the body uses in a day: at rest, by moving, and for digesting. All of it is an
//! estimate.

use crate::{Figure, Missing};
use serde::Serialize;

/// What is known about the body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub weight_kg: Option<f64>,
    pub height_cm: Option<f64>,
    /// The length of a step, when somebody measured it.
    pub step_cm: Option<f64>,
    pub age: Option<f64>,
    /// 0.0 for women, 1.0 for men, nothing when it was not said.
    pub male: Option<f64>,
}

/// Mifflin, St Jeor and others 1990, in kilocalories a day.
pub fn resting(body: &Body) -> Figure {
    let mut missing = Vec::new();
    let mut need = |what: &'static str, value: Option<f64>, low: f64, high: f64| {
        let ok = value.filter(|v| (low..=high).contains(v));
        if ok.is_none() {
            missing.push(Missing::new(what, "enter it in the profile."));
        }
        ok
    };
    let weight = need("Weight", body.weight_kg, 25.0, 400.0);
    let height = need("Body height", body.height_cm, 100.0, 250.0);
    let age = need("Year of birth", body.age, 15.0, 110.0);
    let (Some(kg), Some(cm), Some(age)) = (weight, height, age) else {
        return Figure::none("resting-energy", "kcal", missing);
    };
    let male = body.male.unwrap_or(0.5);
    let value = 10.0 * kg + 6.25 * cm - 5.0 * age + 5.0 * male - 161.0 * (1.0 - male);
    let sex =
        body.male.is_none().then(|| Missing::new("Sex", "it is not given, so the middle of both formulas is used."));
    Figure::new("resting-energy", value.round(), "kcal").estimate().but(sex)
}

/// Kilocalories for walking that far, above those of resting: 0.1 ml of oxygen for each kilogram and
/// metre (ACSM), and 5 kcal for each litre.
pub fn walking(meters: f64, weight_kg: f64) -> f64 {
    (meters * 0.1 * weight_kg / 1000.0 * 5.0).max(0.0)
}

/// Metres for a number of steps when nothing measured the way: the own length of a step, else 41.4 %
/// of the height.
pub fn meters_of_steps(steps: f64, body: &Body) -> f64 {
    steps * body.step_cm.unwrap_or(body.height_cm.unwrap_or(170.0) * 0.414) / 100.0
}

/// Kilocalories above resting for `minutes` of something with a value from the compendium.
pub fn by_met(met: f64, minutes: f64, weight_kg: f64) -> f64 {
    ((met - 1.0) * weight_kg * minutes / 60.0).max(0.0)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Day {
    pub total: Figure,
    pub resting: f64,
    pub walking: f64,
    pub exercise: f64,
    pub digesting: f64,
}

/// The whole day, or the part of it that is over (`share` from 0 to 1). `walked` are the metres
/// outside of exercises, `exercise` the kilocalories of exercises above resting. Digesting takes about
/// a tenth of all.
pub fn day(body: &Body, share: f64, walked: Option<f64>, exercise: f64) -> Day {
    let base = resting(body);
    let Some(rest) = base.value else {
        let total = Figure::none("daily-energy", "kcal", base.missing);
        return Day { total, resting: 0.0, walking: 0.0, exercise, digesting: 0.0 };
    };
    let resting = rest * share.clamp(0.0, 1.0);
    let walking = walking(walked.unwrap_or(0.0), body.weight_kg.unwrap_or(70.0));
    let digesting = (resting + walking + exercise) / 9.0;
    let mut missing = base.missing;
    if walked.is_none() {
        missing.push(Missing::new("Steps", "they are not known, so only rest and exercises count."));
    }
    let total = Figure::new("daily-energy", (resting + walking + exercise + digesting).round(), "kcal");
    Day { total: total.estimate().but(missing), resting, walking, exercise, digesting }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: Body =
        Body { weight_kg: Some(70.0), height_cm: Some(175.0), step_cm: None, age: Some(40.0), male: Some(1.0) };

    #[test]
    fn an_own_step_counts_before_the_height() {
        assert!((meters_of_steps(1000.0, &BODY) - 724.5).abs() < 0.01);
        assert_eq!(meters_of_steps(1000.0, &Body { step_cm: Some(80.0), ..BODY }), 800.0);
    }

    #[test]
    fn resting_energy_follows_the_formula() {
        assert_eq!(resting(&BODY).value, Some((700.0f64 + 1093.75 - 200.0 + 5.0).round()));
        assert_eq!(resting(&Body { male: Some(0.0), ..BODY }).value, Some(1433.0));
        let unsaid = resting(&Body { male: None, ..BODY });
        assert_eq!((unsaid.value, unsaid.missing.len()), (Some(1516.0), 1));
        let gaps = resting(&Body { height_cm: None, age: Some(400.0), ..BODY });
        assert_eq!((gaps.value, gaps.missing.len()), (None, 2));
    }

    #[test]
    fn a_day_adds_up() {
        let d = day(&BODY, 1.0, Some(6000.0), 400.0);
        assert!((d.walking - 210.0).abs() < 1e-9);
        let total = d.total.value.unwrap();
        assert!((total - (d.resting + 610.0) / 0.9).abs() < 1.0 && d.total.estimate, "{total}");
        assert!(day(&BODY, 0.5, None, 0.0).total.value.unwrap() < 900.0);
        assert!(day(&Body::default(), 1.0, None, 0.0).total.value.is_none());
        assert!((by_met(4.0, 30.0, 70.0) - 105.0).abs() < 1e-9);
        assert!((meters_of_steps(10_000.0, &Body { height_cm: Some(170.0), ..BODY }) - 7038.0).abs() < 1.0);
    }
}
