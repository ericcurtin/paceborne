// SPDX-License-Identifier: Apache-2.0
//! Minutes that count for health, hours with movement and a step goal that fits the person.

use crate::{merge, stats::quantile, Figure, Kind, Missing, Numbers, Reading};
use chrono::{Days, NaiveDate};
use paceborne_train::{
    totals::{day_streak, Streak},
    zones::{intensity_of_heart, Intensity, IntensityMinutes},
    Athlete,
};
use paceborne_words::say;
use serde::Serialize;

const MIN: i64 = 60_000;

/// A recorded or imported exercise with the minutes that crates/train found in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Exercise {
    pub from_ms: i64,
    pub to_ms: i64,
    pub minutes: IntensityMinutes,
    pub origin: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Active {
    /// Moderate minutes once and vigorous ones twice.
    pub figure: Figure,
    pub minutes: IntensityMinutes,
    /// How many of these came from exercises, from the heart rate of the day, and from steps alone.
    pub from_exercise: f64,
    pub from_heart: f64,
    pub from_steps: f64,
}

/// Steps in every minute of the day, from the best source of each quarter of an hour. Records
/// longer than a quarter of an hour say nothing about how fast somebody walked.
pub(crate) fn cadence(readings: &[Reading], from_ms: i64, to_ms: i64, order: &[String]) -> Vec<f64> {
    let mut out = vec![0.0; ((to_ms - from_ms) / MIN).clamp(0, 3000) as usize];
    let slots = merge::slots(readings, Kind::Steps, from_ms, to_ms, order);
    for r in readings.iter().filter(|r| r.kind == Kind::Steps && r.end_ms - r.start_ms <= merge::SLOT) {
        if r.end_ms <= from_ms || r.start_ms >= to_ms || !r.kind.is_possible(r.value) {
            continue;
        }
        let length = (r.end_ms - r.start_ms).max(MIN) as f64 / MIN as f64;
        let first = (r.start_ms - from_ms).div_euclid(MIN);
        for m in first..first + length.ceil() as i64 {
            let at = from_ms + m * MIN;
            let best = slots.partition_point(|s| s.start_ms <= at).checked_sub(1).map(|i| &slots[i]);
            let mine = best.is_some_and(|s| s.origin == r.origin && at < s.start_ms + merge::SLOT);
            if let Some(cell) = out.get_mut(m.max(0) as usize).filter(|_| mine && m >= 0) {
                *cell += r.value / length.ceil();
            }
        }
    }
    out
}

/// Tudor-Locke and others 2018: 100 steps a minute are moderate, 130 are vigorous walking.
fn intensity_of_cadence(steps: f64) -> Intensity {
    match steps {
        s if s >= 130.0 => Intensity::Vigorous,
        s if s >= 100.0 => Intensity::Moderate,
        _ => Intensity::Light,
    }
}

/// The active minutes of one day. Outside of exercises, a raised heart rate counts only together
/// with steps, because it also rises with coffee, heat and worry.
pub fn active(
    athlete: &Athlete,
    readings: &[Reading],
    exercises: &[Exercise],
    from_ms: i64,
    to_ms: i64,
    order: &[String],
) -> Active {
    let mut out = Active {
        figure: Figure::new("active-minutes", 0.0, "min").estimate(),
        minutes: IntensityMinutes::default(),
        from_exercise: 0.0,
        from_heart: 0.0,
        from_steps: 0.0,
    };
    let mut origins: Vec<String> = Vec::new();
    // The same run from two apps counts once: the first one that overlaps by half or more.
    let mut kept: Vec<&Exercise> = Vec::new();
    for e in exercises.iter().filter(|e| e.from_ms >= from_ms && e.from_ms < to_ms && e.to_ms > e.from_ms) {
        let same = |k: &&Exercise| {
            let both = k.to_ms.min(e.to_ms) - k.from_ms.max(e.from_ms);
            both * 2 > (e.to_ms - e.from_ms).min(k.to_ms - k.from_ms)
        };
        if !kept.iter().any(same) {
            out.from_exercise += e.minutes.total();
            out.minutes.add(e.minutes);
            origins.push(e.origin.clone());
            kept.push(e);
        }
    }
    let steps = cadence(readings, from_ms, to_ms, order);
    let mut heart: Vec<Option<(f64, &str)>> = vec![None; steps.len()];
    for r in readings.iter().filter(|r| r.kind == Kind::Heart && r.kind.is_possible(r.value)) {
        let m = (r.start_ms - from_ms).div_euclid(MIN);
        if let Some(cell) = usize::try_from(m).ok().and_then(|m| heart.get_mut(m)) {
            cell.get_or_insert((r.value, &r.origin));
        }
    }
    for (m, count) in steps.iter().enumerate() {
        let at = from_ms + m as i64 * MIN;
        if kept.iter().any(|e| e.from_ms <= at && at < e.to_ms) {
            continue;
        }
        let near = &steps[m.saturating_sub(2)..(m + 3).min(steps.len())];
        let walking = near.iter().sum::<f64>() / near.len() as f64 >= 20.0;
        let by_heart = heart[m].filter(|_| walking).and_then(|(h, o)| Some((intensity_of_heart(athlete, h)?, o)));
        let (found, origin) = match by_heart {
            // A brisk walk is moderate, also for a fit heart that stays calm.
            Some((Intensity::Light, _)) if *count >= 100.0 => (Intensity::Moderate, None),
            Some((i, o)) => (i, Some(o)),
            None => (intensity_of_cadence(*count), None),
        };
        let mut minutes = IntensityMinutes { without_heart: by_heart.is_none(), ..IntensityMinutes::default() };
        match found {
            Intensity::Light => continue,
            Intensity::Moderate => minutes.moderate = 1.0,
            Intensity::Vigorous => minutes.vigorous = 1.0,
        }
        out.minutes.add(minutes);
        if let Some(o) = origin {
            out.from_heart += minutes.total();
            origins.push(o.to_string());
        } else {
            out.from_steps += minutes.total();
        }
    }
    if out.from_steps > 0.0 {
        origins.extend(merge::total(&merge::slots(readings, Kind::Steps, from_ms, to_ms, order)).1);
    }
    let mut missing = Vec::new();
    if heart.iter().all(Option::is_none) {
        missing.push(Missing::new("Heart rate", "there is none for this day, so steps and the kind of sport decide."));
    } else if athlete.max_heart().is_none() {
        missing.push(Missing::new("Maximum heart rate", "enter your year of birth or your maximum."));
    }
    let walked = readings.iter().filter(|r| r.kind == Kind::Steps && r.end_ms > from_ms && r.start_ms < to_ms);
    let (blocks, all) = walked.fold((0, 0), |(b, n), r| (b + usize::from(r.end_ms - r.start_ms > merge::SLOT), n + 1));
    if blocks > 0 && blocks * 2 > all {
        missing.push(Missing::new(
            "Steps by the minute",
            "they came in long blocks, so nobody knows how fast you walked.",
        ));
    }
    let nothing = heart.iter().all(Option::is_none) && all == 0 && kept.is_empty();
    out.figure.value = (!nothing).then(|| out.minutes.total().round());
    if nothing {
        missing = vec![Missing::new("Active minutes", "no steps, heart rate or exercise are known for this day.")];
    }
    out.figure = out.figure.from(origins).but(missing);
    out
}

/// Steps in an hour that count as having moved: about two and a half minutes of walking.
pub const HOUR_STEPS: f64 = 250.0;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Hours {
    /// For each hour from `first` on.
    pub moved: Vec<bool>,
    pub first: u32,
    pub count: u32,
    /// Hours of the window that have begun.
    pub of: u32,
}

impl Hours {
    /// Hours without enough steps, and the longest run of them. With `running` the last hour that
    /// has begun is not over and does not count.
    pub fn still(&self, running: bool) -> (u32, u32) {
        let (mut all, mut run, mut longest) = (0, 0, 0);
        for moved in self.moved.iter().take((self.of as usize).saturating_sub(usize::from(running))) {
            run = if *moved { 0 } else { run + 1 };
            all += u32::from(!moved);
            longest = longest.max(run);
        }
        (all, longest)
    }
}

/// `steps` holds 24 hours as in `Day::hours`. The window runs from `first` up to `end`. `now` is the
/// present hour for today, or nothing for a day that is over.
pub fn hours(steps: &[f64], first: u32, end: u32, now: Option<u32>) -> Hours {
    let end = end.min(24);
    let moved: Vec<bool> = (first..end).map(|h| steps.get(h as usize).is_some_and(|s| *s >= HOUR_STEPS)).collect();
    let of = now.map_or(end, |n| (n + 1).clamp(first, end)).saturating_sub(first);
    Hours { count: moved.iter().filter(|m| **m).count() as u32, moved, first, of }
}

/// Whether to say something: the hour is nearly over, the window is open and there was no walk.
pub fn needs_a_walk(steps: &[f64], first: u32, end: u32, hour: u32, minute: u32) -> Option<u32> {
    let done = steps.get(hour as usize).copied().unwrap_or(0.0);
    let open = (first..end).contains(&hour) && (50..56).contains(&minute) && done < HOUR_STEPS;
    open.then(|| (HOUR_STEPS - done).ceil() as u32)
}

/// A goal for the next days: the number of steps that was reached on four of the last nine days, so
/// six in ten days were below it (Adams and others 2013).
pub fn step_goal(steps: &Numbers, today: NaiveDate) -> Figure {
    let recent: Vec<f64> = steps.range(today - Days::new(9)..today).map(|(_, v)| *v).collect();
    if recent.len() < 5 {
        let why = say!("{} of 5 days with steps are there.", recent.len());
        return Figure::none("step-goal", "steps", vec![Missing::new("Step goal", why)]);
    }
    let goal = quantile(&recent, 0.6).unwrap_or_default();
    // Above this the gain for health is small (Paluch and others 2022), so nobody is pushed further.
    let goal = (goal / 250.0).round() * 250.0;
    Figure::new("step-goal", goal.clamp(2000.0, 12_000.0), "steps").estimate()
}

/// Days in a row on which a value reached its goal. Two of twelve days may be free.
pub fn streak(days: &Numbers, goal: f64, today: NaiveDate) -> Streak {
    let reached: Vec<(NaiveDate, bool)> = days.iter().map(|(d, v)| (*d, *v >= goal)).collect();
    day_streak(&reached, today, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::tests::{date, reading};

    const HOUR: i64 = 60 * MIN;

    fn athlete() -> Athlete {
        Athlete { age: Some(40.0), rest_heart: Some(60.0), ..Athlete::default() }
    }

    fn minutes(kind: Kind, from: i64, n: i64, value: f64, origin: &str) -> Vec<Reading> {
        (0..n).map(|i| reading(kind, from + i * MIN, from + (i + 1) * MIN, value, origin)).collect()
    }

    fn day(readings: &[Reading], exercises: &[Exercise]) -> Active {
        active(&athlete(), readings, exercises, 0, 24 * HOUR, &[])
    }

    #[test]
    fn a_brisk_walk_counts_and_worry_does_not() {
        let mut all = minutes(Kind::Heart, 9 * HOUR, 30, 115.0, "band");
        all.extend(minutes(Kind::Steps, 9 * HOUR, 30, 110.0, "band"));
        // The heart is fast at the desk.
        all.extend(minutes(Kind::Heart, 14 * HOUR, 60, 125.0, "band"));
        let a = day(&all, &[]);
        assert_eq!((a.figure.value, a.from_heart, a.from_steps), (Some(30.0), 30.0, 0.0));
        assert_eq!(a.figure.origins, ["band"]);
        let mut calm = minutes(Kind::Heart, 9 * HOUR, 30, 85.0, "band");
        calm.extend(minutes(Kind::Steps, 9 * HOUR, 30, 110.0, "band"));
        assert_eq!(day(&calm, &[]).minutes.moderate, 30.0);
    }

    #[test]
    fn without_a_heart_rate_the_steps_decide() {
        let mut all = minutes(Kind::Steps, 9 * HOUR, 20, 105.0, "phone");
        all.extend(minutes(Kind::Steps, 10 * HOUR, 20, 70.0, "phone"));
        all.extend(minutes(Kind::Steps, 11 * HOUR, 10, 160.0, "phone"));
        let a = day(&all, &[]);
        assert_eq!((a.minutes.moderate, a.minutes.vigorous, a.figure.value), (20.0, 10.0, Some(40.0)));
        assert!(a.minutes.without_heart && a.figure.missing[0].what == "Heart rate");
        let long = [reading(Kind::Steps, 9 * HOUR, 10 * HOUR, 7000.0, "app")];
        assert_eq!(day(&long, &[]).figure.value, Some(0.0));
        assert_eq!(day(&[], &[]).figure.value, None);
    }

    #[test]
    fn an_exercise_counts_once() {
        let run = |origin: &str, shift| Exercise {
            from_ms: 9 * HOUR + shift,
            to_ms: 9 * HOUR + 30 * MIN + shift,
            minutes: IntensityMinutes { vigorous: 30.0, ..IntensityMinutes::default() },
            origin: origin.into(),
        };
        let mut all = minutes(Kind::Heart, 9 * HOUR, 30, 150.0, "band");
        all.extend(minutes(Kind::Steps, 9 * HOUR, 30, 165.0, "band"));
        let a = day(&all, &[run("paceborne", 0), run("band", 2 * MIN)]);
        assert_eq!((a.from_exercise, a.from_heart, a.figure.value), (60.0, 0.0, Some(60.0)));
    }

    #[test]
    fn hours_with_movement() {
        let mut steps = vec![0.0; 24];
        steps[9] = 400.0;
        steps[13] = 250.0;
        steps[22] = 900.0;
        let h = hours(&steps, 8, 20, Some(14));
        assert_eq!((h.count, h.of, h.moved.len()), (2, 7, 12));
        assert_eq!((h.still(false), h.still(true)), ((5, 3), (4, 3)));
        assert_eq!(hours(&steps, 8, 20, None).of, 12);
        assert_eq!(needs_a_walk(&steps, 8, 20, 10, 50), Some(250));
        assert_eq!((needs_a_walk(&steps, 8, 20, 9, 50), needs_a_walk(&steps, 8, 20, 21, 50)), (None, None));
    }

    #[test]
    fn the_goal_follows_the_person() {
        let day = |i: u64| date("2026-03-01") + Days::new(i);
        let days: Numbers = [4000.0, 5000.0, 5500.0, 6000.0, 6500.0, 7000.0, 3000.0, 9000.0, 5200.0]
            .iter()
            .enumerate()
            .map(|(i, v)| (day(i as u64), *v))
            .collect();
        let goal = step_goal(&days, day(9)).value.unwrap();
        assert!((5750.0..=6250.0).contains(&goal), "{goal}");
        assert!(step_goal(&days, day(16)).value.is_none());
        let far: Numbers = (0..9).map(|i| (day(i), 25_000.0)).collect();
        assert_eq!(step_goal(&far, day(9)).value, Some(12_000.0));
        assert_eq!(streak(&days, 4000.0, day(8)).now, 8, "one short day of nine is free");
    }
}
