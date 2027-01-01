// SPDX-License-Identifier: Apache-2.0
//! How alike the times of sleep are from day to day.

use super::Night;
use crate::{
    stats::{clock_gap, clock_mean, median},
    Figure, Missing, Sleep, StageKind,
};
use chrono::{Days, NaiveDate};
use paceborne_words::{meant, say};

const DAY: i64 = 86_400_000;
const STEP: i64 = 5 * 60_000;
/// Days in a row that must be known at least, one pair less than that is compared.
const LEAST: usize = 7;

/// The sleep regularity index of Phillips and others 2017: how often somebody is in the same state,
/// asleep or awake, at two times that are 24 hours apart. 100 is always, 0 is by chance.
pub fn index(nights: &[Night], naps: &[Sleep], today: NaiveDate, days: u64) -> Figure {
    let from = today - Days::new(days.max(LEAST as u64) - 1);
    let mine: Vec<&Night> = nights.iter().filter(|n| (from..=today).contains(&n.day)).collect();
    let mut all: Vec<(i64, i64)> = Vec::new();
    for s in mine.iter().map(|n| &n.sleep).chain(naps) {
        let asleep = s.stages.iter().filter(|p| p.kind != StageKind::Awake).map(|p| (p.from_ms, p.to_ms));
        if s.stages.is_empty() {
            all.push((s.start_ms, s.end_ms));
        } else {
            all.extend(asleep);
        }
    }
    all.sort_unstable();
    let asleep = |ms: i64| {
        let i = all.partition_point(|p| p.0 <= ms);
        i > 0 && all[i - 1].1 > ms
    };
    let (mut same, mut count, mut pairs) = (0u32, 0u32, 0usize);
    for pair in mine.windows(2) {
        // Without the night between, the day in between is not known.
        if pair[1].day - pair[0].day != chrono::TimeDelta::days(1) {
            continue;
        }
        pairs += 1;
        // The 24 hours that end when the later night ends.
        let end = pair[1].sleep.end_ms;
        let mut at = end - DAY;
        while at < end {
            same += u32::from(asleep(at) == asleep(at - DAY));
            count += 1;
            at += STEP;
        }
    }
    if pairs + 1 < LEAST {
        let why = say!("{pairs} pairs of nights in a row are known, {} are needed.", LEAST - 1);
        return Figure::none("sleep-regularity", "", vec![Missing::new("Regularity", why)]);
    }
    let value = 200.0 * f64::from(same) / f64::from(count) - 100.0;
    Figure::new("sleep-regularity", value.round(), "").estimate().from(mine.iter().map(|n| n.sleep.origin.clone()))
}

/// Plain words for the index. The limits are the lower quarter, the middle and the upper quarter of
/// about 61 000 adults (Windred and others 2024).
pub fn index_word(value: f64) -> &'static str {
    match value {
        v if v < 74.0 => "Changing",
        v if v < 81.0 => "Somewhat even",
        v if v < 86.0 => meant("Even (regular)"),
        _ => "Very even",
    }
}

/// How far a night is from the usual time of the nights before it, in minutes: the middle of the
/// gaps of going to bed and getting up. Nothing with less than five nights in two weeks.
pub fn off_usual(nights: &[Night], night: &Night) -> Option<f64> {
    let from = night.day - Days::new(14);
    let before: Vec<&Night> = nights.iter().filter(|n| (from..night.day).contains(&n.day)).collect();
    if before.len() < 5 {
        return None;
    }
    let gap = |clock: fn(&Night) -> f64| {
        let times: Vec<f64> = before.iter().map(|n| clock(n)).collect();
        Some(clock_gap(clock(night), clock_mean(&times)?).abs())
    };
    Some((gap(Night::bed_clock)? + gap(Night::wake_clock)?) / 2.0)
}

/// The middle distance from the usual middle of sleep, in minutes, for a line such as "within 25
/// minutes".
pub fn spread_of_times(nights: &[Night]) -> Option<f64> {
    let times: Vec<f64> = nights.iter().map(Night::middle_clock).collect();
    if times.len() < 5 {
        return None;
    }
    let mean = clock_mean(&times)?;
    median(&times.iter().map(|t| clock_gap(*t, mean).abs()).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        history::tests::date,
        sleep::{nights, tests::*},
    };

    #[test]
    fn even_nights_give_a_high_index() {
        let (n, naps) = nights(&even("2026-02-01", 14), &[]);
        let same = index(&n, &naps, date("2026-02-14"), 14).value.unwrap();
        assert!(same > 85.0, "{same}");
        let moving: Vec<_> = (0..14)
            .map(|i| {
                let shift = if i % 2 == 0 { 0 } else { 180 };
                let day = (date("2026-02-01") + Days::new(i)).to_string();
                sleep(&day, -60 + shift, 420 + shift, 10, "band")
            })
            .collect();
        let (n, naps) = nights(&moving, &[]);
        let uneven = index(&n, &naps, date("2026-02-14"), 14).value.unwrap();
        // Six of 24 hours differ from day to day: 200 x 0.75 - 100 = 50, less a little for waking.
        assert!((40.0..55.0).contains(&uneven), "{uneven}");
        assert_eq!((index_word(same), index_word(uneven)), ("Very even", "Changing"));
    }

    #[test]
    fn gaps_are_not_guessed() {
        let mut list = even("2026-02-01", 14);
        list.retain(|s| !["2026-02-04", "2026-02-07", "2026-02-10"].iter().any(|d| s.record == sleep_id(&list_of(d))));
        fn list_of(d: &str) -> Sleep {
            let i = (date(d) - date("2026-02-01")).num_days() as u64;
            even("2026-02-01", 14).swap_remove(i as usize)
        }
        fn sleep_id(s: &Sleep) -> String {
            s.record.clone()
        }
        let (n, naps) = nights(&list, &[]);
        assert_eq!(n.len(), 11);
        assert!(index(&n, &naps, date("2026-02-14"), 14).value.is_some());
        let (n, naps) = nights(&list[..6], &[]);
        let f = index(&n, &naps, date("2026-02-14"), 14);
        assert!(f.value.is_none() && f.missing.len() == 1);
    }

    #[test]
    fn sees_a_late_night() {
        let mut list = even("2026-02-01", 10);
        list.push(sleep("2026-02-11", 60, 540, 10, "band"));
        let (n, _) = nights(&list, &[]);
        let off = off_usual(&n, &n[10]).unwrap();
        assert!((110.0..130.0).contains(&off), "{off}");
        assert!(off_usual(&n, &n[3]).is_none());
        assert!(spread_of_times(&n).unwrap() < 20.0);
    }
}
