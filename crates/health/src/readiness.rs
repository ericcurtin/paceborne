// SPDX-License-Identifier: Apache-2.0
//! How rested the body looks this morning, out of 100, from its own usual values.

use crate::{
    figure::{total, Part, Score},
    stats::along,
    usual::{write, Usual, LEAST},
    Figure, Kind, Missing, Numbers,
};
use chrono::{Days, NaiveDate};
use paceborne_train::fitness::{self, Loads};
use paceborne_words::say;

/// The values of the nights by the day of waking, and what else plays a part.
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    pub hrv: &'a Numbers,
    pub rest_heart: &'a Numbers,
    pub breathing: &'a Numbers,
    pub skin_temperature: &'a Numbers,
    /// The score of the last night, 0 to 100.
    pub sleep_score: Option<f64>,
    /// Minutes that are open from the last two weeks.
    pub sleep_debt: Option<f64>,
    /// Effort of every day with training.
    pub loads: &'a Loads,
}

/// The share of points for a number of steps of spread in the good direction. A value as usual gives
/// three quarters, so that only a day better than usual is full.
fn share(steps: f64) -> f64 {
    along(&[(-2.5, 0.0), (-1.0, 0.45), (0.0, 0.75), (1.0, 1.0)], steps)
}

/// Compares the last night with the own usual range and says so in words.
fn against(kind: Kind, days: &Numbers, day: NaiveDate) -> Result<(f64, String), Missing> {
    let today = *days.get(&day).ok_or_else(|| Missing::new(kind.name(), "there is no value for last night."))?;
    let usual = Usual::of(kind, days, day)?;
    Ok((usual.steps(today), say!("{}, usual are {}", write(kind, today), write(kind, usual.middle))))
}

pub fn readiness(inputs: &Inputs, day: NaiveDate) -> Score {
    let mut parts = Vec::new();
    let mut missing = Vec::new();
    let mut heart = false;
    match against(Kind::Hrv, inputs.hrv, day) {
        Ok((steps, text)) => {
            heart = true;
            // Far above usual is no better than a little above.
            parts.push(Part::new("hrv", "Heart-rate variability", share(steps), 30.0, text));
        }
        Err(m) => missing.push(m),
    }
    match against(Kind::RestingHeart, inputs.rest_heart, day) {
        Ok((steps, text)) => {
            heart = true;
            parts.push(Part::new("resting-heart", "Resting heart rate", share(-steps), 20.0, text));
        }
        Err(m) => missing.push(m),
    }
    match inputs.sleep_score {
        Some(score) => {
            let debt = inputs.sleep_debt.unwrap_or(0.0);
            let text = match inputs.sleep_debt {
                Some(d) if d >= 60.0 => {
                    say!("Score {score:.0}, {} open", paceborne_core::units::duration(d * 60.0))
                }
                _ => say!("Score {score:.0}"),
            };
            let good = along(&[(30.0, 0.0), (85.0, 1.0)], score) * along(&[(120.0, 1.0), (600.0, 0.6)], debt);
            parts.push(Part::new("sleep", "Sleep", good, 25.0, text));
        }
        None => missing.push(Missing::new("Sleep", "last night is not known.")),
    }
    if let Some((form, text)) = load(inputs.loads, day) {
        parts.push(Part::new("load", "Recent training", form, 15.0, text));
    } else {
        missing.push(Missing::new("Recent training", "two weeks of activities are needed."));
    }
    // Only more than usual counts here, because less means nothing bad.
    for (kind, key, name, of) in [
        (Kind::Breathing, "breathing", "Breathing rate", 5.0),
        (Kind::SkinTemperature, "skin-temperature", "Skin temperature", 5.0),
    ] {
        let days = if kind == Kind::Breathing { inputs.breathing } else { inputs.skin_temperature };
        match against(kind, days, day) {
            Ok((steps, text)) => {
                parts.push(Part::new(key, name, along(&[(1.0, 1.0), (3.0, 0.0)], steps), of, text));
            }
            Err(m) => missing.push(m),
        }
    }
    let known: f64 = parts.iter().map(|p| p.of).sum();
    if !heart || known < 50.0 {
        let why = if heart {
            "sleep or training is needed beside the heart values.".to_string()
        } else {
            say!("{LEAST} nights with heart-rate variability or resting heart rate are needed first, and last night.")
        };
        missing.insert(0, Missing::new("Readiness", why));
        return Score { figure: Figure::none("readiness", "of 100", missing), word: "", parts };
    }
    let figure = total("readiness", &parts, missing);
    let word = match figure.value.unwrap_or_default() {
        v if v >= 75.0 => "Well rested",
        v if v >= 55.0 => "As usual",
        v if v >= 40.0 => "A bit tired",
        _ => "Take it easy",
    };
    Score { figure, word, parts }
}

/// Fatigue against fitness after the training of the days before.
fn load(loads: &Loads, day: NaiveDate) -> Option<(f64, String)> {
    let first = *loads.keys().next()?;
    if (day - first).num_days() < 14 {
        return None;
    }
    let eve = day - Days::new(1);
    let today = *fitness::curve(loads, &Loads::new(), eve, eve, eve).first()?;
    // Both averages begin at zero and are too low at first, the slow one for longer. This takes it out.
    let whole = |t: f64| 1.0 - (-((day - first).num_days() as f64) / t).exp();
    let before = |v: f64, t: f64| v / whole(t);
    let fitness = before(today.fitness, fitness::FITNESS_DAYS);
    let form = (fitness - before(today.fatigue, fitness::FATIGUE_DAYS)) / fitness.max(10.0);
    let word = match form {
        f if f < -0.3 => "Much more than you are used to",
        f if f < -0.1 => "More than you are used to",
        f if f < 0.15 => "About what you are used to",
        _ => "Less than you are used to",
    };
    Some((along(&[(-0.6, 0.0), (-0.3, 0.4), (-0.1, 0.75), (0.1, 1.0)], form), word.into()))
}

/// Several values away from usual at once. It is said in plain words and names no illness.
#[derive(Clone, Debug, PartialEq)]
pub struct Together {
    pub what: Vec<&'static str>,
    pub text: String,
}

/// At least three of four signs on two days in a row (after the idea of Mishra and others 2020).
pub fn together(inputs: &Inputs, day: NaiveDate) -> Option<Together> {
    let signs = |day: NaiveDate| -> Vec<&'static str> {
        [
            (Kind::RestingHeart, inputs.rest_heart, 1.0),
            (Kind::Hrv, inputs.hrv, -1.0),
            (Kind::Breathing, inputs.breathing, 1.0),
            (Kind::SkinTemperature, inputs.skin_temperature, 1.0),
        ]
        .into_iter()
        .filter(|(kind, days, side)| against(*kind, days, day).is_ok_and(|(s, _)| s * side > 2.0))
        .map(|(kind, ..)| kind.name())
        .collect()
    };
    let what = signs(day);
    if what.len() < 3 || signs(day - Days::new(1)).len() < 2 {
        return None;
    }
    let text = "Several of your night values are away from usual at once. That can come from little sleep, alcohol, \
                heat, hard training, or a cold on its way. Take it easy today. If you feel ill, listen to that and not \
                to the numbers, and see a doctor when it stays or gets worse.";
    Some(Together { what, text: text.into() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::tests::date;

    struct Person {
        hrv: Numbers,
        rest: Numbers,
        breath: Numbers,
        skin: Numbers,
        loads: Loads,
    }

    /// Sixty ordinary days that end on 1 March.
    fn person() -> Person {
        let day = |i: u64| date("2026-01-01") + Days::new(i);
        let wave = |i: u64, a: f64| (i as f64 * 1.9).sin() * a;
        let line = |middle: f64, a: f64| (0..60).map(|i| (day(i), middle + wave(i, a))).collect::<Numbers>();
        Person {
            hrv: line(48.0, 4.0),
            rest: line(55.0, 1.2),
            breath: line(14.5, 0.3),
            skin: line(34.0, 0.2),
            loads: (0..60).filter(|i| i % 2 == 0).map(|i| (day(i), 60.0)).collect(),
        }
    }

    impl Person {
        fn inputs(&self) -> Inputs<'_> {
            Inputs {
                hrv: &self.hrv,
                rest_heart: &self.rest,
                breathing: &self.breath,
                skin_temperature: &self.skin,
                sleep_score: Some(80.0),
                sleep_debt: Some(60.0),
                loads: &self.loads,
            }
        }
    }

    #[test]
    fn a_usual_day_is_in_the_upper_middle() {
        let p = person();
        let day = date("2026-02-20");
        let s = readiness(&p.inputs(), day);
        assert!((60.0..95.0).contains(&s.figure.value.unwrap()), "{s:?}");
        assert_eq!((s.parts.len(), s.parts.iter().map(|p| p.of).sum::<f64>(), s.figure.missing.len()), (6, 100.0, 0));
        assert!(together(&p.inputs(), day).is_none());
    }

    #[test]
    fn a_bad_night_and_a_fever_show() {
        let mut p = person();
        let day = date("2026-03-01");
        for d in [day, day - Days::new(1)] {
            p.hrv.insert(d, 28.0);
            p.rest.insert(d, 64.0);
            p.skin.insert(d, 35.4);
        }
        let inputs = Inputs { sleep_score: Some(45.0), ..p.inputs() };
        let s = readiness(&inputs, day);
        assert!(s.figure.value.unwrap() < 40.0 && s.word == "Take it easy", "{s:?}");
        let t = together(&inputs, day).unwrap();
        assert!(t.what.len() == 3 && t.text.contains("see a doctor"));
    }

    #[test]
    fn hard_training_lowers_it() {
        let mut p = person();
        let day = date("2026-03-01");
        let before = readiness(&p.inputs(), day).figure.value.unwrap();
        (1..5).for_each(|i| {
            p.loads.insert(day - Days::new(i), 220.0);
        });
        let s = readiness(&p.inputs(), day);
        assert!(s.figure.value.unwrap() < before - 5.0);
        assert!(s.parts.iter().any(|x| x.text == "Much more than you are used to"));
    }

    #[test]
    fn too_little_gives_no_number() {
        let p = person();
        let none = Numbers::new();
        let early = readiness(&p.inputs(), date("2026-01-05"));
        assert_eq!(early.figure.value, None);
        assert!(early.figure.missing[0].why.starts_with("7 nights"), "{early:?}");
        let empty = Inputs { hrv: &none, rest_heart: &none, breathing: &none, skin_temperature: &none, ..p.inputs() };
        assert_eq!(readiness(&empty, date("2026-02-20")).figure.value, None);
        // Without variability and temperature there is a number, and the gaps are named.
        let some = Inputs { hrv: &none, skin_temperature: &none, ..p.inputs() };
        let s = readiness(&some, date("2026-02-20"));
        assert!(s.figure.value.is_some());
        assert_eq!(
            s.figure.missing.iter().map(|m| m.what).collect::<Vec<_>>(),
            ["Heart-rate variability", "Skin temperature"]
        );
        let bare = Inputs { sleep_score: None, loads: &Loads::new(), ..some };
        assert_eq!(readiness(&bare, date("2026-02-20")).figure.value, None);
    }
}
