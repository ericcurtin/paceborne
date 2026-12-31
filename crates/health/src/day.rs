// SPDX-License-Identifier: Apache-2.0
//! What is known about one day. A value that nobody measured is missing, and not zero.

use crate::{merge, Kind, Reading, Sleep};
use serde::{Deserialize, Serialize};

/// A number and the origins it came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Value {
    pub value: f64,
    pub value2: Option<f64>,
    pub origins: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day {
    pub values: Vec<(Kind, Value)>,
    /// Steps in each hour, 24 of them.
    pub hours: Vec<f64>,
    /// The longest sleep that ended on this day.
    pub sleep: Option<Sleep>,
}

impl Day {
    /// `readings` may hold more than the day. `from_ms` is midnight, `to_ms` the next one.
    pub fn new(readings: &[Reading], sleeps: &[Sleep], from_ms: i64, to_ms: i64, order: &[String]) -> Day {
        let mut day = Day { hours: vec![0.0; 24], ..Day::default() };
        for s in merge::slots(readings, Kind::Steps, from_ms, to_ms, order) {
            let hour = ((s.start_ms.max(from_ms) - from_ms) / 3_600_000).clamp(0, 23) as usize;
            day.hours[hour] += s.value;
        }
        for &kind in Kind::ALL {
            day.values.extend(Day::value(readings, kind, from_ms, to_ms, order).map(|v| (kind, v)));
        }
        day.sleep = sleeps
            .iter()
            .filter(|s| s.end_ms > from_ms && s.end_ms <= to_ms)
            .max_by(|a, b| {
                let key = |s: &Sleep| (s.asleep() > 180.0, s.has_stages(), s.asleep());
                key(a).partial_cmp(&key(b)).unwrap()
            })
            .cloned();
        day
    }

    /// The value of one kind, or nothing when nobody measured it.
    pub fn value(readings: &[Reading], kind: Kind, from_ms: i64, to_ms: i64, order: &[String]) -> Option<Value> {
        if !kind.is_sum() {
            return single(readings, kind, from_ms, to_ms, order);
        }
        let slots = merge::slots(readings, kind, from_ms, to_ms, order);
        let (value, origins) = merge::total(&slots);
        (!slots.is_empty()).then_some(Value { value, value2: None, origins })
    }

    pub fn get(&self, kind: Kind) -> Option<&Value> {
        self.values.iter().find(|v| v.0 == kind).map(|v| &v.1)
    }
}

/// Values that are looked at one by one: the newest of the best source (of equal ones, the one that
/// measured last); for the night's values and
/// blood oxygen the mean.
fn single(readings: &[Reading], kind: Kind, from_ms: i64, to_ms: i64, order: &[String]) -> Option<Value> {
    let inside = || {
        let here = |r: &&Reading| r.kind == kind && r.start_ms >= from_ms && r.start_ms < to_ms;
        readings.iter().filter(here).filter(|r| kind.is_possible(r.value))
    };
    let rank = |r: &Reading| order.iter().position(|o| *o == r.origin).unwrap_or(order.len());
    let best = inside().map(rank).min()?;
    let origin = &inside().filter(|r| rank(r) == best).max_by_key(|r| r.start_ms)?.origin;
    let mine: Vec<&Reading> = inside().filter(|r| r.origin == *origin).collect();
    let newest = mine.iter().max_by_key(|r| r.start_ms)?;
    let mean = matches!(kind, Kind::Hrv | Kind::Breathing | Kind::Oxygen | Kind::SkinTemperature | Kind::Heart);
    let value = if mean { mine.iter().map(|r| r.value).sum::<f64>() / mine.len() as f64 } else { newest.value };
    Some(Value { value, value2: newest.value2.filter(|_| !mean), origins: vec![origin.clone()] })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(kind: Kind, hour: i64, value: f64, origin: &str) -> Reading {
        let start_ms = hour * 3_600_000;
        Reading {
            kind,
            start_ms,
            end_ms: start_ms + 60_000,
            value,
            value2: None,
            source: "health-connect".into(),
            origin: origin.into(),
            device: String::new(),
            record: String::new(),
        }
    }

    #[test]
    fn missing_is_not_zero() {
        let all = [reading(Kind::Steps, 9, 700.0, "a"), reading(Kind::RestingHeart, 7, 54.0, "a")];
        let day = Day::new(&all, &[], 0, 86_400_000, &[]);
        assert_eq!(day.get(Kind::Steps).unwrap().value.round(), 700.0);
        assert_eq!(day.hours[9].round(), 700.0);
        assert_eq!(day.get(Kind::RestingHeart).unwrap().origins, ["a"]);
        assert!(day.get(Kind::Floors).is_none() && day.sleep.is_none());
    }

    #[test]
    fn a_nap_is_not_the_night() {
        let sleep =
            |from: i64, to: i64| Sleep { start_ms: from * 3_600_000, end_ms: to * 3_600_000, ..Sleep::default() };
        let day = Day::new(&[], &[sleep(-1, 6), sleep(13, 14), sleep(22, 30)], 0, 86_400_000, &[]);
        assert_eq!(day.sleep.unwrap().asleep(), 420.0);
    }
}
