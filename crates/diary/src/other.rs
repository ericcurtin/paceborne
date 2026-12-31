// SPDX-License-Identifier: Apache-2.0
//! Turns what was noted in other apps into entries of the diary.

use crate::{
    cycle::{Flow, Mucus, Signs},
    food::{Eaten, Meal, Nutrients},
    mood::Calm,
    Entry, Item,
};
use paceborne_formats::noted::{self, Bleeding, Sign, What};
use std::collections::BTreeMap;

/// The note of an entry whose bleeding had no strength.
pub const UNSAID: &str = "The other app did not say how strong the bleeding was.";

fn entry(id: String, at_ms: i64, offset_min: i32, item: Item) -> Entry {
    Entry { id, at_ms, offset_min, note: String::new(), item }
}

pub fn meal(id: String, m: &noted::Meal, offset_min: i32) -> Entry {
    let minute = (m.start_ms.div_euclid(60_000) + i64::from(offset_min)).rem_euclid(1440);
    let sums = Nutrients {
        kcal: m.kcal,
        protein: m.protein,
        fat: m.fat,
        saturated: m.saturated,
        carbs: m.carbs,
        sugar: m.sugar,
        fibre: m.fibre,
        salt: m.salt,
    };
    let which = match m.time {
        Some(noted::Time::Breakfast) => Meal::Breakfast,
        Some(noted::Time::Lunch) => Meal::Lunch,
        Some(noted::Time::Dinner) => Meal::Dinner,
        Some(noted::Time::Snack) => Meal::Snack,
        None => Meal::at(minute as u32),
    };
    entry(id, m.start_ms, offset_min, Item::Meal(Eaten::of_app(&m.origin, &m.name, which, sums)))
}

pub fn calm(id: String, at_ms: i64, offset_min: i32, minutes: f64, what: &str) -> Entry {
    let what = if what.trim().is_empty() { "Calm exercise" } else { what.trim() };
    entry(id, at_ms, offset_min, Item::Calm(Calm { minutes, what: what.into(), hrv: None }))
}

/// Puts a sign to what is known of its day. What is known already stays.
fn put(signs: &mut Signs, what: What) {
    match what {
        What::Bleeding(b) => {
            let flow = match b {
                Bleeding::None => Flow::None,
                Bleeding::Spotting => Flow::Spotting,
                Bleeding::Light | Bleeding::Some => Flow::Light,
                Bleeding::Medium => Flow::Medium,
                Bleeding::Heavy => Flow::Heavy,
            };
            signs.flow = signs.flow.max(flow);
        }
        What::Mucus(m) => {
            signs.mucus.get_or_insert(match m {
                noted::Mucus::Dry => Mucus::Dry,
                noted::Mucus::Sticky => Mucus::Sticky,
                noted::Mucus::Creamy => Mucus::Creamy,
                noted::Mucus::Watery => Mucus::Watery,
                noted::Mucus::EggWhite => Mucus::EggWhite,
            });
        }
        // One positive test makes the day.
        What::Ovulation(yes) => signs.ovulation_test = Some(yes || signs.ovulation_test == Some(true)),
    }
}

/// The signs of the cycle by day, for a day has one entry. The names begin with `from`.
pub fn days(from: &str, signs: impl IntoIterator<Item = (Sign, i32)>) -> Vec<Entry> {
    let mut all: BTreeMap<_, Entry> = BTreeMap::new();
    for (s, offset_min) in signs {
        let new = entry(String::new(), s.start_ms, offset_min, Item::Cycle(Signs::default()));
        let day = new.day();
        let entry = all.entry(day).or_insert(new);
        entry.id = format!("{from}-cycle-{day}");
        if s.what == What::Bleeding(Bleeding::Some) {
            entry.note = UNSAID.into();
        }
        if let Item::Cycle(signs) = &mut entry.item {
            put(signs, s.what);
        }
    }
    all.into_values().collect()
}

/// A day that is noted already, with what it lacked. Nothing when it lacked nothing.
pub fn fuller(old: &Entry, new: &Entry) -> Option<Entry> {
    let (Item::Cycle(had), Item::Cycle(got)) = (&old.item, &new.item) else { return None };
    let both = Signs {
        // A day of the same origin was perhaps put right by hand since.
        flow: if had.flow == Flow::None && old.id != new.id { got.flow } else { had.flow },
        mucus: had.mucus.or(got.mucus),
        ovulation_test: had.ovulation_test.or(got.ovulation_test),
        symptoms: had.symptoms.clone(),
    };
    (both != *had).then(|| Entry { item: Item::Cycle(both), ..old.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600_000;

    fn sign(hour: i64, what: What) -> (Sign, i32) {
        (Sign { start_ms: hour * HOUR, offset_min: None, what, origin: "x".into() }, 60)
    }

    #[test]
    fn a_day_has_one_entry_with_all_its_signs() {
        let all = days(
            "phone",
            [
                sign(8, What::Bleeding(Bleeding::Some)),
                sign(9, What::Ovulation(true)),
                sign(10, What::Ovulation(false)),
                // After midnight where the person is.
                sign(23, What::Mucus(noted::Mucus::Dry)),
            ],
        );
        assert_eq!(
            all.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["phone-cycle-1970-01-01", "phone-cycle-1970-01-02"]
        );
        let Item::Cycle(first) = &all[0].item else { panic!() };
        assert_eq!((first.flow, first.mucus, first.ovulation_test), (Flow::Light, None, Some(true)));
        assert_eq!(all[0].note, UNSAID);
    }

    #[test]
    fn a_noted_day_gets_only_what_it_lacks() {
        let day = |id: &str, flow, mucus| {
            entry(
                id.into(),
                0,
                0,
                Item::Cycle(Signs { flow, mucus, symptoms: vec!["Cramps".into()], ..Signs::default() }),
            )
        };
        let own = day("own", Flow::Heavy, None);
        let got = fuller(&own, &day("phone", Flow::Light, Some(Mucus::Creamy))).unwrap();
        assert_eq!(got, day("own", Flow::Heavy, Some(Mucus::Creamy)));
        assert_eq!(fuller(&got, &day("phone", Flow::Light, Some(Mucus::Dry))), None);
        let none = day("phone", Flow::None, None);
        assert_eq!(fuller(&none, &day("phone", Flow::Light, None)), None);
        assert!(fuller(&day("own", Flow::None, None), &day("phone", Flow::Light, None)).is_some());
    }

    #[test]
    fn a_meal_falls_to_its_time_when_nobody_said_which() {
        let which = |time, start_ms| {
            let m = noted::Meal { start_ms, time, kcal: Some(500.0), ..noted::Meal::default() };
            let Item::Meal(e) = meal("a".into(), &m, 60).item else { panic!() };
            (e.meal, e.name)
        };
        assert_eq!(which(None, 12 * HOUR), (Meal::Lunch, "Lunch".into()));
        assert_eq!(which(Some(noted::Time::Dinner), 12 * HOUR), (Meal::Dinner, "Dinner".into()));
    }
}
