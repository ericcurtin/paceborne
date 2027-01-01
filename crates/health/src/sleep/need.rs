// SPDX-License-Identifier: Apache-2.0
//! How much sleep somebody needs, and what is open from the last two weeks.

use super::Night;
use crate::{Figure, Missing, Sleep};
use chrono::{Days, NaiveDate};
use paceborne_words::say;
use serde::{Deserialize, Serialize};

/// Hours of sleep advised for an age (Hirshkowitz and others 2015).
pub fn advised(age: Option<f64>) -> (f64, f64) {
    match age {
        Some(a) if a < 6.0 => (10.0, 13.0),
        Some(a) if a < 14.0 => (9.0, 11.0),
        Some(a) if a < 18.0 => (8.0, 10.0),
        Some(a) if a >= 65.0 => (7.0, 8.0),
        _ => (7.0, 9.0),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Need {
    pub minutes: f64,
    /// Chosen by the person. Otherwise it is the middle of the advice for the age.
    pub own: bool,
}

impl Need {
    pub fn new(own_hours: Option<f64>, age: Option<f64>) -> Need {
        match own_hours.filter(|h| (4.0..=14.0).contains(h)) {
            Some(h) => Need { minutes: h * 60.0, own: true },
            None => {
                let (low, high) = advised(age);
                Need { minutes: (low + high) / 2.0 * 60.0, own: false }
            }
        }
    }
}

pub const DEBT_DAYS: u64 = 14;
const LEAST: usize = 10;
/// Nobody makes up more than this in one day, in minutes.
const MOST_BACK: f64 = 120.0;

/// Minutes of sleep that are open after the last 14 nights. Longer nights and naps pay back.
pub fn debt(nights: &[Night], naps: &[Sleep], need: Need, today: NaiveDate) -> Figure {
    let from = today - Days::new(DEBT_DAYS - 1);
    let mine: Vec<&Night> = nights.iter().filter(|n| (from..=today).contains(&n.day)).collect();
    if mine.len() < LEAST {
        let why = say!("{} of the last {DEBT_DAYS} nights are known, {LEAST} are needed.", mine.len());
        return Figure::none("sleep-debt", "min", vec![Missing::new("Sleep debt", why)]);
    }
    let mut open: f64 = 0.0;
    for night in &mine {
        let same_day = |s: &&Sleep| paceborne_train::day_at(s.end_ms, s.offset_min) == night.day;
        let slept = night.asleep() + naps.iter().filter(same_day).map(Sleep::asleep).sum::<f64>();
        open = (open + (need.minutes - slept).max(-MOST_BACK)).max(0.0);
    }
    let unknown = DEBT_DAYS as usize - mine.len();
    let gap = Missing::new("Nights", say!("{unknown} of {DEBT_DAYS} are not known and are left out."));
    Figure::new("sleep-debt", open.round(), "min")
        .estimate()
        .from(mine.iter().map(|n| n.sleep.origin.clone()))
        .but((unknown > 0).then_some(gap))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        history::tests::date,
        sleep::{nights, tests::*},
    };

    #[test]
    fn the_need_follows_age_or_choice() {
        assert_eq!(Need::new(None, None), Need { minutes: 480.0, own: false });
        assert_eq!(Need::new(None, Some(70.0)).minutes, 450.0);
        assert_eq!(Need::new(Some(7.0), Some(16.0)), Need { minutes: 420.0, own: true });
        assert!(!Need::new(Some(40.0), None).own);
    }

    #[test]
    fn short_nights_add_up_and_long_ones_pay_back() {
        let need = Need::new(Some(8.0), None);
        let today = date("2026-02-14");
        let mut list = even("2026-02-01", 14);
        let (n, naps) = nights(&list, &[]);
        let normal = debt(&n, &naps, need, today).value.unwrap();
        // Each night is about 7 h 38 min.
        assert!((200.0..420.0).contains(&normal), "{normal}");
        list.push(sleep("2026-02-14", 900, 990, 0, "band"));
        let (n, naps) = nights(&list, &[]);
        assert!(debt(&n, &naps, need, today).value.unwrap() < normal);
        list.truncate(9);
        let (n, naps) = nights(&list, &[]);
        let d = debt(&n, &naps, need, today);
        assert!(d.value.is_none() && d.missing[0].why.starts_with("9 of the last 14"));
    }
}
