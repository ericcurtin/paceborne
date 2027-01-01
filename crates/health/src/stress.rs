// SPDX-License-Identifier: Apache-2.0
//! How tense the body looked through a day: the heart rate at rest against what is usual for the
//! same person at rest. It cannot tell worry from coffee, so it is always called an estimate.

use crate::{
    stats::{median, spread},
    Figure, Kind, Missing, Reading, Sleep,
};
use serde::Serialize;

const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;
/// Length of a block of the day view.
pub const BLOCK: i64 = 15 * MIN;
/// The heart needs this long after movement, in minutes.
const AFTER: i64 = 20;

/// Quiet minutes: a heart rate, awake, and no steps or exercise in the last minutes.
pub(crate) fn quiet(readings: &[Reading], sleeps: &[Sleep], busy: &[(i64, i64)]) -> Vec<(i64, f64)> {
    let mut moved: Vec<(i64, i64)> = readings
        .iter()
        .filter(|r| r.kind == Kind::Steps && r.value > 0.0)
        // A few steps in a long record are no walk. Ten steps a minute are.
        .filter(|r| r.value / ((r.end_ms - r.start_ms).max(MIN) as f64 / MIN as f64) >= 10.0)
        .map(|r| (r.start_ms, r.end_ms + AFTER * MIN))
        .chain(busy.iter().map(|b| (b.0, b.1 + 3 * AFTER * MIN)))
        .chain(sleeps.iter().map(|s| (s.start_ms, s.end_ms + AFTER * MIN)))
        .collect();
    moved.sort_unstable();
    let mut joined: Vec<(i64, i64)> = Vec::new();
    for m in moved {
        match joined.last_mut() {
            Some(l) if m.0 <= l.1 => l.1 = l.1.max(m.1),
            _ => joined.push(m),
        }
    }
    let is_busy = |ms: i64| {
        let i = joined.partition_point(|m| m.0 <= ms);
        i > 0 && joined[i - 1].1 > ms
    };
    let mut out: Vec<(i64, f64)> = readings
        .iter()
        .filter(|r| r.kind == Kind::Heart && Kind::Heart.is_possible(r.value) && !is_busy(r.start_ms))
        .map(|r| (r.start_ms, r.value))
        .collect();
    out.sort_by_key(|q| q.0);
    out
}

/// When the day begins for this page. Without a sleep the tracker wrote down, or before it did,
/// a heart at night is most likely one asleep and would look far too calm.
fn is_up(readings: &[Reading], sleeps: &[Sleep], (from_ms, to_ms): (i64, i64)) -> i64 {
    let noon = (from_ms + 12 * HOUR).min(to_ms);
    if sleeps.iter().any(|s| s.start_ms < noon && s.end_ms > from_ms) {
        return from_ms;
    }
    let early = from_ms + 4 * HOUR;
    let steps = readings.iter().filter(|r| r.kind == Kind::Steps && r.value >= 10.0);
    let first = steps.map(|r| r.start_ms).filter(|ms| (early..to_ms).contains(ms)).min();
    first.unwrap_or(from_ms + 6 * HOUR)
}

/// The own quiet heart rate by day.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Base {
    pub middle: f64,
    pub spread: f64,
    pub days: u32,
}

const DAYS: u32 = 7;
/// Quiet minutes that make a day count.
const LEAST: usize = 30;

/// From the two or more weeks before. `days` are the ends of the days, `busy` the exercises.
pub fn base(readings: &[Reading], sleeps: &[Sleep], busy: &[(i64, i64)], days: &[(i64, i64)]) -> Result<Base, Missing> {
    let all = quiet(readings, sleeps, busy);
    let mut middles = Vec::new();
    let mut spreads = Vec::new();
    for (from, to) in days {
        let up = is_up(readings, sleeps, (*from, *to));
        let mine: Vec<f64> = all.iter().filter(|q| q.0 >= up && q.0 < *to).map(|q| q.1).collect();
        if mine.len() >= LEAST {
            middles.extend(median(&mine));
            spreads.extend(spread(&mine));
        }
    }
    let count = middles.len() as u32;
    if count < DAYS {
        let why =
            format!("{count} of {DAYS} days with a heart rate at rest are there. A tracker worn by day is needed.");
        return Err(Missing::new("Usual heart rate at rest", why));
    }
    let middle = median(&middles).unwrap_or_default();
    let spread = median(&spreads).unwrap_or_default().max(3.0);
    Ok(Base { middle, spread, days: count })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    /// Moving, asleep or not measured.
    None,
    Calm,
    Usual,
    Raised,
    High,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::None => "Not measured at rest",
            Level::Calm => "Calm",
            Level::Usual => "Usual",
            Level::Raised => "Raised",
            Level::High => "High",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Block {
    pub from_ms: i64,
    pub level: Level,
    /// The heart rate at rest in this block.
    pub heart: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tension {
    /// 0 to 100 with 50 as usual.
    pub figure: Figure,
    pub word: &'static str,
    pub blocks: Vec<Block>,
    /// Minutes calm, usual, raised and high.
    pub minutes: [f64; 4],
}

/// One day. `hrv` is how many steps of spread the variability of the last night was away from
/// usual, when it is known. It moves the number by at most ten.
pub fn day(
    readings: &[Reading],
    sleeps: &[Sleep],
    busy: &[(i64, i64)],
    base: &Result<Base, Missing>,
    hrv: Option<f64>,
    (from_ms, to_ms): (i64, i64),
) -> Tension {
    let none = |missing| Tension {
        figure: Figure::none("tension", "of 100", missing),
        word: "",
        blocks: Vec::new(),
        minutes: [0.0; 4],
    };
    let base = match base {
        Ok(b) => b,
        Err(m) => return none(vec![m.clone()]),
    };
    let all = quiet(readings, sleeps, busy);
    let up = is_up(readings, sleeps, (from_ms, to_ms));
    let mine: Vec<(i64, f64)> = all.into_iter().filter(|q| q.0 >= up && q.0 < to_ms).collect();
    if mine.len() < LEAST {
        let why = format!("{} minutes with a heart rate at rest were seen, {LEAST} are needed.", mine.len());
        return none(vec![Missing::new("Heart rate at rest", why)]);
    }
    let mut minutes = [0.0; 4];
    let mut blocks = Vec::new();
    let mut at = from_ms;
    let mut sum = 0.0;
    let mut count = 0.0;
    while at < to_ms {
        let here: Vec<f64> = mine.iter().filter(|q| q.0 >= at && q.0 < at + BLOCK).map(|q| q.1).collect();
        let heart = median(&here).filter(|_| here.len() >= 3);
        let level = heart.map_or(Level::None, |h| {
            let steps = (h - base.middle) / base.spread;
            sum += (50.0 + 20.0 * steps).clamp(0.0, 100.0) * here.len() as f64;
            count += here.len() as f64;
            let (level, i) = match steps {
                s if s < -0.75 => (Level::Calm, 0),
                s if s < 1.0 => (Level::Usual, 1),
                s if s < 2.0 => (Level::Raised, 2),
                _ => (Level::High, 3),
            };
            minutes[i] += here.len() as f64;
            level
        });
        blocks.push(Block { from_ms: at, level, heart });
        at += BLOCK;
    }
    if count == 0.0 {
        return none(vec![Missing::new("Heart rate at rest", "it was seen only for single minutes.")]);
    }
    let value = sum / count - hrv.map_or(0.0, |s| (s * 4.0).clamp(-10.0, 10.0));
    let word = match value {
        v if v < 38.0 => "Calmer than usual",
        v if v < 62.0 => "As usual",
        v if v < 78.0 => "More tense than usual",
        _ => "Much more tense than usual",
    };
    let mut origins: Vec<String> = Vec::new();
    for r in readings.iter().filter(|r| r.kind == Kind::Heart && r.start_ms >= from_ms && r.start_ms < to_ms) {
        if !origins.contains(&r.origin) {
            origins.push(r.origin.clone());
        }
    }
    let no_hrv = hrv.is_none().then(|| Missing::new(Kind::Hrv.name(), "it is not known for last night."));
    let figure = Figure::new("tension", value.round().clamp(0.0, 100.0), "of 100").estimate().from(origins).but(no_hrv);
    Tension { figure, word, blocks, minutes }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::tests::reading;

    const DAY: i64 = 24 * HOUR;

    /// Heart rate every minute from 8 to 20 o'clock with a walk at noon.
    fn heart(day: i64, rest: f64) -> Vec<Reading> {
        let zero = day * DAY;
        let mut out: Vec<Reading> = (8 * 60..20 * 60i64)
            .map(|m| {
                let walk = (720..760).contains(&m);
                let v = if walk { 115.0 } else { rest + ((m * 7919) % 9) as f64 - 4.0 };
                reading(Kind::Heart, zero + m * MIN, zero + m * MIN + MIN, v, "band")
            })
            .collect();
        out.push(reading(Kind::Steps, zero + 12 * HOUR, zero + 12 * HOUR + 40 * MIN, 4000.0, "band"));
        // Three steps in an hour are no walk.
        out.push(reading(Kind::Steps, zero + 15 * HOUR, zero + 16 * HOUR, 3.0, "band"));
        out
    }

    fn weeks() -> (Vec<Reading>, Vec<(i64, i64)>) {
        ((0..14).flat_map(|d| heart(d, 68.0)).collect(), (0..14).map(|d| (d * DAY, (d + 1) * DAY)).collect())
    }

    #[test]
    fn compares_quiet_time_with_quiet_time() {
        let (past, days) = weeks();
        let b = base(&past, &[], &[], &days);
        assert!((b.as_ref().unwrap().middle - 68.0).abs() < 1.0);
        let span = (14 * DAY, 15 * DAY);
        let usual = day(&heart(14, 68.0), &[], &[], &b, Some(0.0), span);
        assert!((usual.figure.value.unwrap() - 50.0).abs() < 8.0 && usual.word == "As usual", "{:?}", usual.figure);
        assert!(usual.figure.estimate && usual.figure.origins == ["band"]);
        let tense = day(&heart(14, 76.0), &[], &[], &b, None, span);
        assert!(tense.figure.value.unwrap() > 70.0 && tense.minutes[2] + tense.minutes[3] > 500.0);
        assert_eq!(tense.figure.missing.len(), 1);
        // The walk and twenty minutes after it do not count.
        let noon = tense.blocks.iter().filter(|b| b.level == Level::None && b.from_ms >= span.0 + 8 * HOUR);
        assert!((3..=5).contains(&noon.filter(|b| b.from_ms < span.0 + 20 * HOUR).count()));
    }

    #[test]
    fn an_exercise_without_steps_is_no_stress() {
        let (past, days) = weeks();
        let b = base(&past, &[], &[], &days);
        let mut ride = heart(14, 68.0);
        ride.iter_mut()
            .filter(|r| r.kind == Kind::Heart && r.start_ms > 14 * DAY + 17 * HOUR)
            .for_each(|r| r.value = 130.0);
        let span = (14 * DAY, 15 * DAY);
        let without = day(&ride, &[], &[(14 * DAY + 17 * HOUR, 14 * DAY + 20 * HOUR)], &b, None, span);
        assert!(without.minutes[3] == 0.0 && without.word == "As usual");
        assert!(day(&ride, &[], &[], &b, None, span).minutes[3] > 100.0);
    }

    #[test]
    fn a_night_without_a_sleep_is_no_calm_day() {
        let (past, days) = weeks();
        let b = base(&past, &[], &[], &days);
        let (zero, span) = (14 * DAY, (14 * DAY, 15 * DAY));
        let night: Vec<Reading> =
            (0..5 * 60).map(|m| reading(Kind::Heart, zero + m * MIN, zero + m * MIN + MIN, 50.0, "band")).collect();
        assert!(day(&night, &[], &[], &b, None, span).figure.value.is_none());
        let mut all = heart(14, 68.0);
        all.extend(night);
        assert_eq!(day(&all, &[], &[], &b, None, span).word, "As usual");
    }

    #[test]
    fn refuses_without_history_or_data() {
        let (past, days) = weeks();
        let few = base(&past, &[], &[], &days[..5]);
        assert!(few.is_err());
        let t = day(&heart(14, 68.0), &[], &[], &few, None, (14 * DAY, 15 * DAY));
        assert!(t.figure.value.is_none() && t.figure.missing[0].why.starts_with("5 of 7 days"));
        let b = base(&past, &[], &[], &days);
        let t = day(&heart(14, 68.0)[..12], &[], &[], &b, None, (14 * DAY, 15 * DAY));
        assert!(t.figure.missing[0].why.starts_with("12 minutes"));
    }
}
