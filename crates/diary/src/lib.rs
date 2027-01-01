// SPDX-License-Identifier: Apache-2.0
//! What a person enters by hand. An `Entry` belongs to a moment, such as a glass of water. A thing
//! that is kept, such as a medicine or a recipe, has a name of its own. All of it can be changed and
//! deleted.

pub mod ask;
pub mod body;
pub mod clinic;
pub mod cycle;
pub mod food;
pub mod gear;
pub mod glucose;
pub mod lab;
pub mod medicine;
pub mod mood;
pub mod other;
pub mod pressure;
pub mod record;
pub mod rhythm;
pub mod sheet;
pub mod water;

use chrono::NaiveDate;
pub use paceborne_health::Kind;
use paceborne_health::Reading;
use paceborne_words::say;
use serde::{Deserialize, Serialize};

/// `Reading::source` and `Reading::origin` of values entered by hand.
pub const SOURCE: &str = "manual";
pub const ORIGIN: &str = "paceborne";

/// A thing with a name of its own that the store keeps as a list.
pub trait Keep: Serialize + serde::de::DeserializeOwned {
    const KIND: &'static str;
    fn id(&self) -> &str;
}

/// What the phone found beside the bed.
impl Keep for paceborne_health::sleep::session::Room {
    const KIND: &'static str = "room";
    fn id(&self) -> &str {
        &self.id
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub at_ms: i64,
    /// Minutes east of UTC where the person was, so that a breakfast stays a breakfast.
    pub offset_min: i32,
    #[serde(default)]
    pub note: String,
    pub item: Item,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Item {
    Water(water::Drink),
    Meal(food::Eaten),
    Weight(body::Weighing),
    Measure(body::Measure),
    Cycle(cycle::Signs),
    Glucose(glucose::Glucose),
    Pressure(pressure::Pressure),
    Dose(medicine::Dose),
    Mood(mood::Mood),
    Symptom(mood::Symptom),
    /// The text is in `Entry::note`.
    Note(record::Page),
    Vital(record::Vital),
    Calm(mood::Calm),
}

impl Item {
    pub const KINDS: [&'static str; 13] = [
        "water", "meal", "weight", "measure", "cycle", "glucose", "pressure", "dose", "mood", "symptom", "note",
        "vital", "calm",
    ];

    /// The same word as in the stored text.
    pub fn kind(&self) -> &'static str {
        match self {
            Item::Water(_) => "water",
            Item::Meal(_) => "meal",
            Item::Weight(_) => "weight",
            Item::Measure(_) => "measure",
            Item::Cycle(_) => "cycle",
            Item::Glucose(_) => "glucose",
            Item::Pressure(_) => "pressure",
            Item::Dose(_) => "dose",
            Item::Mood(_) => "mood",
            Item::Symptom(_) => "symptom",
            Item::Note(_) => "note",
            Item::Vital(_) => "vital",
            Item::Calm(_) => "calm",
        }
    }
}

/// Says in plain words why a number cannot be right.
fn within(kind: Kind, value: f64) -> Result<(), String> {
    let (low, high) = kind.possible();
    if kind.is_possible(value) {
        return Ok(());
    }
    let unit = kind.unit();
    Err(say!("{} must be between {low} and {high} {unit}.", kind.name()).replace(" .", "."))
}

impl Entry {
    /// The day on the clock of the person.
    pub fn day(&self) -> NaiveDate {
        paceborne_train::day_at(self.at_ms, self.offset_min)
    }

    /// Minutes after midnight on the clock of the person.
    pub fn clock(&self) -> u32 {
        (self.at_ms.div_euclid(60_000) + i64::from(self.offset_min)).rem_euclid(1440) as u32
    }

    /// Refuses what cannot be true, so that a slip of the finger does not end up in a trend.
    pub fn check(&self) -> Result<(), String> {
        match &self.item {
            Item::Water(d) if !(1.0..=5000.0).contains(&d.ml) => Err("One drink is between 1 ml and 5 litres.".into()),
            Item::Meal(e) => e.check(),
            Item::Weight(w) => {
                within(Kind::Weight, w.kg)?;
                w.fat.map_or(Ok(()), |f| within(Kind::BodyFat, f))
            }
            Item::Measure(m) if !(5.0..=300.0).contains(&m.cm) => Err("A measure is between 5 and 300 cm.".into()),
            Item::Glucose(g) => within(Kind::Glucose, g.mmol),
            Item::Pressure(p) => p.check(),
            Item::Vital(v) => within(v.vital, v.value),
            Item::Mood(m) if !(1..=5).contains(&m.mood) || m.stress.is_some_and(|s| !(1..=5).contains(&s)) => {
                Err("Choose a value from 1 to 5.".into())
            }
            Item::Symptom(s) if s.name.trim().is_empty() => Err("Name the symptom.".into()),
            _ => Ok(()),
        }
    }

    /// The values that also belong to the day view and to the trends.
    pub fn readings(&self) -> Vec<Reading> {
        let one = |kind, value, value2| Reading {
            kind,
            start_ms: self.at_ms,
            end_ms: self.at_ms,
            value,
            value2,
            source: SOURCE.into(),
            origin: ORIGIN.into(),
            device: String::new(),
            record: self.id.clone(),
        };
        match &self.item {
            Item::Water(d) => vec![one(Kind::Water, d.water_ml() / 1000.0, None)],
            Item::Meal(e) => e.nutrients().kcal.map(|k| one(Kind::Food, k, None)).into_iter().collect(),
            Item::Weight(w) => {
                let fat = w.fat.map(|f| one(Kind::BodyFat, f, None));
                std::iter::once(one(Kind::Weight, w.kg, None)).chain(fat).collect()
            }
            Item::Glucose(g) => vec![one(Kind::Glucose, g.mmol, None)],
            Item::Pressure(p) => vec![one(Kind::BloodPressure, p.upper, Some(p.lower))],
            Item::Vital(v) => vec![one(v.vital, v.value, None)],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const HOUR: i64 = 3_600_000;

    pub fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    /// An entry at an hour of a day in UTC.
    pub fn at(day: &str, hour: i64, item: Item) -> Entry {
        let at_ms = date(day).and_time(chrono::NaiveTime::MIN).and_utc().timestamp_millis() + hour * HOUR;
        Entry { id: format!("{day}-{hour}"), at_ms, offset_min: 0, note: String::new(), item }
    }

    #[test]
    fn every_kind_is_stored_by_its_word() {
        let items = [
            Item::Water(water::Drink::new(250.0)),
            Item::Weight(body::Weighing { kg: 70.5, fat: Some(20.0) }),
            Item::Pressure(pressure::Pressure { upper: 124.0, lower: 78.0, pulse: Some(61) }),
            Item::Note(record::Page::default()),
            Item::Vital(record::Vital { vital: Kind::Oxygen, value: 97.0 }),
        ];
        for item in items {
            let e = at("2026-03-01", 9, item);
            let text = serde_json::to_string(&e).unwrap();
            assert!(text.contains(&format!("\"kind\":\"{}\"", e.item.kind())), "{text}");
            assert!(Item::KINDS.contains(&e.item.kind()));
            assert_eq!(serde_json::from_str::<Entry>(&text).unwrap(), e);
            assert_eq!(e.check(), Ok(()));
        }
    }

    #[test]
    fn a_slip_of_the_finger_is_refused() {
        let weight = |kg| at("2026-03-01", 9, Item::Weight(body::Weighing { kg, fat: None })).check();
        assert_eq!(weight(705.0).unwrap_err(), "Weight must be between 2 and 500 kg.");
        assert!(weight(f64::NAN).is_err() && weight(70.5).is_ok());
        let mood = Item::Mood(mood::Mood { mood: 9, ..mood::Mood::default() });
        assert!(at("2026-03-01", 9, mood).check().is_err());
    }

    #[test]
    fn a_breakfast_stays_a_breakfast_after_a_flight() {
        let mut e = at("2026-03-01", 23, Item::Water(water::Drink::new(200.0)));
        e.offset_min = 9 * 60;
        assert_eq!((e.day(), e.clock()), (date("2026-03-02"), 8 * 60));
    }
}
