// SPDX-License-Identifier: Apache-2.0
//! One value for every day, over a long time.

use crate::{day::Value, Day, Kind, Reading};
use chrono::NaiveDate;
use std::collections::BTreeMap;

pub type Numbers = BTreeMap<NaiveDate, f64>;

/// A day on the clock of the person. It has 23 or 25 hours when the clock is changed, and any
/// length after a journey, so the caller says where it begins and ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub day: NaiveDate,
    pub from_ms: i64,
    pub to_ms: i64,
}

impl Span {
    /// Days in a place with an even clock, `offset_min` minutes east of UTC.
    pub fn days(first: NaiveDate, last: NaiveDate, offset_min: i32) -> Vec<Span> {
        let start = |d: NaiveDate| {
            d.and_time(chrono::NaiveTime::MIN).and_utc().timestamp_millis() - i64::from(offset_min) * 60_000
        };
        first
            .iter_days()
            .take_while(|d| *d <= last)
            .map(|day| Span { day, from_ms: start(day), to_ms: start(day) + 86_400_000 })
            .collect()
    }
}

/// The days of one kind that have a value.
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    pub kind: Kind,
    pub days: BTreeMap<NaiveDate, Value>,
}

/// No change of skin temperature is this large, so a higher value is the temperature itself.
const WHOLE: f64 = 15.0;

/// No record is longer than this.
const LONGEST: i64 = 2 * 86_400_000;

impl History {
    /// `readings` in any order. Values that cannot be true are left out.
    pub fn new(readings: &[Reading], kind: Kind, spans: &[Span], order: &[String]) -> History {
        let mut mine: Vec<Reading> = readings.iter().filter(|r| r.kind == kind).cloned().collect();
        mine.sort_by_key(|r| r.start_ms);
        let mut days = BTreeMap::new();
        for s in spans {
            let from = mine.partition_point(|r| r.start_ms < s.from_ms - LONGEST);
            let to = mine.partition_point(|r| r.start_ms < s.to_ms);
            if from < to {
                if let Some(value) = Day::value(&mine[from..to], kind, s.from_ms, s.to_ms, order) {
                    days.insert(s.day, value);
                }
            }
        }
        let history = History { kind, days };
        if kind == Kind::SkinTemperature {
            history.into_changes()
        } else {
            history
        }
    }

    /// Some sources send the temperature of the skin itself, most only the change against the usual one. Here
    /// all become changes: against the middle of the 28 days before, and in the first week against that of
    /// the first days. With fewer than five such days nothing is changed, because nothing is usual yet.
    fn into_changes(mut self) -> History {
        const LEAST: usize = 5;
        let whole: Vec<(NaiveDate, f64)> =
            self.days.iter().filter(|(_, v)| v.value > WHOLE).map(|(d, v)| (*d, v.value)).collect();
        if whole.len() < LEAST {
            return self;
        }
        for (i, (day, value)) in whole.iter().enumerate() {
            let near = whole[..i].iter().rev().take_while(|(d, _)| (*day - *d).num_days() <= 28);
            let mut before: Vec<f64> = near.map(|(_, v)| *v).collect();
            if before.len() < LEAST {
                before = whole.iter().take(7).map(|(_, v)| *v).collect();
            }
            if let (Some(usual), Some(v)) = (crate::stats::median(&before), self.days.get_mut(day)) {
                v.value = value - usual;
            }
        }
        self
    }

    pub fn numbers(&self) -> Numbers {
        self.days.iter().map(|(d, v)| (*d, v.value)).collect()
    }

    /// The second value of the days that have one, which is the lower blood pressure.
    pub fn lower(&self) -> Numbers {
        self.days.iter().filter_map(|(d, v)| Some((*d, v.value2?))).collect()
    }

    /// Only the days with the same first origin as `day`. Two devices measure the same thing in
    /// different ways, so that a new device must not look like a change of the body.
    pub fn like(&self, day: NaiveDate) -> History {
        let Some(origin) = self.days.get(&day).and_then(|v| v.origins.first()) else { return self.clone() };
        let days = self.days.iter().filter(|(_, v)| v.origins.first() == Some(origin));
        History { kind: self.kind, days: days.map(|(d, v)| (*d, v.clone())).collect() }
    }

    /// Every origin, the one with the most days first.
    pub fn origins(&self) -> Vec<String> {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for o in self.days.values().flat_map(|v| &v.origins) {
            *count.entry(o).or_default() += 1;
        }
        let mut all: Vec<_> = count.into_iter().collect();
        all.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        all.into_iter().map(|(o, _)| o.to_string()).collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    pub fn reading(kind: Kind, start_ms: i64, end_ms: i64, value: f64, origin: &str) -> Reading {
        Reading {
            kind,
            start_ms,
            end_ms,
            value,
            value2: None,
            source: "health-connect".into(),
            origin: origin.into(),
            device: String::new(),
            record: format!("{origin}-{start_ms}"),
        }
    }

    #[test]
    fn a_value_for_every_day_that_has_one() {
        let spans = Span::days(date("2026-03-01"), date("2026-03-05"), 60);
        assert_eq!(spans[1].from_ms, spans[0].to_ms);
        let at = |i: usize, h: i64| spans[i].from_ms + h * 3_600_000;
        let all = [
            reading(Kind::RestingHeart, at(4, 7), at(4, 7), 51.0, "b"),
            reading(Kind::RestingHeart, at(0, 7), at(0, 7), 54.0, "a"),
            // Nonsense beside a good value, and a day of nonsense alone.
            reading(Kind::RestingHeart, at(0, 9), at(0, 9), 0.0, "a"),
            reading(Kind::RestingHeart, at(2, 7), at(2, 7), 900.0, "a"),
            reading(Kind::Steps, at(3, 23), at(3, 25), 1000.0, "a"),
        ];
        let h = History::new(&all, Kind::RestingHeart, &spans, &[]);
        assert_eq!(h.numbers(), Numbers::from([(date("2026-03-01"), 54.0), (date("2026-03-05"), 51.0)]));
        assert_eq!(h.like(date("2026-03-05")).days.len(), 1);
        let steps = History::new(&all, Kind::Steps, &spans, &[]).numbers();
        assert_eq!((steps[&date("2026-03-04")].round(), steps[&date("2026-03-05")].round()), (500.0, 500.0));
    }

    #[test]
    fn a_skin_temperature_becomes_a_change() {
        let spans = Span::days(date("2026-03-01"), date("2026-03-10"), 60);
        let of = |values: &[f64]| {
            let all: Vec<Reading> = values
                .iter()
                .zip(&spans)
                .map(|(v, s)| reading(Kind::SkinTemperature, s.from_ms + 1, s.from_ms + 2, *v, "a"))
                .collect();
            let days = History::new(&all, Kind::SkinTemperature, &spans, &[]).numbers();
            days.values().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<f64>>()
        };
        assert_eq!(of(&[34.0, 34.2, 34.0, 33.9, 34.0, 34.0, 35.1]), [0.0, 0.2, 0.0, -0.1, 0.0, 0.0, 1.1]);
        // Changes stay as they are, and a few days alone have no usual value yet.
        assert_eq!(of(&[0.1, -0.2, 0.0, 0.3, 0.1, 0.9]), [0.1, -0.2, 0.0, 0.3, 0.1, 0.9]);
        assert_eq!(of(&[34.0, 34.2, 34.1]), [34.0, 34.2, 34.1]);
    }

    #[test]
    fn a_flight_makes_a_longer_day() {
        // From UTC+1 to UTC-5 on the second: the day has 30 hours and nothing is lost or doubled.
        let mut spans = Span::days(date("2026-03-01"), date("2026-03-02"), 60);
        spans[1].to_ms += 6 * 3_600_000;
        spans.extend(Span::days(date("2026-03-03"), date("2026-03-03"), -300));
        assert_eq!(spans[1].to_ms, spans[2].from_ms);
        let hour = 3_600_000;
        let all: Vec<Reading> = (0..78)
            .map(|i| spans[0].from_ms + i * hour)
            .map(|t| reading(Kind::Steps, t, t + hour, 100.0, "a"))
            .collect();
        let days = History::new(&all, Kind::Steps, &spans, &[]).numbers();
        let sums: Vec<f64> = days.values().map(|v| v.round()).collect();
        assert_eq!(sums, [2400.0, 3000.0, 2400.0]);
    }
}
