// SPDX-License-Identifier: Apache-2.0
use crate::{dice, wave, Run, Today, HOUR, MINUTE};
use chrono::{Datelike, Weekday};
use paceborne_core::Sport;
use paceborne_gym::{
    log::{Log, Set},
    ready,
    workout::Amount,
};
use paceborne_train::totals::Entry;

/// Tuesday, Thursday and a longer run on Sunday, with some that were left out.
pub fn run(d: &Today) -> Option<Run> {
    let (km, hour) = match d.day.weekday() {
        Weekday::Tue => (5.0 + 2.0 * d.along, 18.2),
        Weekday::Thu => (5.5 + 2.5 * d.along, 18.0),
        Weekday::Sun => (8.0 + 6.0 * d.along, 9.4),
        _ => return None,
    };
    if d.ill > 0.0 || dice(d.n, 70) < 0.12 {
        return None;
    }
    let meters = km * 1000.0 * (1.0 + 0.06 * wave(d.n, 71));
    let pace = 372.0 - 26.0 * d.along + 7.0 * wave(d.n, 72);
    Some(Run { start: d.at(hour + 0.2 * wave(d.n, 73)), meters, seconds: meters / 1000.0 * pace })
}

pub fn activity(d: &Today) -> Option<Entry> {
    let run = d.run?;
    let minutes = run.seconds / 60.0;
    Some(Entry {
        id: format!("sample-run-{}", d.n),
        day: d.day,
        sport: Sport::Run,
        meters: run.meters.round(),
        moving_s: run.seconds.round(),
        ascent: (run.meters / 1000.0 * (6.0 + 3.0 * dice(d.n, 74))).round(),
        kcal: (run.meters / 1000.0 * 74.0).round(),
        effort: Some((minutes * 1.3).round()),
        intensity: (minutes * 1.5).round(),
        heart: None,
    })
}

/// A workout on Monday and on Friday, with a little more from month to month.
pub fn logs(days: &[Today]) -> Vec<Log> {
    let all = ready::all();
    let mut out = Vec::new();
    for d in days {
        let which = match d.day.weekday() {
            Weekday::Mon => 0,
            Weekday::Fri => 1,
            _ => continue,
        };
        if d.ill > 0.0 || dice(d.n, 80) < 0.2 {
            continue;
        }
        let w = &all[which.min(all.len() - 1)];
        let mut sets = Vec::new();
        for block in &w.blocks {
            for _ in 0..block.rounds.max(1) {
                for s in &block.steps {
                    let amount = match s.amount {
                        Amount::Reps(n) => Amount::Reps(n + (4.0 * d.along) as u32),
                        other => other,
                    };
                    sets.push(Set { exercise: s.exercise.clone(), amount, kg: s.kg, left: Some(2) });
                }
            }
        }
        let start = d.start + 19 * HOUR;
        out.push(Log {
            id: format!("sample-workout-{}", d.n),
            workout: w.id.clone(),
            name: w.name.clone(),
            day: d.day,
            start_ms: start,
            end_ms: start + (24.0 + 6.0 * dice(d.n, 81)) as i64 * MINUTE,
            sets,
            note: String::new(),
            rehab: false,
            pain: None,
            heart: None,
        });
    }
    out
}
