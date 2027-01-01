// SPDX-License-Identifier: Apache-2.0
//! What was done, set by set, and what to do next time.

use crate::moves::{self, Gear, Group};
use crate::timer::{Kind, Stage};
use crate::workout::{burnt, Amount, Step, Workout};
use chrono::NaiveDate;
use paceborne_core::units::{Units, POUND};
use paceborne_diary::Keep;
use paceborne_health::{Figure, Missing};
use paceborne_words::say;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Set {
    pub exercise: String,
    pub amount: Amount,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kg: Option<f64>,
    /// How many more would have been possible. Nothing when nobody asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Log {
    pub id: String,
    pub workout: String,
    pub name: String,
    pub day: NaiveDate,
    pub start_ms: i64,
    pub end_ms: i64,
    pub sets: Vec<Set>,
    #[serde(default)]
    pub note: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rehab: bool,
    /// Pain afterwards from 0, none, to 10, the worst there is. Only when somebody said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pain: Option<u8>,
    /// Only with a sensor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heart: Option<Pulse>,
}

/// The heart rate over one workout, in beats per minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pulse {
    pub average: u8,
    pub highest: u8,
}

impl Pulse {
    /// From one value for each second. Nothing before half a minute of them.
    pub fn of(beats: &[u8]) -> Option<Pulse> {
        let highest = *beats.iter().max()?;
        let sum: u64 = beats.iter().map(|b| u64::from(*b)).sum();
        (beats.len() >= 30).then(|| Pulse { average: (sum as f64 / beats.len() as f64).round() as u8, highest })
    }
}

impl Keep for Log {
    const KIND: &'static str = "workout-log";
    fn id(&self) -> &str {
        &self.id
    }
}

impl Set {
    /// The set of a stage as planned. The app changes the number when it was another one.
    pub fn of(stage: &Stage) -> Option<Set> {
        (stage.kind == Kind::Work).then(|| Set {
            exercise: stage.step.exercise.clone(),
            amount: stage.step.amount,
            kg: stage.step.kg,
            left: None,
        })
    }

    fn reps(&self) -> u32 {
        if let Amount::Reps(n) = self.amount {
            n
        } else {
            0
        }
    }

    fn seconds(&self) -> f64 {
        let e = moves::find(&self.exercise);
        let one = match self.amount {
            Amount::Reps(n) => f64::from(n) * e.map_or(3.0, |e| f64::from(e.moving.seconds())),
            Amount::Seconds(s) => f64::from(s),
        };
        // The amount is meant for each side, and one set stands for both.
        if e.is_some_and(|e| e.sides) {
            one * 2.0
        } else {
            one
        }
    }

    /// The weight that could be lifted once: weight times (1 + repetitions / 30). Epley 1985. Only
    /// sets of up to 12 count, since the rule gets worse with more.
    pub fn one_rep(&self) -> Option<f64> {
        let (kg, n) = (self.kg.filter(|k| *k > 0.0)?, self.reps());
        match n {
            1 => Some(kg),
            2..=12 => Some(kg * (1.0 + f64::from(n) / 30.0)),
            _ => None,
        }
    }
}

impl Log {
    pub fn minutes(&self) -> f64 {
        (self.end_ms - self.start_ms).max(0) as f64 / 60_000.0
    }

    /// Weight times repetitions. Exercises with the own body do not count here.
    pub fn volume(&self) -> f64 {
        self.sets.iter().map(|s| s.kg.unwrap_or(0.0) * f64::from(s.reps())).sum::<f64>() + 0.0
    }

    /// How many sets each part of the body had, the most first.
    pub fn parts(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for e in self.sets.iter().filter_map(|s| moves::find(&s.exercise)) {
            for part in e.works.split(',').map(|p| p.trim().to_lowercase()) {
                if ["heart", "breath", "rest", "posture", "balance"].contains(&part.as_str()) {
                    continue;
                }
                match out.iter_mut().find(|o| o.0 == part) {
                    Some(o) => o.1 += 1,
                    None => out.push((part, 1)),
                }
            }
        }
        out.sort_by_key(|o| std::cmp::Reverse(o.1));
        out
    }

    /// Energy above rest in the time of the sets and of short pauses.
    pub fn energy(&self, weight_kg: Option<f64>) -> Figure {
        let Some(kg) = weight_kg else {
            return Figure::none(
                "workout-energy",
                "kcal",
                vec![Missing::new("Weight", "enter it once in the body page.")],
            );
        };
        let sets: Vec<_> =
            self.sets.iter().filter_map(|s| Some((moves::find(&s.exercise)?.met(), s.seconds()))).collect();
        let work = burnt(&sets, self.minutes() * 60.0, kg);
        Figure::new("workout-energy", work.round(), "kcal").estimate()
    }

    pub fn groups(&self) -> BTreeMap<Group, usize> {
        let mut out = BTreeMap::new();
        for e in self.sets.iter().filter_map(|s| moves::find(&s.exercise)) {
            *out.entry(e.group).or_default() += 1;
        }
        out
    }
}

/// The last weeks of exercises for recovery, in plain words. Nothing before the first one. It only
/// repeats what was written down and does not say what that means.
pub fn recovery(logs: &[Log], today: NaiveDate) -> Option<String> {
    let mut list: Vec<&Log> =
        logs.iter().filter(|l| l.rehab && (0..28).contains(&(today - l.day).num_days())).collect();
    list.sort_by_key(|l| l.start_ms);
    if list.is_empty() {
        return None;
    }
    let mut days: Vec<NaiveDate> = list.iter().map(|l| l.day).collect();
    days.dedup();
    let mut text = match days.len() {
        1 => "Done on one day of the last four weeks.".to_string(),
        n => say!("Done on {n} days of the last four weeks."),
    };
    let pain: Vec<u8> = list.iter().filter_map(|l| l.pain).collect();
    match pain[..] {
        [] => {}
        [one] => text += &say!(" Pain afterwards: {one} of 10."),
        [first, .., last] => text += &say!(" Pain afterwards: first {first}, last {last} of 10."),
    }
    Some(text)
}

/// The best of one exercise.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Best {
    pub reps: Option<(NaiveDate, u32)>,
    pub seconds: Option<(NaiveDate, u32)>,
    pub kg: Option<(NaiveDate, f64)>,
    /// An estimate, see `Set::one_rep`.
    pub one_rep: Option<(NaiveDate, f64)>,
}

pub fn best(logs: &[Log], exercise: &str) -> Best {
    let mut out = Best::default();
    fn put<T: PartialOrd + Copy>(place: &mut Option<(NaiveDate, T)>, day: NaiveDate, value: T) {
        if place.is_none_or(|p| value > p.1) {
            *place = Some((day, value));
        }
    }
    let mut logs: Vec<&Log> = logs.iter().collect();
    logs.sort_by_key(|l| l.start_ms);
    for log in logs {
        for s in log.sets.iter().filter(|s| s.exercise == exercise) {
            match s.amount {
                Amount::Reps(n) if n > 0 => put(&mut out.reps, log.day, n),
                Amount::Seconds(n) if n > 0 => put(&mut out.seconds, log.day, n),
                _ => continue,
            }
            if let Some(kg) = s.kg.filter(|k| *k > 0.0) {
                put(&mut out.kg, log.day, kg);
            }
            if let Some(one) = s.one_rep() {
                put(&mut out.one_rep, log.day, one);
            }
        }
    }
    out
}

/// What to try next time, and why.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Next {
    pub amount: Amount,
    pub kg: Option<f64>,
    pub why: String,
}

/// First more repetitions, then more weight: the usual double progression. The step in weight is
/// at most a tenth, as the position stand of the American College of Sports Medicine advises
/// (2009, Med Sci Sports Exerc 41:687-708). It looks at the last time this exercise was done.
/// Only strength grows like this: warming up, stretching and yoga keep their numbers.
pub fn next(logs: &[Log], exercise: &str, planned: Amount, weights: Units) -> Option<Next> {
    let e = moves::find(exercise).filter(|e| matches!(e.group, Group::Legs | Group::Upper | Group::Core))?;
    let last = logs.iter().filter(|l| l.sets.iter().any(|s| s.exercise == exercise)).max_by_key(|l| l.start_ms)?;
    let sets: Vec<&Set> = last.sets.iter().filter(|s| s.exercise == exercise).collect();
    let kg = sets.iter().filter_map(|s| s.kg).reduce(f64::max);
    let tired = sets.iter().any(|s| s.left == Some(0));
    let value = |a: Amount| match a {
        Amount::Reps(n) | Amount::Seconds(n) => n,
    };
    let least = sets.iter().map(|s| value(s.amount)).min()?;
    let make = |n: u32| match planned {
        Amount::Reps(_) => Amount::Reps(n),
        Amount::Seconds(_) => Amount::Seconds(n),
    };
    let same_kind = sets.iter().all(|s| matches!(s.amount, Amount::Reps(_)) == matches!(planned, Amount::Reps(_)));
    if !same_kind {
        return None;
    }
    let goal = value(planned);
    let (step, top) = if matches!(planned, Amount::Reps(_)) { (1, 15) } else { (5, 60) };
    // One step below the goal is where the last time led to, also when the plan has grown since.
    if least < goal && (tired || least + step < goal) {
        let why = say!("Last time one set had {least} and not {goal}. Do {goal} in all sets first.");
        return Some(Next { amount: planned, kg, why });
    }
    if tired {
        let why = "All sets were done, but nothing was left at the end. The same once more.".into();
        return Some(Next { amount: make(least), kg, why });
    }
    if let (Some(kg), true) = (kg, e.gear == Some(Gear::Dumbbells) && least >= 12) {
        // In the half kilograms or the pounds that dumbbells have.
        let (one, grid) = if weights == Units::Metric { (1.0, 0.5) } else { (POUND, 1.0) };
        let more = (kg / one * 1.1 / grid + 1e-6).floor() * grid * one;
        let more = if more > kg + 0.01 { more } else { kg + grid * one };
        let why = say!("All sets had {least} or more. Take {} now, with fewer repetitions.", weights.load(more));
        return Some(Next { amount: make(8), kg: Some(more), why });
    }
    if least >= top {
        let main = e.works.split(',').next().unwrap_or_default();
        let harder = moves::instead_of(exercise, &moves::Filter::default())
            .into_iter()
            .find(|o| o.level > e.level && o.works.contains(main) && o.gear.is_none_or(|g| Some(g) == e.gear));
        let why = match harder {
            Some(h) => say!("You did {least} in all sets. {} would be the next step.", h.name),
            None => say!("You did {least} in all sets. Go slower, or keep it as it is."),
        };
        return Some(Next { amount: make(least), kg, why });
    }
    let why = say!("All sets had {least} or more. A little more this time.");
    Some(Next { amount: make(least + step), kg, why })
}

/// The part of a workout that grows: what is done in rounds. Warming up and cooling down stay short.
pub fn growing(w: &Workout) -> impl Iterator<Item = &Step> {
    w.blocks.iter().filter(|b| b.rounds > 1).flat_map(|b| &b.steps)
}

/// A workout with the numbers for today.
pub fn adapt(w: &Workout, logs: &[Log], weights: Units) -> Workout {
    let mut out = w.clone();
    for s in out.blocks.iter_mut().filter(|b| b.rounds > 1).flat_map(|b| &mut b.steps) {
        if let Some(n) = next(logs, &s.exercise, s.amount, weights) {
            (s.amount, s.kg) = (n.amount, n.kg.or(s.kg));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, n).unwrap()
    }

    fn log(n: u32, exercise: &str, reps: &[u32], kg: Option<f64>, left: Option<u32>) -> Log {
        let set = |r: &u32| Set { exercise: exercise.into(), amount: Amount::Reps(*r), kg, left };
        Log {
            id: n.to_string(),
            workout: "a".into(),
            name: "Test".into(),
            day: day(n),
            start_ms: i64::from(n) * 86_400_000,
            end_ms: i64::from(n) * 86_400_000 + 1_800_000,
            sets: reps.iter().map(set).collect(),
            note: String::new(),
            rehab: false,
            pain: None,
            heart: None,
        }
    }

    #[test]
    fn the_heart_rate_needs_half_a_minute() {
        assert_eq!((Pulse::of(&[]), Pulse::of(&[120; 29])), (None, None));
        let beats: Vec<u8> = (100..160).collect();
        assert_eq!(Pulse::of(&beats), Some(Pulse { average: 130, highest: 159 }));
    }

    #[test]
    fn sets_are_counted_for_the_parts_that_worked() {
        let mut both = log(3, "bridge", &[10, 10], None, None);
        let bridge = both.parts();
        assert!(!bridge.is_empty() && bridge.iter().all(|p| p.1 == 2), "{bridge:?}");
        both.sets.extend(log(3, "nothing-like-it", &[10], None, None).sets);
        assert_eq!(both.parts(), bridge);
    }

    #[test]
    fn recovery_repeats_what_was_written_down() {
        let done = |n: u32, pain: Option<u8>| Log { rehab: true, pain, ..log(n, "bridge", &[10], None, None) };
        assert_eq!(recovery(&[log(3, "bridge", &[10], None, None)], day(4)), None);
        assert_eq!(recovery(&[done(3, None)], day(4)).unwrap(), "Done on one day of the last four weeks.");
        let logs = [done(5, Some(2)), done(1, Some(5)), done(3, None)];
        assert_eq!(
            recovery(&logs, day(6)).unwrap(),
            "Done on 3 days of the last four weeks. Pain afterwards: first 5, last 2 of 10."
        );
    }

    #[test]
    fn best_and_volume() {
        let logs = [log(2, "curl", &[10, 9], Some(12.0), None), log(1, "curl", &[14], Some(10.0), None)];
        let b = best(&logs, "curl");
        assert_eq!((b.reps, b.kg), (Some((day(1), 14)), Some((day(2), 12.0))));
        assert_eq!(b.one_rep, Some((day(2), 16.0)));
        assert_eq!((logs[0].volume(), logs[0].minutes()), (228.0, 30.0));
        assert!(logs[0].energy(Some(70.0)).estimate && logs[0].energy(None).value.is_none());
        assert_eq!(best(&logs, "squat"), Best::default());
    }

    #[test]
    fn next_time() {
        let plan = Amount::Reps(10);
        let ask = |l: Log| next(&[l], "curl", plan, Units::Metric).unwrap();
        assert_eq!(ask(log(1, "curl", &[10, 8], Some(10.0), None)).amount, plan);
        assert_eq!(ask(log(1, "curl", &[10, 10], Some(10.0), None)).amount, Amount::Reps(11));
        assert_eq!(ask(log(1, "curl", &[10, 10], Some(10.0), Some(0))).amount, Amount::Reps(10));
        let heavier = ask(log(1, "curl", &[12, 12], Some(10.0), Some(2)));
        assert_eq!((heavier.amount, heavier.kg), (Amount::Reps(8), Some(11.0)));
        let pounds =
            next(&[log(1, "curl", &[12, 12], Some(20.0 * POUND), None)], "curl", plan, Units::Imperial).unwrap();
        assert!(pounds.why.contains("Take 22 lb now"), "{}", pounds.why);
        let harder = next(&[log(1, "squat", &[15, 16], None, None)], "squat", plan, Units::Metric).unwrap();
        assert!(harder.why.contains("next step") || harder.why.contains("slower"), "{}", harder.why);
        assert!(next(&[], "curl", plan, Units::Metric).is_none());
        let grown = next(&[log(1, "curl", &[11, 11], None, None)], "curl", Amount::Reps(12), Units::Metric).unwrap();
        assert!(grown.amount == Amount::Reps(12) && grown.why.contains("A little more"), "{}", grown.why);
        let walked = Set { exercise: "march".into(), amount: Amount::Seconds(60), kg: None, left: None };
        let warm = Log { sets: vec![walked], ..log(1, "curl", &[], None, None) };
        assert!(next(&[warm], "march", Amount::Seconds(60), Units::Metric).is_none(), "a warm-up does not grow");
    }

    #[test]
    fn only_work_is_logged() {
        let w = &crate::ready::all()[0];
        let sets: Vec<_> = crate::timer::stages(w).iter().filter_map(Set::of).collect();
        assert!(!sets.is_empty() && sets.iter().all(|s| moves::find(&s.exercise).is_some()));
        assert_eq!(adapt(w, &[], Units::Metric), *w);
        let squats = [log(1, "squat", &[12, 12], None, None)];
        let run = crate::ready::find("before-run").unwrap();
        assert!(
            adapt(&run, &squats, Units::Metric) == run && growing(&run).next().is_none(),
            "a warm-up stays as it is"
        );
    }
}
