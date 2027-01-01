// SPDX-License-Identifier: Apache-2.0
//! What the days before those read in full added up to. Goals, badges, the level and the look back go
//! over years, so each month is worked out once, after the screen is there, and kept until something
//! in it changes.

use super::{
    known::{athlete, body, exercise, minutes, trusted, within, Given, DAYS, HEART_DAYS},
    settings::Settings,
};
use crate::model::midnight;
use chrono::{Datelike as _, Days, Months, NaiveDate};
use paceborne_drive::{Facts, What};
use paceborne_health::{
    active::{self, Exercise},
    sleep::{self, Night},
    stats, History, Kind, Numbers, Reading, Span,
};
use paceborne_store::{Store, PAST};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    sync::Mutex,
};

/// Goes up when the values are worked out in another way.
const VERSION: u32 = 3;
const DAY: i64 = 86_400_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Month {
    stamp: u64,
    values: BTreeMap<What, Numbers>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Past {
    /// By the first day of the month.
    months: BTreeMap<NaiveDate, Month>,
}

/// The first day that is read in full, and the first one of which the heart rate is read too.
fn limits(today: NaiveDate) -> (NaiveDate, NaiveDate) {
    (today - Days::new(DAYS - 1), today - Days::new(HEART_DAYS - 1))
}

impl Past {
    pub fn read(store: &Store) -> Past {
        store.get(PAST).unwrap_or_default()
    }

    /// Puts the earlier days in front.
    pub fn before(&self, mut facts: Facts, today: NaiveDate) -> Facts {
        let (full, heart) = limits(today);
        for month in self.months.values() {
            for (what, numbers) in &month.values {
                // Without the heart rate the active minutes of a day would be too few.
                let end = if *what == What::Active { heart } else { full };
                facts.put(*what, numbers.range(..end).map(|(d, v)| (*d, *v)));
            }
        }
        facts
    }

    /// Tells a past that was found or has changed from something done today.
    pub fn stamp(&self) -> u64 {
        self.months.values().fold(0, |all, m| all.rotate_left(1) ^ m.stamp)
    }
}

/// Works out the months that are new or have changed. True when that gave other values.
pub fn refresh(store: &Store, given: &Given, settings: &Settings) -> bool {
    static BUSY: Mutex<()> = Mutex::new(());
    let Ok(_mine) = BUSY.lock() else { return false };
    let today = paceborne_train::day_at(given.now_ms, given.offset_min);
    let old = Past::read(store);
    let mut new = Past::default();
    let marks = store.reading_marks(&KINDS, midnight(limits(today).1 + Months::new(1))).unwrap_or_default();
    let nights = store.sleep_marks().unwrap_or_default();
    let end = limits(today).1;
    let runs = given.activities.iter().map(paceborne_train::day_of);
    let values = marks.iter().map(|m| m.day * DAY).min().into_iter().chain(nights.first().map(|n| n.0));
    let first = values.map(|ms| paceborne_train::day_at(ms, given.offset_min)).chain(runs).min();
    let Some(mut start) = first.and_then(|d| d.with_day(1)) else { return keep(store, &old, new) };
    while start < end {
        let next = start + Months::new(1);
        let (from, to) = (midnight(start), midnight(next));
        let mut stamp = DefaultHasher::new();
        let who = &given.profile;
        (VERSION, from, to, who.birth_year, format!("{:?}", who.sex), who.max_heart).hash(&mut stamp);
        (&who.origins, format!("{:?}", settings.order)).hash(&mut stamp);
        settings.no_sleep.iter().filter(|(a, b)| *b >= from - DAY && *a < to).for_each(|t| t.hash(&mut stamp));
        let days = from.div_euclid(DAY) - 2..=to.div_euclid(DAY);
        marks.iter().filter(|m| days.contains(&m.day)).for_each(|m| m.hash(&mut stamp));
        nights.iter().filter(|n| n.0 >= from - DAY && n.0 < to + DAY).for_each(|n| n.hash(&mut stamp));
        for a in given.activities.iter().filter(|a| a.start_ms >= from - DAY && a.start_ms < to) {
            (&a.id, format!("{:?}", a.sport), a.summary.moving_s.to_bits(), a.start_ms).hash(&mut stamp);
        }
        let stamp = stamp.finish();
        let month = match old.months.get(&start).filter(|m| m.stamp == stamp) {
            Some(kept) => kept.clone(),
            None => Month { stamp, values: month(store, given, settings, start, next) },
        };
        new.months.insert(start, month);
        start = next;
    }
    keep(store, &old, new)
}

/// Every day and night from `from` on, or from the first one that is stored.
pub fn whole(
    store: &Store,
    general: &[String],
    settings: &Settings,
    (from, today): (Option<NaiveDate>, NaiveDate),
    kinds: &[Kind],
) -> (Vec<History>, Vec<Night>) {
    let end = today + Days::new(1);
    let marks = store.reading_marks(kinds, midnight(end)).unwrap_or_default();
    let nights = store.sleep_marks().unwrap_or_default();
    let first = marks.iter().map(|m| m.day * DAY).chain(nights.first().map(|n| n.0)).min();
    let Some(first) = first.map(|ms| paceborne_train::day_at(ms, 0) - Days::new(1)) else {
        return Default::default();
    };
    let first = from.map_or(first, |from| from.max(first));
    let days: Vec<Span> = first.iter_days().take_while(|d| *d < end).map(span).collect();
    let one = |kind: &Kind| {
        let order = settings.order.get(kind.key()).map_or(general, Vec::as_slice);
        let mut all = History { kind: *kind, days: BTreeMap::new() };
        // A month at a time, because the heart rate of years does not belong in the memory at once.
        for part in days.chunks(31) {
            all.days.extend(store.history(*kind, part, order).map(|h| h.days).unwrap_or_default());
        }
        all
    };
    let mut sleeps = store.sleeps(midnight(first), midnight(end)).unwrap_or_default();
    sleeps.retain(|s| !settings.no_sleep.iter().any(|(a, b)| s.start_ms >= *a && s.end_ms <= *b));
    (kinds.iter().map(one).collect(), sleep::nights(&sleeps, &trusted(settings, general)).0)
}

fn span(day: NaiveDate) -> Span {
    Span { day, from_ms: midnight(day), to_ms: midnight(day + Days::new(1)) }
}

fn keep(store: &Store, old: &Past, new: Past) -> bool {
    if *old == new {
        return false;
    }
    let values = |p: &Past| -> Vec<_> {
        p.months.iter().filter(|(_, m)| !m.values.is_empty()).map(|(d, m)| (*d, m.values.clone())).collect()
    };
    store.put(PAST, &new).is_ok() && values(old) != values(&new)
}

const KINDS: [Kind; 6] =
    [Kind::Steps, Kind::Distance, Kind::Floors, Kind::ActiveEnergy, Kind::Heart, Kind::RestingHeart];

fn month(
    store: &Store,
    given: &Given,
    settings: &Settings,
    start: NaiveDate,
    next: NaiveDate,
) -> BTreeMap<What, Numbers> {
    let general = &given.profile.origins;
    let order = |kind: Kind| settings.order.get(kind.key()).unwrap_or(general);
    let spans: Vec<Span> = start.iter_days().take_while(|d| *d < next).map(span).collect();
    let (from, to) = (midnight(start), midnight(next));
    let history = |kind: Kind| store.history(kind, &spans, order(kind)).map(|h| h.numbers()).unwrap_or_default();
    let read = |kind: Kind| -> Vec<Reading> {
        let mut all = store.readings_of(kind, from, to).unwrap_or_default();
        all.sort_by_key(|r| r.start_ms);
        all
    };
    let (steps, heart) = (read(Kind::Steps), read(Kind::Heart));

    let mut sleeps = store.sleeps(from - DAY, to + DAY).unwrap_or_default();
    sleeps.retain(|s| !settings.no_sleep.iter().any(|(a, b)| s.start_ms >= *a && s.end_ms <= *b));
    let (nights, _) = sleep::nights(&sleeps, &trusted(settings, general));

    let body = body(&given.profile, start);
    let rest: Vec<f64> = history(Kind::RestingHeart).into_values().collect();
    let who = athlete(&given.profile, &body, stats::median(&rest));
    let exercises: Vec<Exercise> = given
        .activities
        .iter()
        .filter(|a| a.start_ms >= from - DAY && a.start_ms < to)
        .map(|a| exercise(a, minutes(&who, a, &store.points(&a.id).unwrap_or_default())))
        .collect();

    let (mut moved, mut hours) = (Numbers::new(), Numbers::new());
    for span in &spans {
        let mine = within(&steps, span.from_ms, span.to_ms);
        let both: Vec<Reading> = mine.iter().chain(within(&heart, span.from_ms, span.to_ms)).cloned().collect();
        let day = active::active(&who, &both, &exercises, span.from_ms, span.to_ms, order(Kind::Steps));
        if let Some(v) = day.figure.value.filter(|v| *v > 0.0) {
            moved.insert(span.day, v);
        }
        let day = paceborne_health::Day::new(mine, &[], span.from_ms, span.to_ms, order(Kind::Steps));
        if day.hours.iter().any(|h| *h > 0.0) {
            hours.insert(span.day, day.hours.iter().filter(|h| **h >= active::HOUR_STEPS).count() as f64);
        }
    }
    let of_steps = History::new(&steps, Kind::Steps, &spans, order(Kind::Steps)).numbers();
    let asleep = nights.iter().filter(|n| n.day >= start && n.day < next).map(|n| (n.day, n.asleep())).collect();
    let mut out = BTreeMap::from([
        (What::Steps, of_steps),
        (What::Distance, history(Kind::Distance)),
        (What::Floors, history(Kind::Floors)),
        (What::Energy, history(Kind::ActiveEnergy)),
        (What::Active, moved),
        (What::Hours, hours),
        (What::Sleep, asleep),
    ]);
    out.retain(|_, n| !n.is_empty());
    out.values_mut().flat_map(|n| n.values_mut()).for_each(|v| *v = (*v * 10.0).round() / 10.0);
    out
}

#[cfg(test)]
mod tests {
    use super::{
        super::known::{Diary, Known},
        *,
    };

    fn walk(day: NaiveDate) -> Reading {
        let start_ms = midnight(day) + 12 * 3_600_000;
        Reading {
            kind: Kind::Steps,
            start_ms,
            end_ms: start_ms + 600_000,
            value: 1100.0,
            value2: None,
            source: "health-connect".into(),
            origin: "x".into(),
            device: String::new(),
            record: format!("s{day}"),
        }
    }

    #[test]
    fn a_year_counts_whole() {
        let mut store = Store::in_memory().unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        for day in (0..400).map(|n| today - Days::new(n)) {
            store.add_reading(&walk(day)).unwrap();
        }
        let given = Given {
            profile: store.profile().unwrap(),
            activities: Vec::new(),
            story: store.story().unwrap(),
            now_ms: midnight(today) + 20 * 3_600_000,
            offset_min: 0,
        };
        let settings = Settings::default();
        let known = |store: &Store| Known::new(store, &given, &settings, &Diary::default()).facts;
        let (from, to) = (NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(), today);
        let sum = |store: &Store, what: What| known(store).sum(what, from, to);
        assert_eq!(sum(&store, What::Steps), 120.0 * 1100.0);
        assert!(refresh(&store, &given, &settings));
        assert_eq!(sum(&store, What::Steps), 364.0 * 1100.0);
        assert_eq!(sum(&store, What::Active), 364.0 * 10.0);
        assert_eq!(sum(&store, What::Hours), 364.0);
        assert_eq!(known(&store).numbers(What::Steps).len(), 400);
        let all = whole(&store, &[], &settings, (None, today), &[Kind::Steps]).0;
        assert_eq!(all[0].days.len(), 400);
        // Nothing has changed, so nothing is to be done.
        assert!(!refresh(&store, &given, &settings));
        store.add_reading(&Reading { value: 2100.0, ..walk(from) }).unwrap();
        assert!(refresh(&store, &given, &settings));
        assert_eq!(sum(&store, What::Steps), 364.0 * 1100.0 + 1000.0);
        store.forget(paceborne_store::Part::Measured).unwrap();
        assert_eq!(sum(&store, What::Steps), 0.0);
        assert!(!refresh(&store, &given, &settings));
        assert!(store.get::<Past>(PAST).unwrap().months.is_empty());
    }
}
