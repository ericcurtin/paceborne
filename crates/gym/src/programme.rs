// SPDX-License-Identifier: Apache-2.0
//! Several weeks of workouts that grow a little and have an easy week in between.

use crate::log::Log;
use crate::ready;
use crate::workout::{Amount, Workout};
use chrono::{Datelike as _, Duration, NaiveDate, Weekday};
use paceborne_diary::Keep;
use paceborne_words::say;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Programme {
    pub id: String,
    pub name: String,
    pub text: String,
    pub weeks: u32,
    /// Names of workouts, one for each training day of a week.
    pub days: Vec<String>,
}

/// A programme that somebody started.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Taken {
    pub programme: Programme,
    pub start: NaiveDate,
    pub weekdays: Vec<Weekday>,
}

impl Keep for Programme {
    const KIND: &'static str = "programme";
    fn id(&self) -> &str {
        &self.id
    }
}

impl Keep for Taken {
    const KIND: &'static str = "programme-taken";
    fn id(&self) -> &str {
        &self.programme.id
    }
}

pub fn all() -> Vec<Programme> {
    let p = |id: &str, name: &str, text: &str, weeks, days: &[&str]| Programme {
        id: id.into(),
        name: name.into(),
        text: text.into(),
        weeks,
        days: days.iter().map(|d| d.to_string()).collect(),
    };
    vec![
        p(
            "start",
            "Strong from zero",
            "Two short days a week. For everybody who has not done this before.",
            6,
            &["first-steps", "first-steps"],
        ),
        p(
            "whole",
            "Three times whole body",
            "The simplest plan that works, without gear.",
            8,
            &["whole-body", "core", "whole-body"],
        ),
        p(
            "dumbbells",
            "Eight weeks with dumbbells",
            "Slowly more repetitions, then more weight.",
            8,
            &["weights", "core", "weights"],
        ),
        p(
            "runner",
            "Beside the running",
            "Legs and core twice a week. Best on the days of a hard run, not before one.",
            8,
            &["runner-legs", "core"],
        ),
        p(
            "hot",
            "Four weeks out of breath",
            "Short and hard, with a flow of yoga to come down.",
            4,
            &["quick-hot", "morning-flow", "quiet-hot"],
        ),
        p(
            "loose",
            "Supple again",
            "Ten minutes most days, for hips, back and shoulders.",
            4,
            &["desk-back", "morning-flow", "desk-back", "balance-flow", "evening-flow"],
        ),
    ]
}

/// How much of the plan a week has. It grows by 5 percent, and each fourth week is easy.
fn share(week: u32) -> f64 {
    let grown = 1.0 + 0.05 * f64::from(week - week / 4);
    if week % 4 == 3 {
        grown * 0.7
    } else {
        grown
    }
}

fn scale(w: &Workout, share: f64) -> Workout {
    let mut out = w.clone();
    for s in out.blocks.iter_mut().filter(|b| b.rounds > 1).flat_map(|b| &mut b.steps) {
        s.amount = match s.amount {
            Amount::Reps(n) => Amount::Reps((f64::from(n) * share).round().max(1.0) as u32),
            Amount::Seconds(n) => Amount::Seconds(((f64::from(n) * share / 5.0).round() * 5.0).max(5.0) as u32),
        };
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub date: NaiveDate,
    /// Counts from 1.
    pub week: u32,
    pub workout: Workout,
    pub done: bool,
}

impl Taken {
    /// It starts on `start` or on the next of the weekdays.
    pub fn new(programme: Programme, start: NaiveDate, weekdays: &[Weekday]) -> Result<Taken, String> {
        let mut weekdays = weekdays.to_vec();
        weekdays.sort_by_key(|d| d.num_days_from_monday());
        weekdays.dedup();
        match (weekdays.len(), programme.days.len()) {
            (a, b) if a != b => Err(say!("This programme needs {b} days a week, and {a} are chosen.")),
            _ => Ok(Taken { programme, start, weekdays }),
        }
    }

    /// All days. `own` are the workouts that somebody made. A day counts as done when its workout
    /// was logged on it or up to two days later, and each log counts for one day only.
    pub fn days(&self, own: &[Workout], logs: &[Log]) -> Vec<Day> {
        let mut free: Vec<&Log> = logs.iter().collect();
        free.sort_by_key(|l| l.start_ms);
        let mut out = Vec::new();
        let dates = self.start.iter_days().filter(|d| self.weekdays.contains(&d.weekday()));
        let per_week = self.programme.days.len();
        for (i, date) in dates.take(self.programme.weeks as usize * per_week).enumerate() {
            let id = &self.programme.days[i % per_week];
            let Some(w) = own.iter().find(|w| w.id == *id).cloned().or_else(|| ready::find(id)) else { continue };
            let week = (i / per_week) as u32;
            let fits = |l: &&Log| l.workout == *id && l.day >= date && l.day <= date + Duration::days(2);
            let done = free.iter().position(fits).map(|p| free.remove(p)).is_some();
            out.push(Day { date, week: week + 1, workout: scale(&w, share(week)), done });
        }
        out
    }
}

/// The next day that is open, with a word for days that were missed. Nothing has to be made up for.
pub fn next(days: &[Day], today: NaiveDate) -> Option<(&Day, String)> {
    let day = days.iter().find(|d| !d.done && d.date >= today)?;
    let missed = days.iter().filter(|d| !d.done && d.date < today && d.date >= today - Duration::days(14)).count();
    let word = match (missed, (day.date - today).num_days()) {
        (0 | 1, 0) => "Today is a training day.".to_string(),
        (0 | 1, 1) => "Tomorrow you train again. Rest is part of it.".into(),
        (0 | 1, n) => say!("The next training is in {n} days."),
        (n, _) => say!("{n} days were missed in two weeks. Leave them, and go on with this one a bit easier."),
    };
    Some((day, word))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    #[test]
    fn programmes_are_whole() {
        for p in all() {
            assert!(p.days.iter().all(|d| ready::find(d).is_some()), "{}", p.id);
            let days: Vec<Weekday> =
                [0u8, 2, 4, 1, 6][..p.days.len()].iter().map(|n| Weekday::try_from(*n).unwrap()).collect();
            let taken = Taken::new(p.clone(), day(3, 2), &days).unwrap();
            let list = taken.days(&[], &[]);
            assert_eq!(list.len(), p.weeks as usize * p.days.len());
            assert!(list.iter().all(|d| d.workout.problems().is_empty()));
            assert!(list.windows(2).all(|w| w[0].date < w[1].date));
        }
        assert!(Taken::new(all()[0].clone(), day(3, 2), &[Weekday::Mon]).is_err());
    }

    #[test]
    fn grows_with_easy_weeks() {
        let shares: Vec<f64> = (0..8).map(share).collect();
        assert!(shares[0] == 1.0 && shares[2] > shares[1] && shares[3] < shares[0] && shares[4] > shares[2]);
        assert!(shares.iter().all(|s| *s < 1.4), "{shares:?}");
    }

    #[test]
    fn marks_what_was_done() {
        let taken = Taken::new(all()[0].clone(), day(3, 2), &[Weekday::Mon, Weekday::Thu]).unwrap();
        let log = |d: u32| Log {
            id: d.to_string(),
            workout: "first-steps".into(),
            name: String::new(),
            day: day(3, d),
            start_ms: i64::from(d),
            end_ms: 0,
            sets: vec![],
            note: String::new(),
            rehab: false,
            pain: None,
            heart: None,
        };
        let days = taken.days(&[], &[log(3), log(12)]);
        assert_eq!(days.iter().map(|d| d.done).take(4).collect::<Vec<_>>(), [true, false, false, true]);
        let (n, word) = next(&days, day(3, 13)).unwrap();
        assert_eq!(n.date, day(3, 16));
        assert!(word.starts_with("2 days were missed"));
        assert_eq!(next(&days, day(3, 2)).unwrap().0.date, day(3, 5));
        assert!(next(&days, day(12, 1)).is_none());
    }
}
