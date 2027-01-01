// SPDX-License-Identifier: Apache-2.0
//! Early or late type, and a good time to go to bed.

use super::{need::Need, Night};
use crate::{
    stats::{clock_gap, clock_mean, mean, median},
    Figure, Missing,
};
use chrono::{Datelike as _, Days, NaiveDate, Weekday};
use paceborne_words::say;

/// When the body would like to sleep, from free days (Roenneberg and others 2003 and 2004).
#[derive(Clone, Debug, PartialEq)]
pub struct Chronotype {
    /// Middle of sleep on free days, less half of what was slept longer than usual to catch up, in
    /// minutes after midnight.
    pub middle: Figure,
    /// Hours between the middle of sleep on free and on working days ("social jet lag").
    pub jetlag_h: Option<f64>,
    pub word: &'static str,
}

const FREE: usize = 4;
const WORK: usize = 8;

/// `work` are the days on which the person has to get up for something. The last eight weeks count.
pub fn chronotype(nights: &[Night], work: &[Weekday], today: NaiveDate) -> Chronotype {
    let from = today - Days::new(56);
    let mine: Vec<&Night> = nights.iter().filter(|n| n.day > from && n.day <= today).collect();
    let (at_work, free): (Vec<&Night>, Vec<&Night>) = mine.iter().partition(|n| work.contains(&n.day.weekday()));
    let middle = |list: &[&Night]| clock_mean(&list.iter().map(|n| n.middle_clock()).collect::<Vec<_>>());
    let length = |list: &[&Night]| mean(&list.iter().map(|n| n.asleep()).collect::<Vec<_>>());
    let need_work = if work.is_empty() { 0 } else { WORK };
    let found = (free.len() >= FREE && at_work.len() >= need_work).then(|| middle(&free).zip(length(&free))).flatten();
    let Some((free_middle, free_length)) = found else {
        let why = say!(
            "{} free and {} working nights of the last eight weeks are known. {FREE} and {need_work} are needed.",
            free.len(),
            at_work.len()
        );
        let none = Figure::none("chronotype", "min", vec![Missing::new("Early or late type", why)]);
        return Chronotype { middle: none, jetlag_h: None, word: "" };
    };
    let jetlag_h = middle(&at_work).map(|w| (clock_gap(free_middle, w) / 60.0).abs());
    let days_free = 7.0 - work.len() as f64;
    let week = length(&at_work).map_or(free_length, |w| (w * work.len() as f64 + free_length * days_free) / 7.0);
    let corrected = (free_middle - ((free_length - week) / 2.0).max(0.0)).rem_euclid(1440.0);
    let word = match clock_gap(corrected, 0.0) / 60.0 {
        h if h < 2.5 => "Early",
        h if h < 3.5 => "Rather early",
        h if h < 4.75 => "In between",
        h if h < 5.75 => "Rather late",
        _ => "Late",
    };
    let origins = mine.iter().map(|n| n.sleep.origin.clone());
    Chronotype { middle: Figure::new("chronotype", corrected.round(), "min").estimate().from(origins), jetlag_h, word }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bedtime {
    /// Minutes after midnight when the light should go out.
    pub lights_out: f64,
    /// Begin to wind down, half an hour before.
    pub wind_down: f64,
    /// What would be needed for the whole sleep. Earlier than `lights_out` when that would be too
    /// big a step from the usual time.
    pub ideal: f64,
    pub reason: String,
}

/// Bedtime moves by at most this much from the usual one, in minutes, because the inner clock is slow.
const STEP: f64 = 30.0;

/// When to go to bed to get up at `wake` rested. `debt` adds up to half an hour.
pub fn bedtime(nights: &[Night], need: Need, debt: Option<f64>, wake: f64, today: NaiveDate) -> Bedtime {
    let from = today - Days::new(14);
    let mine: Vec<&Night> = nights.iter().filter(|n| n.day > from && n.day <= today).collect();
    // About a quarter of an hour is usual for falling asleep and short times awake.
    let extra: Vec<f64> = mine.iter().filter(|n| n.knows_waking()).map(|n| n.in_bed() - n.asleep()).collect();
    let extra = median(&extra).filter(|_| extra.len() >= 5).unwrap_or(15.0).clamp(5.0, 60.0);
    let more = debt.map_or(0.0, |d| (d / 7.0).clamp(0.0, 30.0));
    let ideal = (wake - need.minutes - extra - more).rem_euclid(1440.0);
    let usual = clock_mean(&mine.iter().map(|n| n.bed_clock()).collect::<Vec<_>>()).filter(|_| mine.len() >= 5);
    let (lights_out, held) = match usual {
        Some(u) if clock_gap(ideal, u) < -STEP => ((u - STEP).rem_euclid(1440.0), true),
        _ => (ideal, false),
    };
    let mut reason = say!(
        "{} of sleep, {} min to fall asleep and for waking in between",
        paceborne_core::units::duration(need.minutes * 60.0),
        extra.round()
    );
    if more >= 1.0 {
        reason.push_str(&say!(", {} min more to catch up", more.round()));
    }
    reason.push('.');
    if held {
        reason
            .push_str(&say!(" That would be much earlier than you are used to, so go there in steps of half an hour."));
    }
    Bedtime { lights_out, wind_down: (lights_out - 30.0).rem_euclid(1440.0), ideal, reason }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        history::tests::date,
        sleep::{nights, tests::*},
    };

    const WEEK: [Weekday; 5] = [Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri];

    /// Four weeks: up at 6:30 on working days, from 1:00 to 9:30 on free ones.
    fn worker() -> Vec<Night> {
        let list: Vec<_> = (0..28)
            .map(|i| date("2026-02-02") + Days::new(i))
            .map(|d| {
                let free = !WEEK.contains(&d.weekday());
                let (a, b) = if free { (60, 570) } else { (0, 390) };
                sleep(&d.to_string(), a, b, 10, "band")
            })
            .collect();
        nights(&list, &[]).0
    }

    #[test]
    fn finds_the_type_from_free_days() {
        let c = chronotype(&worker(), &WEEK, date("2026-03-01"));
        // Middle at 5:15 on free days. They are two hours longer, and 5/7 of that is catching up.
        let m = c.middle.value.unwrap();
        assert!((m - (315.0 - 120.0 * 5.0 / 7.0 / 2.0)).abs() < 4.0, "{m}");
        assert_eq!(c.word, "In between");
        assert!((c.jetlag_h.unwrap() - 2.0).abs() < 0.01);
        let few = chronotype(&worker()[..6], &WEEK, date("2026-02-07"));
        assert!(few.middle.value.is_none() && few.middle.missing[0].why.contains("4 and 8 are needed"));
    }

    #[test]
    fn bedtime_moves_in_small_steps() {
        let n = worker();
        let need = Need::new(Some(8.0), None);
        let b = bedtime(&n, need, Some(300.0), 390.0, date("2026-02-27"));
        assert!(clock_gap(b.ideal, 1320.0).abs() < 40.0, "{b:?}");
        assert!(clock_gap(b.lights_out, b.ideal) > 20.0 && b.reason.contains("steps of half an hour"), "{b:?}");
        let fresh = bedtime(&[], need, None, 420.0, date("2026-02-27"));
        assert_eq!((fresh.lights_out, fresh.wind_down), (1365.0, 1335.0));
        assert_eq!(fresh.reason, "8\u{a0}h 00\u{a0}min of sleep, 15 min to fall asleep and for waking in between.");
    }
}
