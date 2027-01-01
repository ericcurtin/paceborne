// SPDX-License-Identifier: Apache-2.0
//! Sums by week, month and year, streaks, the training log and goals.

use crate::day_of;
use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use paceborne_core::{sport::Sport, track::Activity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What the log needs to know about an activity.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub day: NaiveDate,
    pub sport: Sport,
    pub meters: f64,
    pub moving_s: f64,
    pub ascent: f64,
    pub kcal: f64,
    /// The effort score, when there is one.
    pub effort: Option<f64>,
    /// Minutes that count for the weekly advice, vigorous ones twice.
    pub intensity: f64,
    /// The average and the highest heart rate.
    #[serde(default)]
    pub heart: Option<(f64, f64)>,
}

impl Entry {
    pub fn of(a: &Activity, effort: Option<f64>, intensity: f64) -> Entry {
        Entry {
            id: a.id.clone(),
            day: day_of(a),
            sport: a.sport,
            meters: a.summary.meters,
            moving_s: a.summary.moving_s,
            ascent: a.summary.ascent.unwrap_or(0.0),
            kcal: a.summary.kcal.unwrap_or(0.0),
            effort,
            intensity,
            heart: a.summary.avg_heart.zip(a.summary.max_heart),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub count: u32,
    pub meters: f64,
    pub moving_s: f64,
    pub ascent: f64,
    pub kcal: f64,
    pub effort: f64,
    pub intensity: f64,
    /// Days with at least one activity.
    pub days: u32,
}

pub fn sum<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Totals {
    let mut t = Totals::default();
    let mut days = std::collections::BTreeSet::new();
    for e in entries {
        t.count += 1;
        t.meters += e.meters;
        t.moving_s += e.moving_s;
        t.ascent += e.ascent;
        t.kcal += e.kcal;
        t.effort += e.effort.unwrap_or(0.0);
        t.intensity += e.intensity;
        days.insert(e.day);
    }
    t.days = days.len() as u32;
    t
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Period {
    Week,
    Month,
    Year,
}

impl Period {
    /// The first day of the period that holds `day`.
    pub fn start(self, day: NaiveDate, week: Weekday) -> NaiveDate {
        match self {
            Period::Week => day - Days::new(u64::from(day.weekday().days_since(week))),
            Period::Month => day.with_day(1).unwrap_or(day),
            Period::Year => day.with_day(1).and_then(|d| d.with_month(1)).unwrap_or(day),
        }
    }

    /// The first day of the next period, from the first day of this one.
    pub fn next(self, start: NaiveDate) -> NaiveDate {
        match self {
            Period::Week => start + Days::new(7),
            Period::Month => start + Months::new(1),
            Period::Year => start + Months::new(12),
        }
    }
}

/// One entry for every period from the first activity to `today`, empty ones included.
pub fn by_period(entries: &[Entry], period: Period, week: Weekday, today: NaiveDate) -> Vec<(NaiveDate, Totals)> {
    let mut lists: BTreeMap<NaiveDate, Vec<&Entry>> = BTreeMap::new();
    for e in entries.iter().filter(|e| e.day <= today) {
        lists.entry(period.start(e.day, week)).or_default().push(e);
    }
    let Some(mut at) = lists.keys().next().copied() else { return Vec::new() };
    let mut out = Vec::new();
    while at <= today {
        out.push((at, sum(lists.remove(&at).unwrap_or_default())));
        at = period.next(at);
    }
    out
}

/// Seven days with the numbers of their entries, for a page like a calendar.
#[derive(Clone, Debug, PartialEq)]
pub struct Week {
    pub start: NaiveDate,
    pub days: [Vec<usize>; 7],
    pub totals: Totals,
}

/// The weeks from `from` to `to`, the newest first.
pub fn log(entries: &[Entry], from: NaiveDate, to: NaiveDate, week: Weekday) -> Vec<Week> {
    let mut out = Vec::new();
    let mut at = Period::Week.start(from, week);
    while at <= to {
        let mut days: [Vec<usize>; 7] = Default::default();
        for (i, e) in entries.iter().enumerate() {
            let n = (e.day - at).num_days();
            if (0..7).contains(&n) {
                days[n as usize].push(i);
            }
        }
        let totals = sum(days.iter().flatten().map(|i| &entries[*i]));
        out.push(Week { start: at, days, totals });
        at = at + Days::new(7);
    }
    out.reverse();
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Streak {
    pub now: u32,
    pub longest: u32,
    /// The current week or day still needs something, or the streak ends.
    pub open: bool,
}

/// Counts periods in a row. `free` periods without anything in a row of twelve do not break it, but
/// do not count either.
fn streak(done: &[bool], free: usize) -> Streak {
    let (mut now, mut longest) = (0, 0);
    let mut missed: Vec<usize> = Vec::new();
    for (i, ok) in done.iter().enumerate() {
        if *ok {
            now += 1;
            longest = longest.max(now);
        } else if i + 1 == done.len() {
            // The last one is not over yet.
        } else if now > 0 {
            missed.retain(|m| i - m < 12);
            missed.push(i);
            if missed.len() > free {
                now = 0;
                missed.clear();
            }
        }
    }
    Streak { now, longest, open: done.last().is_some_and(|d| !d) }
}

/// Weeks in a row with at least one activity of a minute. One week of rest in twelve is free.
pub fn week_streak(entries: &[Entry], week: Weekday, today: NaiveDate) -> Streak {
    let real: Vec<Entry> = entries.iter().filter(|e| e.moving_s >= 60.0).cloned().collect();
    let weeks: Vec<bool> = by_period(&real, Period::Week, week, today).iter().map(|(_, t)| t.count > 0).collect();
    streak(&weeks, 1)
}

/// Days in a row on which a goal was reached. Two of twelve days may be free.
pub fn day_streak(reached: &[(NaiveDate, bool)], today: NaiveDate, days_off: bool) -> Streak {
    let map: BTreeMap<NaiveDate, bool> = reached.iter().copied().filter(|(d, _)| *d <= today).collect();
    let Some(first) = map.keys().next().copied() else { return Streak::default() };
    let first = first.max(today - Days::new(3660));
    let days: Vec<bool> =
        first.iter_days().take_while(|d| *d <= today).map(|d| map.get(&d).copied().unwrap_or(false)).collect();
    streak(&days, if days_off { 2 } else { 0 })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Measure {
    Meters,
    Seconds,
    Ascent,
    Count,
    Days,
    Effort,
    Intensity,
    Kcal,
}

impl Measure {
    pub fn of(self, t: &Totals) -> f64 {
        match self {
            Measure::Meters => t.meters,
            Measure::Seconds => t.moving_s,
            Measure::Ascent => t.ascent,
            Measure::Count => f64::from(t.count),
            Measure::Days => f64::from(t.days),
            Measure::Effort => t.effort,
            Measure::Intensity => t.intensity,
            Measure::Kcal => t.kcal,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub measure: Measure,
    pub target: f64,
    pub period: Period,
    /// Empty for all sports.
    #[serde(default)]
    pub sports: Vec<Sport>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub done: f64,
    pub target: f64,
    /// What an even pace would have brought by the end of today.
    pub even: f64,
    /// Days left, today included.
    pub days_left: u32,
    /// What each of these days needs.
    pub per_day: f64,
    /// Where the period ends when it goes on like this.
    pub heading_for: f64,
}

impl Progress {
    pub fn is_reached(&self) -> bool {
        self.done >= self.target
    }

    pub fn is_on_track(&self) -> bool {
        // Half a day of leeway, because the day is not over.
        self.done >= self.even * 0.95 || self.is_reached()
    }
}

impl Goal {
    pub fn fits(&self, sport: Sport) -> bool {
        self.sports.is_empty() || self.sports.contains(&sport)
    }

    pub fn progress(&self, entries: &[Entry], week: Weekday, today: NaiveDate) -> Progress {
        let start = self.period.start(today, week);
        let end = self.period.next(start);
        let mine = entries.iter().filter(|e| (start..=today).contains(&e.day) && self.fits(e.sport));
        let done = self.measure.of(&sum(mine));
        let all = (end - start).num_days().max(1) as f64;
        let gone = ((today - start).num_days() + 1) as f64;
        let days_left = (end - today).num_days().max(1) as u32;
        Progress {
            done,
            target: self.target,
            even: self.target * gone / all,
            days_left,
            per_day: (self.target - done).max(0.0) / f64::from(days_left),
            heading_for: done / gone * all,
        }
    }

    /// How many of the last full periods reached the goal: reached and all.
    pub fn history(&self, entries: &[Entry], week: Weekday, today: NaiveDate) -> Vec<(NaiveDate, bool)> {
        let mine: Vec<Entry> = entries.iter().filter(|e| self.fits(e.sport)).cloned().collect();
        let all = by_period(&mine, self.period, week, today);
        all.iter().map(|(start, t)| (*start, self.measure.of(t) >= self.target)).collect()
    }
}

/// A goal a little above what the last four weeks brought, or nothing without them.
pub fn suggest(entries: &[Entry], measure: Measure, week: Weekday, today: NaiveDate) -> Option<f64> {
    let this = Period::Week.start(today, week);
    let recent = entries.iter().filter(|e| (this - Days::new(28)..this).contains(&e.day));
    let mean = measure.of(&sum(recent)) / 4.0;
    let step = match measure {
        Measure::Meters => 1000.0,
        Measure::Seconds => 900.0,
        Measure::Ascent => 50.0,
        Measure::Count | Measure::Days => 1.0,
        Measure::Effort | Measure::Intensity => 10.0,
        Measure::Kcal => 100.0,
    };
    (mean > 0.0).then(|| (mean * 1.05 / step).ceil() * step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::day;

    fn entry(on: &str, km: f64) -> Entry {
        Entry { id: on.into(), day: day(on), meters: km * 1000.0, moving_s: km * 360.0, ..Entry::default() }
    }

    #[test]
    fn sums_every_period() {
        let list =
            [entry("2025-12-30", 5.0), entry("2026-01-01", 10.0), entry("2026-01-01", 2.0), entry("2026-01-20", 7.0)];
        let today = day("2026-01-21");
        let weeks = by_period(&list, Period::Week, Weekday::Mon, today);
        assert_eq!(weeks.iter().map(|w| w.1.meters / 1000.0).collect::<Vec<_>>(), [17.0, 0.0, 0.0, 7.0]);
        assert_eq!((weeks[0].0, weeks[0].1.count, weeks[0].1.days), (day("2025-12-29"), 3, 2));
        assert_eq!(by_period(&list, Period::Month, Weekday::Mon, today).len(), 2);
        assert_eq!(by_period(&list, Period::Year, Weekday::Mon, today)[1].1.meters, 19_000.0);
        assert_eq!(by_period(&list, Period::Week, Weekday::Sun, today)[0].0, day("2025-12-28"));
        assert!(by_period(&[], Period::Week, Weekday::Mon, today).is_empty());
        let log = log(&list, day("2025-12-31"), today, Weekday::Mon);
        assert_eq!((log.len(), &log[3].days[3], log[0].totals.count), (4, &vec![1, 2], 1));
    }

    #[test]
    fn counts_weeks_in_a_row() {
        let on = |days: &[&str]| days.iter().map(|d| entry(d, 5.0)).collect::<Vec<_>>();
        let s = |list: &[Entry], today| week_streak(list, Weekday::Mon, day(today));
        let list = on(&["2026-01-05", "2026-01-12", "2026-01-19"]);
        assert_eq!(s(&list, "2026-01-20"), Streak { now: 3, longest: 3, open: false });
        assert_eq!(s(&list, "2026-01-27"), Streak { now: 3, longest: 3, open: true });
        assert_eq!(s(&list, "2026-02-03"), Streak { now: 3, longest: 3, open: true }, "one free week");
        assert_eq!(s(&list, "2026-02-10").now, 0);
        assert_eq!(s(&[], "2026-02-10"), Streak::default());
    }

    #[test]
    fn counts_days_in_a_row() {
        let days: Vec<_> = (1..=9).map(|i| (day(&format!("2026-01-0{i}")), i != 5)).collect();
        assert_eq!(day_streak(&days, day("2026-01-09"), false).now, 4);
        assert_eq!(day_streak(&days, day("2026-01-09"), true).now, 8);
    }

    #[test]
    fn goals_know_the_way_left() {
        let goal = Goal { measure: Measure::Meters, target: 70_000.0, period: Period::Week, sports: vec![Sport::Run] };
        let mut list = vec![entry("2026-01-05", 20.0), entry("2026-01-06", 10.0)];
        list.push(Entry { sport: Sport::Ride, ..entry("2026-01-06", 40.0) });
        let p = goal.progress(&list, Weekday::Mon, day("2026-01-07"));
        assert_eq!((p.done, p.even, p.days_left, p.per_day), (30_000.0, 30_000.0, 5, 8000.0));
        assert!(p.is_on_track() && !p.is_reached() && (p.heading_for - 70_000.0).abs() < 1.0);
        assert!(!goal.progress(&list, Weekday::Mon, day("2026-01-10")).is_on_track());
        let last = goal.progress(&list, Weekday::Mon, day("2026-01-11"));
        assert_eq!((last.days_left, last.per_day), (1, 40_000.0));
        assert_eq!(goal.history(&list, Weekday::Mon, day("2026-01-12")).len(), 2);
    }

    #[test]
    fn suggests_a_little_more() {
        let list: Vec<_> = ["2025-12-10", "2025-12-17", "2025-12-24", "2025-12-31"].map(|d| entry(d, 20.0)).into();
        assert_eq!(suggest(&list, Measure::Meters, Weekday::Mon, day("2026-01-07")), Some(21_000.0));
        assert_eq!(suggest(&[], Measure::Meters, Weekday::Mon, day("2026-01-07")), None);
    }
}
