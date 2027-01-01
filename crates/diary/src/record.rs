// SPDX-License-Identifier: Apache-2.0
//! Health records that a person types in, pages of a journal, and single vital signs.

use crate::Keep;
use chrono::NaiveDate;
use paceborne_health::Kind;
use paceborne_words::{say, Dated};
use serde::{Deserialize, Serialize};

/// A page of the journal. The text is in the note of the entry.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub title: String,
    /// The question that it answers, when one was chosen.
    pub prompt: String,
}

pub const PROMPTS: [&str; 12] = [
    "What went well today?",
    "What took more strength than you thought?",
    "Who did you enjoy being with?",
    "What would you like to do again tomorrow?",
    "What can wait until next week?",
    "Where in your body do you feel the day?",
    "What did you learn about yourself this week?",
    "What are you looking forward to?",
    "What helped you last time you felt like this?",
    "Which small thing made you smile?",
    "What would you tell a friend in your place?",
    "When did you feel most awake today?",
];

/// Any value measured by hand, such as a resting heart rate or a temperature.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vital {
    pub vital: Kind,
    pub value: f64,
}

/// The kinds that can be entered this way. The others have an entry of their own.
pub const VITALS: [Kind; 7] = [
    Kind::RestingHeart,
    Kind::Oxygen,
    Kind::BodyTemperature,
    Kind::Breathing,
    Kind::Hrv,
    Kind::Vo2Max,
    Kind::SkinTemperature,
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "kebab-case")]
pub enum What {
    Vaccination {
        /// `2 of 3`, or empty.
        #[serde(default)]
        dose: String,
        #[serde(default)]
        product: String,
        #[serde(default)]
        lot: String,
        /// When the next one is due.
        #[serde(default)]
        again: Option<NaiveDate>,
    },
    Allergy {
        #[serde(default)]
        reaction: String,
    },
    Condition {
        #[serde(default)]
        until: Option<NaiveDate>,
    },
    Operation,
    Visit {
        #[serde(default)]
        with: String,
        /// Questions to ask, one a line.
        #[serde(default)]
        questions: String,
    },
    Lab {
        value: f64,
        unit: String,
        /// The range that the laboratory printed beside it.
        #[serde(default)]
        low: Option<f64>,
        #[serde(default)]
        high: Option<f64>,
    },
    /// Somebody to call in an emergency.
    Contact {
        phone: String,
    },
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub day: Option<NaiveDate>,
    #[serde(default)]
    pub note: String,
    /// It is on the emergency card.
    #[serde(default)]
    pub emergency: bool,
    #[serde(flatten)]
    pub what: What,
}

impl Keep for Record {
    const KIND: &'static str = "record";
    fn id(&self) -> &str {
        &self.id
    }
}

impl Record {
    pub fn group(&self) -> &'static str {
        match self.what {
            What::Vaccination { .. } => "Vaccinations",
            What::Allergy { .. } => "Allergies",
            What::Condition { .. } => "Conditions",
            What::Operation => "Operations",
            What::Visit { .. } => "Visits",
            What::Lab { .. } => "Laboratory values",
            What::Contact { .. } => "Emergency contacts",
            What::Other => "Other",
        }
    }

    /// The day and what is written with it, in a line.
    pub fn detail(&self) -> String {
        let written = |d: NaiveDate| d.said("%-d %B %Y");
        let own = match &self.what {
            What::Vaccination { dose, product, again, .. } => {
                let again = again.map(|d| say!("next {}", written(d))).unwrap_or_default();
                [dose.clone(), product.clone(), again]
                    .into_iter()
                    .filter(|p| !p.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ")
            }
            What::Allergy { reaction } => reaction.clone(),
            What::Condition { until: Some(d) } => say!("until {}", written(*d)),
            What::Visit { with, .. } => with.clone(),
            What::Lab { .. } => self.lab_text().unwrap_or_default(),
            What::Contact { phone } => phone.clone(),
            _ => String::new(),
        };
        let day = self.day.map(written).unwrap_or_default();
        [day, own].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
    }

    /// Where a laboratory value lies in the range on the paper. No judgement of our own.
    pub fn lab_text(&self) -> Option<String> {
        let What::Lab { value, unit, low, high } = &self.what else { return None };
        let place = match (low, high) {
            (Some(l), _) if value < l => "below the range of the laboratory",
            (_, Some(h)) if value > h => "above the range of the laboratory",
            (None, None) => return Some(say!("{value} {unit}")),
            _ => "in the range of the laboratory",
        };
        Some(say!("{value} {unit}, {place}"))
    }
}

/// Vaccinations that are due within `days`, the next one first.
pub fn due(records: &[Record], today: NaiveDate, days: i64) -> Vec<(&Record, NaiveDate)> {
    let mut out: Vec<(&Record, NaiveDate)> = records
        .iter()
        .filter_map(|r| match r.what {
            What::Vaccination { again: Some(day), .. } if (day - today).num_days() <= days => Some((r, day)),
            _ => None,
        })
        // A later one of the same name has answered it.
        .filter(|(r, day)| {
            !records.iter().any(|o| {
                matches!(o.what, What::Vaccination { .. })
                    && o.title == r.title
                    && o.id != r.id
                    && o.day.is_some_and(|d| d > r.day.unwrap_or(*day))
            })
        })
        .collect();
    out.sort_by_key(|d| d.1);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::date;

    fn record(id: &str, day: &str, what: What) -> Record {
        let (id, title) = (id.into(), "Tetanus".into());
        Record { id, title, day: Some(date(day)), note: String::new(), emergency: false, what }
    }

    fn shot(again: Option<&str>) -> What {
        What::Vaccination { dose: String::new(), product: String::new(), lot: String::new(), again: again.map(date) }
    }

    #[test]
    fn records_are_read_back() {
        let lab = What::Lab { value: 5.9, unit: "mmol/l".into(), low: Some(3.0), high: Some(5.2) };
        for r in [
            record("a", "2026-01-01", lab),
            record("b", "2026-01-01", shot(None)),
            record("c", "2026-01-01", What::Other),
        ] {
            let text = serde_json::to_string(&r).unwrap();
            assert_eq!(serde_json::from_str::<Record>(&text).unwrap(), r, "{text}");
        }
        let short = r#"{"id":"x","title":"Nuts","what":"allergy"}"#;
        assert_eq!(serde_json::from_str::<Record>(short).unwrap().group(), "Allergies");
    }

    #[test]
    fn lab_values_are_only_placed() {
        let lab =
            |value| record("a", "2026-01-01", What::Lab { value, unit: "g/l".into(), low: Some(3.0), high: None });
        assert_eq!(lab(2.0).lab_text().unwrap(), "2 g/l, below the range of the laboratory");
        assert_eq!(lab(4.0).lab_text().unwrap(), "4 g/l, in the range of the laboratory");
        assert_eq!(record("b", "2026-01-01", What::Other).lab_text(), None);
    }

    #[test]
    fn the_next_vaccination() {
        let all =
            [record("a", "2016-01-01", shot(Some("2026-01-01"))), record("b", "2025-12-01", shot(Some("2035-12-01")))];
        assert!(due(&all, date("2026-01-10"), 60).is_empty());
        assert_eq!(due(&all[..1], date("2026-01-10"), 60).len(), 1);
    }
}
