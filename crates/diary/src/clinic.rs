// SPDX-License-Identifier: Apache-2.0
//! Records from a file that a clinic or a health insurer gives out: JSON after the open standard
//! HL7 FHIR, release 4 (https://hl7.org/fhir/R4/). It is one resource, a bundle of them, or one a
//! line. What is unclear is left out and counted. Nothing is guessed.

use crate::{
    medicine::{Medicine, Rhythm},
    record::{Record, What},
};
use chrono::NaiveDate;
use paceborne_words::say;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Whom the file is about, as it is written there.
    pub person: String,
    pub records: Vec<Record>,
    /// Without times, because only the person knows them.
    pub medicines: Vec<Medicine>,
    /// Entries of a kind that has no place here, or without a name or a value.
    pub left_out: usize,
    /// The values were read from the paper of a laboratory, so somebody has to compare them with it.
    pub is_sheet: bool,
    /// A language model copied them from a photo.
    pub by_model: bool,
}

const NOTE: &str = "From a clinic file.";

pub fn looks_like_one(text: &str) -> bool {
    text.trim_start().starts_with('{') && text.contains("\"resourceType\"")
}

/// Nothing when it is not such a file.
pub fn read(text: &str, today: NaiveDate) -> Option<Found> {
    let mut all = Vec::new();
    if let Ok(one) = serde_json::from_str::<Value>(text) {
        spread(one, &mut all);
    } else {
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            spread(serde_json::from_str(line).ok()?, &mut all);
        }
    }
    if all.is_empty() {
        return None;
    }
    let mut found = Found::default();
    // Prescriptions often only point to the name of the medicine.
    let names: BTreeMap<String, String> = all
        .iter()
        .filter(|r| r["resourceType"] == "Medication")
        .filter_map(|r| Some((format!("Medication/{}", r["id"].as_str()?), words(&r["code"])?)))
        .collect();
    for r in &all {
        let kind = r["resourceType"].as_str().unwrap_or_default();
        match kind {
            "Patient" => found.person = person(r),
            "Medication" => {}
            _ if wrong(r) => found.left_out += 1,
            "MedicationStatement" | "MedicationRequest" => match medicine(r, &names, today) {
                Some(m) if !found.medicines.iter().any(|o| o.name == m.name && o.dose == m.dose) => {
                    found.medicines.push(m);
                }
                Some(_) => {}
                None => found.left_out += 1,
            },
            _ => {
                let new = records(kind, r);
                found.left_out += usize::from(new.is_empty());
                for n in new {
                    if !found.records.iter().any(|o| o.id == n.id) {
                        found.records.push(n);
                    }
                }
            }
        }
    }
    Some(found)
}

fn spread(value: Value, all: &mut Vec<Value>) {
    match value["resourceType"].as_str() {
        Some("Bundle") => {
            let Value::Object(mut bundle) = value else { return };
            let Some(Value::Array(entries)) = bundle.remove("entry") else { return };
            for mut e in entries {
                spread(e["resource"].take(), all);
            }
        }
        Some(_) => all.push(value),
        None => {}
    }
}

/// Entered in error, not done, or ruled out.
fn wrong(r: &Value) -> bool {
    let bad = |s: &str| {
        matches!(s, "entered-in-error" | "not-done" | "cancelled" | "refuted" | "draft" | "registered" | "planned")
    };
    r["status"].as_str().is_some_and(bad)
        || r["verificationStatus"]["coding"]
            .as_array()
            .is_some_and(|c| c.iter().any(|c| c["code"].as_str().is_some_and(bad)))
}

/// The words of a coded thing: its own text, or the first name of a code.
fn words(v: &Value) -> Option<String> {
    let coded = || v["coding"].as_array()?.iter().find_map(|c| c["display"].as_str());
    v["text"].as_str().or_else(coded).map(str::trim).filter(|t| !t.is_empty()).map(String::from)
}

fn person(r: &Value) -> String {
    let name = &r["name"][0];
    if let Some(text) = name["text"].as_str() {
        return text.trim().into();
    }
    let given = name["given"].as_array().into_iter().flatten().filter_map(Value::as_str);
    given.chain(name["family"].as_str()).collect::<Vec<_>>().join(" ")
}

/// The first of these times. A year or a month alone is no day, so it is given back as text.
fn when(r: &Value, names: &[&str]) -> (Option<NaiveDate>, Option<String>) {
    let found = names.iter().find_map(|n| {
        let v = &r[*n];
        v.as_str().or_else(|| v["start"].as_str())
    });
    let Some(text) = found else { return (None, None) };
    match text.get(..10).and_then(|t| t.parse().ok()) {
        Some(day) => (Some(day), None),
        None => (None, Some(say!("Date: {text}."))),
    }
}

fn day(r: &Value, name: &str) -> Option<NaiveDate> {
    when(r, &[name]).0
}

fn id(kind: &str, r: &Value, title: &str) -> String {
    match r["id"].as_str() {
        Some(id) => format!("clinic-{kind}-{id}"),
        None => format!(
            "clinic-{kind}-{title}-{}",
            r["effectiveDateTime"].as_str().or(r["recordedDate"].as_str()).unwrap_or_default()
        ),
    }
}

fn records(kind: &str, r: &Value) -> Vec<Record> {
    let one = |title: Option<String>, times: &[&str], what: What, more: Option<String>| -> Vec<Record> {
        let Some(title) = title else { return Vec::new() };
        let (day, vague) = when(r, times);
        let note = [more, vague, Some(NOTE.into())].into_iter().flatten().collect::<Vec<_>>().join(" ");
        vec![Record { id: id(kind, r, &title), title, day, note, emergency: false, what }]
    };
    match kind {
        "Immunization" => {
            let dose = &r["protocolApplied"][0];
            let count = |n: &str| {
                dose[format!("{n}PositiveInt")]
                    .as_u64()
                    .map(|n| n.to_string())
                    .or_else(|| dose[format!("{n}String")].as_str().map(String::from))
            };
            let dose = match (count("doseNumber"), count("seriesDoses")) {
                (Some(n), Some(of)) => say!("{n} of {of}"),
                (Some(n), None) => n,
                _ => String::new(),
            };
            let lot = r["lotNumber"].as_str().unwrap_or_default().into();
            let product = r["manufacturer"]["display"].as_str().unwrap_or_default().into();
            one(
                words(&r["vaccineCode"]),
                &["occurrenceDateTime"],
                What::Vaccination { dose, product, lot, again: None },
                None,
            )
        }
        "AllergyIntolerance" => {
            let shown = r["reaction"].as_array().into_iter().flatten();
            let shown = shown.flat_map(|r| r["manifestation"].as_array().into_iter().flatten()).filter_map(words);
            let reaction = shown.collect::<Vec<_>>().join(", ");
            one(words(&r["code"]), &["onsetDateTime", "recordedDate"], What::Allergy { reaction }, state(r))
        }
        "Condition" => {
            let until = day(r, "abatementDateTime");
            let times = ["onsetDateTime", "onsetPeriod", "recordedDate"];
            one(words(&r["code"]), &times, What::Condition { until }, state(r).filter(|_| until.is_none()))
        }
        "Procedure" => one(words(&r["code"]), &["performedDateTime", "performedPeriod"], What::Operation, None),
        "Encounter" => {
            let why = words(&r["reasonCode"][0]).or_else(|| words(&r["type"][0]));
            let with = r["participant"][0]["individual"]["display"].as_str();
            let with = with.or_else(|| r["serviceProvider"]["display"].as_str()).unwrap_or_default().into();
            one(why, &["period"], What::Visit { with, questions: String::new() }, None)
        }
        "Observation" => observation(r),
        _ => Vec::new(),
    }
}

/// Whether it is over, as the clinic wrote it.
fn state(r: &Value) -> Option<String> {
    let code = r["clinicalStatus"]["coding"][0]["code"].as_str()?;
    matches!(code, "resolved" | "inactive" | "remission").then(|| say!("The clinic calls it {code}."))
}

fn observation(r: &Value) -> Vec<Record> {
    let lab = r["category"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| c["coding"].as_array().is_some_and(|c| c.iter().any(|c| c["code"] == "laboratory")));
    if !lab {
        return Vec::new();
    }
    let (day, vague) = when(r, &["effectiveDateTime", "effectivePeriod", "effectiveInstant", "issued"]);
    let main = words(&r["code"]);
    let one = |title: String, v: &Value, id: String| -> Option<Record> {
        let q = &v["valueQuantity"];
        let unit = q["unit"].as_str().or(q["code"].as_str()).unwrap_or_default().to_string();
        // A range counts only in the unit of the value.
        let limit = |n: &str| {
            let l = &v["referenceRange"][0][n];
            let same = l["unit"].as_str().or(l["code"].as_str()).is_none_or(|u| u == unit);
            l["value"].as_f64().filter(|_| same)
        };
        let mut words_of = words(&v["valueCodeableConcept"]).or_else(|| v["valueString"].as_str().map(String::from));
        let what = match (q["value"].as_f64(), q["comparator"].as_str()) {
            (Some(value), None) => What::Lab { value, low: limit("low"), high: limit("high"), unit },
            // "Less than 5" is not 5.
            (Some(value), Some(sign)) => {
                words_of = Some(format!("{sign} {value} {unit}").trim().into());
                What::Other
            }
            _ if words_of.is_some() => What::Other,
            _ => return None,
        };
        let result = words_of.map(|w| say!("Result: {w}."));
        let note = [result, vague.clone(), Some(NOTE.into())].into_iter().flatten().collect::<Vec<_>>().join(" ");
        Some(Record { id, title, day, note, emergency: false, what })
    };
    let first = main.clone().and_then(|t| one(t.clone(), r, id("Observation", r, &t)));
    let parts = r["component"].as_array().into_iter().flatten().enumerate().filter_map(|(i, c)| {
        let title = words(&c["code"])?;
        let id = format!("{}-{i}", id("Observation", r, &title));
        one(title, c, id)
    });
    first.into_iter().chain(parts).collect()
}

/// Only what is taken now.
fn medicine(r: &Value, names: &BTreeMap<String, String>, today: NaiveDate) -> Option<Medicine> {
    if r["status"].as_str() != Some("active") {
        return None;
    }
    let link = &r["medicationReference"];
    let inside = || {
        let id = link["reference"].as_str()?.strip_prefix('#')?;
        words(&r["contained"].as_array()?.iter().find(|c| c["id"] == id)?["code"])
    };
    let name = words(&r["medicationCodeableConcept"])
        .or_else(|| link["display"].as_str().map(String::from))
        .or_else(|| names.get(link["reference"].as_str()?).cloned())
        .or_else(inside)?;
    let dose = r["dosage"][0]["text"].as_str().or(r["dosageInstruction"][0]["text"].as_str());
    let (from, _) = when(r, &["effectiveDateTime", "effectivePeriod", "authoredOn", "dateAsserted"]);
    let to = r["effectivePeriod"]["end"].as_str().and_then(|t| t.get(..10)?.parse().ok());
    if to.is_some_and(|t: NaiveDate| t < today) {
        return None;
    }
    Some(Medicine {
        id: id("Medication", r, &name),
        name,
        dose: dose.unwrap_or_default().trim().into(),
        rhythm: Rhythm::Daily,
        times: Vec::new(),
        // The days before it is written down here are not asked about.
        from: today,
        to,
        left: None,
        pieces: None,
        note: from.map_or_else(|| NOTE.into(), |day| say!("{NOTE} Since {day}.")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::date;
    use serde_json::json;

    fn all(list: &[Value]) -> Found {
        let entry: Vec<Value> = list.iter().map(|r| json!({ "resource": r })).collect();
        let text = json!({ "resourceType": "Bundle", "type": "collection", "entry": entry }).to_string();
        assert!(looks_like_one(&text));
        read(&text, date("2026-06-01")).unwrap()
    }

    fn lab(value: Value) -> Value {
        json!({ "resourceType": "Observation", "id": "o", "status": "final", "effectiveDateTime": "2026-03-04T08:30:00+01:00",
            "category": [{ "coding": [{ "code": "laboratory" }] }], "code": { "coding": [{ "display": "Ferritin" }] },
            "valueQuantity": value, "referenceRange": [{ "low": { "value": 30, "unit": "ug/l" }, "high": { "value": 0.4, "unit": "mg/l" } }] })
    }

    #[test]
    fn laboratory_values_keep_unit_and_range() {
        let f = all(&[lab(json!({ "value": 22.5, "unit": "ug/l" }))]);
        let r = &f.records[0];
        assert_eq!(
            (r.title.as_str(), r.day, r.id.as_str()),
            ("Ferritin", Some(date("2026-03-04")), "clinic-Observation-o")
        );
        // The upper limit has another unit, so it does not count.
        assert_eq!(r.what, What::Lab { value: 22.5, unit: "ug/l".into(), low: Some(30.0), high: None });
        let less = all(&[lab(json!({ "value": 5, "unit": "ug/l", "comparator": "<" }))]);
        assert_eq!(
            (&less.records[0].what, less.records[0].note.as_str()),
            (&What::Other, "Result: < 5 ug/l. From a clinic file.")
        );
    }

    #[test]
    fn what_the_clinic_took_back_is_left_out() {
        let shot = |status: &str| {
            json!({ "resourceType": "Immunization", "id": status, "status": status, "vaccineCode": { "text": "Tetanus" },
                "occurrenceDateTime": "2019-05", "protocolApplied": [{ "doseNumberPositiveInt": 2, "seriesDosesPositiveInt": 3 }] })
        };
        let sure = json!({ "resourceType": "Condition", "id": "c", "code": { "text": "Asthma" }, "onsetDateTime": "2010-01-02",
            "verificationStatus": { "coding": [{ "code": "refuted" }] } });
        let f = all(&[shot("completed"), shot("not-done"), sure, json!({ "resourceType": "Claim" })]);
        assert_eq!((f.records.len(), f.left_out), (1, 3));
        assert_eq!((f.records[0].day, f.records[0].note.as_str()), (None, "Date: 2019-05. From a clinic file."));
        assert!(matches!(&f.records[0].what, What::Vaccination { dose, .. } if dose == "2 of 3"));
    }

    #[test]
    fn medicines_that_are_taken_now() {
        let one = |id: &str, status: &str, end: &str| {
            json!({ "resourceType": "MedicationStatement", "id": id, "status": status, "medicationReference": { "reference": "Medication/m" },
                "effectivePeriod": { "start": "2026-01-01", "end": end }, "dosage": [{ "text": "1 tablet in the morning" }] })
        };
        let name = json!({ "resourceType": "Medication", "id": "m", "code": { "text": "Levothyroxine 50 ug" } });
        let who = json!({ "resourceType": "Patient", "name": [{ "given": ["Kim"], "family": "Sample" }] });
        let f = all(&[
            who,
            one("a", "active", "2027-01-01"),
            one("b", "active", "2026-02-01"),
            one("c", "stopped", "2027-01-01"),
            name,
        ]);
        assert_eq!((f.person.as_str(), f.medicines.len(), f.left_out), ("Kim Sample", 1, 2));
        let m = &f.medicines[0];
        assert_eq!(
            (m.name.as_str(), m.dose.as_str(), &m.rhythm),
            ("Levothyroxine 50 ug", "1 tablet in the morning", &Rhythm::Daily)
        );
    }

    #[test]
    fn one_a_line_and_nonsense() {
        let a = json!({ "resourceType": "Procedure", "id": "1", "status": "completed", "code": { "text": "Knee" }, "performedPeriod": { "start": "2019-01-20" } });
        let b = json!({ "resourceType": "Encounter", "id": "2", "status": "finished", "type": [{ "text": "Yearly check" }], "period": { "start": "2025-01-10" } });
        let f = read(&format!("{a}\n{b}\n"), date("2026-06-01")).unwrap();
        assert_eq!(f.records.iter().map(|r| r.group()).collect::<Vec<_>>(), ["Operations", "Visits"]);
        for text in ["", "{", "{}", "[1]", "{\"resourceType\":\"Bundle\"}", "null\nnull"] {
            assert_eq!(read(text, date("2026-06-01")), None, "{text}");
        }
    }
}
