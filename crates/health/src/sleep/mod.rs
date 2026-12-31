// SPDX-License-Identifier: Apache-2.0
//! Nights and naps from the sleep records of all sources.

pub mod alarm;
pub mod month;
pub mod need;
pub mod phone;
pub mod regular;
pub mod rhythm;
pub mod score;
pub mod session;
pub mod snore;

use crate::{Sleep, Stage, StageKind};
use chrono::{Days, NaiveDate};
use paceborne_train::day_at;

/// Records of one source with less than this between them are one night, in minutes. Some sources
/// begin a new record when somebody gets up for a while.
const JOIN: i64 = 90;
/// A main sleep is at least this long, in minutes. Shorter ones are naps.
const NIGHT: f64 = 180.0;
/// Waking for less than this, in minutes, is not remembered by most people and is not counted.
const WAKING: f64 = 5.0;

/// The main sleep of a day. It belongs to the day on which the person got up.
#[derive(Clone, Debug, PartialEq)]
pub struct Night {
    pub day: NaiveDate,
    pub sleep: Sleep,
}

fn minutes(from: i64, to: i64) -> f64 {
    (to - from) as f64 / 60_000.0
}

/// A bedtime and a time to get up that somebody set, in minutes after midnight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Target {
    pub bed: Option<u32>,
    pub wake: Option<u32>,
}

impl Target {
    /// So far beside the target still counts, in minutes.
    pub const NEAR: f64 = 30.0;

    /// Whether a night kept to the times that are set. Nothing when none is set. Going to bed
    /// earlier counts too.
    pub fn is_kept(&self, night: &Night) -> Option<bool> {
        // How much later, from half a day early to half a day late.
        let late = |at: f64, target: u32| (at - f64::from(target) + 720.0).rem_euclid(1440.0) - 720.0;
        let bed = self.bed.map(|t| late(night.bed_clock(), t) <= Self::NEAR);
        let wake = self.wake.map(|t| late(night.wake_clock(), t).abs() <= Self::NEAR);
        match (bed, wake) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(true) && b.unwrap_or(true)),
        }
    }

    /// The seven days up to `last`, the oldest first, and whether each night kept to the times.
    /// Nothing for a day without a night.
    pub fn week(&self, nights: &[Night], last: NaiveDate) -> Vec<(NaiveDate, Option<bool>)> {
        let days = (0..7).rev().filter_map(|n| last.checked_sub_days(Days::new(n)));
        days.map(|day| (day, nights.iter().rev().find(|n| n.day == day).and_then(|n| self.is_kept(n)))).collect()
    }
}

impl Night {
    pub fn in_bed(&self) -> f64 {
        minutes(self.sleep.start_ms, self.sleep.end_ms)
    }

    pub fn asleep(&self) -> f64 {
        self.sleep.asleep()
    }

    /// The source tells sleep from lying awake.
    pub fn knows_waking(&self) -> bool {
        self.sleep.has_stages() || self.sleep.stages.iter().any(|s| s.kind == StageKind::Awake)
    }

    fn sleeping(&self) -> impl DoubleEndedIterator<Item = &Stage> {
        self.sleep.stages.iter().filter(|s| s.kind != StageKind::Awake)
    }

    /// Minutes until the first sleep, when the source knows it.
    pub fn latency(&self) -> Option<f64> {
        let first = self.sleep.stages.first()?;
        // A record that begins with sleep was begun by the sleep, and nobody knows when the light went out.
        (first.kind == StageKind::Awake)
            .then(|| self.sleeping().next())?
            .map(|s| minutes(self.sleep.start_ms, s.from_ms))
    }

    /// Stretches awake between the first and the last sleep, in minutes.
    fn awake_between(&self) -> Option<Vec<f64>> {
        let (from, to) = (self.sleeping().next()?.from_ms, self.sleeping().next_back()?.to_ms);
        let inside = |s: &&Stage| s.kind == StageKind::Awake && s.from_ms >= from && s.to_ms <= to;
        self.knows_waking()
            .then(|| self.sleep.stages.iter().filter(inside).map(|s| minutes(s.from_ms, s.to_ms)).collect())
    }

    /// Minutes awake after falling asleep and before the last waking.
    pub fn awake_after(&self) -> Option<f64> {
        Some(self.awake_between()?.iter().sum())
    }

    /// How often the person was awake for five minutes or more.
    pub fn wakings(&self) -> Option<u32> {
        Some(self.awake_between()?.iter().filter(|m| **m >= WAKING).count() as u32)
    }

    /// The share of the time in bed that was sleep, 0 to 1.
    pub fn efficiency(&self) -> Option<f64> {
        (self.knows_waking() && self.in_bed() > 0.0).then(|| (self.asleep() / self.in_bed()).clamp(0.0, 1.0))
    }

    /// The share of the sleep in one stage, 0 to 1.
    pub fn share(&self, kind: StageKind) -> Option<f64> {
        (self.sleep.has_stages() && self.asleep() > 0.0).then(|| self.sleep.minutes(kind) / self.asleep())
    }

    fn clock(&self, ms: i64) -> f64 {
        (ms as f64 / 60_000.0 + f64::from(self.sleep.offset_min)).rem_euclid(1440.0)
    }

    /// Minutes after midnight on the clock of the place.
    pub fn bed_clock(&self) -> f64 {
        self.clock(self.sleep.start_ms)
    }

    pub fn wake_clock(&self) -> f64 {
        self.clock(self.sleep.end_ms)
    }

    pub fn middle_clock(&self) -> f64 {
        self.clock(self.sleep.start_ms / 2 + self.sleep.end_ms / 2)
    }
}

/// Puts the stages in order, cuts them to the record and removes what overlaps. Nothing for records
/// that cannot be true.
fn clean(sleep: &Sleep) -> Option<Sleep> {
    if !(5.0..=1440.0).contains(&minutes(sleep.start_ms, sleep.end_ms)) {
        return None;
    }
    let mut out = sleep.clone();
    out.stages.sort_by_key(|s| s.from_ms);
    let mut at = sleep.start_ms;
    out.stages.retain_mut(|s| {
        s.from_ms = s.from_ms.max(at);
        s.to_ms = s.to_ms.min(sleep.end_ms);
        let ok = s.to_ms > s.from_ms;
        if ok {
            at = s.to_ms;
        }
        ok
    });
    Some(out)
}

/// Appends a later record. The time between them was spent awake.
fn join(a: &mut Sleep, b: Sleep) {
    let whole = |s: &Sleep| Stage { from_ms: s.start_ms, to_ms: s.end_ms, kind: StageKind::Asleep };
    if a.stages.is_empty() {
        a.stages.push(whole(a));
    }
    if b.start_ms > a.end_ms {
        a.stages.push(Stage { from_ms: a.end_ms, to_ms: b.start_ms, kind: StageKind::Awake });
    }
    a.stages.extend(if b.stages.is_empty() { vec![whole(&b)] } else { b.stages });
    a.end_ms = b.end_ms.max(a.end_ms);
    a.offset_min = b.offset_min;
}

/// The nights by day and the naps, oldest first. `order` names the origins from the most trusted
/// on; others follow, those that know stages and saw more sleep first.
pub fn nights(sleeps: &[Sleep], order: &[String]) -> (Vec<Night>, Vec<Sleep>) {
    let mut all: Vec<Sleep> = sleeps.iter().filter_map(clean).collect();
    all.sort_by(|a, b| (&a.origin, a.start_ms, a.end_ms).cmp(&(&b.origin, b.start_ms, b.end_ms)));
    let mut joined: Vec<Sleep> = Vec::new();
    for s in all {
        match joined.last_mut() {
            // The same time twice from one app: the later record adds nothing.
            Some(last) if last.origin == s.origin && s.end_ms <= last.end_ms => {}
            Some(last) if last.origin == s.origin && s.start_ms < last.end_ms => {
                if s.asleep() > last.asleep() {
                    *last = s;
                }
            }
            Some(last) if last.origin == s.origin && s.start_ms - last.end_ms <= JOIN * 60_000 => join(last, s),
            _ => joined.push(s),
        }
    }
    let rank = |s: &Sleep| order.iter().position(|o| *o == s.origin).unwrap_or(order.len());
    // The best record first; later ones that overlap with a chosen one are the same sleep again.
    joined.sort_by(|a, b| {
        let long = |s: &Sleep| s.asleep() >= NIGHT;
        // A phone beside the bed only guesses, so whatever was worn counts before it.
        let guess = |s: &Sleep| s.origin == phone::ORIGIN;
        (long(b), rank(a), b.has_stages(), guess(a))
            .cmp(&(long(a), rank(b), a.has_stages(), guess(b)))
            .then(b.asleep().total_cmp(&a.asleep()))
    });
    let mut chosen: Vec<Sleep> = Vec::new();
    for s in joined {
        if !chosen.iter().any(|c| c.start_ms < s.end_ms && s.start_ms < c.end_ms) {
            chosen.push(s);
        }
    }
    chosen.sort_by_key(|s| s.end_ms);
    let (mut nights, mut naps): (Vec<Night>, Vec<Sleep>) = (Vec::new(), Vec::new());
    for sleep in chosen {
        let day = day_at(sleep.end_ms, sleep.offset_min);
        match nights.last_mut() {
            _ if sleep.asleep() < NIGHT => naps.push(sleep),
            Some(last) if last.day == day => {
                if sleep.asleep() > last.asleep() {
                    naps.push(std::mem::replace(&mut last.sleep, sleep));
                } else {
                    naps.push(sleep);
                }
            }
            _ => nights.push(Night { day, sleep }),
        }
    }
    naps.sort_by_key(|s| s.end_ms);
    (nights, naps)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::history::tests::date;

    pub const MIN: i64 = 60_000;

    fn midnight(day: NaiveDate, offset_min: i32) -> i64 {
        day.and_time(chrono::NaiveTime::MIN).and_utc().timestamp_millis() - i64::from(offset_min) * MIN
    }

    /// A sleep that ends on `day`, with minutes from midnight of that day and cycles of stages.
    pub fn sleep(day: &str, from: i64, to: i64, awake: i64, origin: &str) -> Sleep {
        let zero = midnight(date(day), 60);
        let (start_ms, end_ms) = (zero + from * MIN, zero + to * MIN);
        let mut stages = Vec::new();
        let mut at = start_ms;
        let mut put = |length: i64, kind| {
            let to_ms = (at + length * MIN).min(end_ms);
            if to_ms > at {
                stages.push(Stage { from_ms: at, to_ms, kind });
            }
            at = to_ms;
        };
        put(12, StageKind::Awake);
        for i in 0..20 {
            put(45, StageKind::Light);
            put(if i < 2 { 30 } else { 8 }, StageKind::Deep);
            put(22, StageKind::Rem);
            if i == 1 {
                put(awake, StageKind::Awake);
            }
        }
        Sleep {
            record: format!("{origin}{start_ms}"),
            start_ms,
            end_ms,
            offset_min: 60,
            stages,
            origin: origin.into(),
            ..Sleep::default()
        }
    }

    /// `n` nights that end on days after `first`, with a small wave in their times.
    pub fn even(first: &str, n: u64) -> Vec<Sleep> {
        (0..n)
            .map(|i| {
                let shift = (i as f64 * 2.1).sin() * 12.0;
                let day = (date(first) + Days::new(i)).to_string();
                sleep(&day, -60 + shift as i64, 420 + shift as i64, 10, "band")
            })
            .collect()
    }

    #[test]
    fn reads_the_parts_of_a_night() {
        let (n, naps) = nights(&[sleep("2026-02-02", -60, 420, 20, "band")], &[]);
        assert!(naps.is_empty());
        let n = &n[0];
        assert_eq!((n.day, n.in_bed(), n.asleep()), (date("2026-02-02"), 480.0, 448.0));
        assert_eq!((n.latency(), n.awake_after(), n.wakings()), (Some(12.0), Some(20.0), Some(1)));
        assert_eq!((n.bed_clock(), n.wake_clock(), n.middle_clock()), (1380.0, 420.0, 180.0));
        assert!((n.efficiency().unwrap() - 448.0 / 480.0).abs() < 1e-9);
        assert!((0.1..0.3).contains(&n.share(StageKind::Rem).unwrap()));
    }

    #[test]
    fn a_night_in_two_records_is_one() {
        let mut second = sleep("2026-02-02", 200, 420, 0, "band");
        second.stages.clear();
        let (n, _) = nights(&[second, sleep("2026-02-02", -60, 160, 0, "band")], &[]);
        assert_eq!((n.len(), n[0].in_bed(), n[0].asleep()), (1, 480.0, 428.0));
        assert_eq!(n[0].awake_after(), Some(40.0));
    }

    #[test]
    fn several_sources_and_naps() {
        let band = sleep("2026-02-02", -60, 420, 20, "band");
        let mut phone = sleep("2026-02-02", -90, 450, 0, "phone");
        phone.stages.clear();
        let nap = sleep("2026-02-02", 800, 840, 0, "phone");
        let all = [phone, nap, band.clone(), band];
        let (n, naps) = nights(&all, &[]);
        assert_eq!((n.len(), n[0].sleep.origin.as_str(), naps.len()), (1, "band", 1));
        let (n, _) = nights(&all, &["phone".into()]);
        assert_eq!((n[0].sleep.origin.as_str(), n[0].efficiency(), n[0].latency()), ("phone", None, None));
    }

    #[test]
    fn a_night_keeps_to_the_times_that_are_set() {
        // In bed from 23:00 to 7:00.
        let (n, _) = nights(&[sleep("2026-02-02", -60, 420, 20, "band")], &[]);
        let kept = |bed: Option<u32>, wake: Option<u32>| Target { bed, wake }.is_kept(&n[0]);
        assert_eq!(kept(None, None), None);
        assert_eq!(kept(Some(22 * 60 + 40), Some(7 * 60 + 20)), Some(true));
        assert_eq!(kept(Some(22 * 60), None), Some(false));
        // Midnight lies between the two times.
        assert_eq!(kept(Some(15), None), Some(true));
        assert_eq!(kept(Some(23 * 60), Some(6 * 60)), Some(false));
    }

    #[test]
    fn a_week_of_kept_times_ends_with_the_day_asked_for() {
        let (n, _) =
            nights(&[sleep("2026-02-02", -60, 420, 20, "band"), sleep("2026-02-04", 60, 420, 20, "band")], &[]);
        let week = Target { bed: Some(23 * 60), wake: None }.week(&n, date("2026-02-04"));
        assert_eq!((week.len(), week[0].0, week[6]), (7, date("2026-01-29"), (date("2026-02-04"), Some(false))));
        assert_eq!((week[4].1, week[5].1), (Some(true), None));
    }

    #[test]
    fn nonsense_is_left_out() {
        let mut long = sleep("2026-02-02", -60, 420, 0, "x");
        long.end_ms += 3 * 1440 * MIN;
        let mut back = sleep("2026-02-03", -60, 420, 0, "x");
        std::mem::swap(&mut back.start_ms, &mut back.end_ms);
        assert_eq!(nights(&[long, back], &[]).0, []);
        let mut odd = sleep("2026-02-04", 0, 400, 0, "x");
        let first = odd.stages[1];
        odd.stages.push(first);
        odd.stages.push(Stage { from_ms: 0, to_ms: i64::MAX, kind: StageKind::Deep });
        let (n, _) = nights(&[odd], &[]);
        assert!(n[0].asleep() <= n[0].in_bed());
    }

    #[test]
    fn a_night_worker_sleeps_by_day() {
        let (n, naps) = nights(&[sleep("2026-02-02", 480, 900, 5, "b"), sleep("2026-02-02", 1100, 1130, 0, "b")], &[]);
        assert_eq!((n.len(), n[0].day, naps.len()), (1, date("2026-02-02"), 1));
    }
}
