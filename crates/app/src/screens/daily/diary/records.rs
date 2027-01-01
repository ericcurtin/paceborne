// SPDX-License-Identifier: Apache-2.0
//! Vaccinations, allergies, visits and the like, and the card for an emergency.

use super::SaveButton;
use crate::{
    model::{today, App, Screen},
    screens::{
        connect::has_records,
        daily::{
            data::{now, number, Daily},
            open,
            parts::{Area, Choice, Field},
            Page,
        },
    },
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Switch},
    },
};
use chrono::NaiveDate;
use dioxus::prelude::*;
use paceborne_diary::{
    lab,
    record::{due, Record, What},
};
use paceborne_words::{rsx, say, t, value, Dated};
use serde::Serialize;
use serde_json::json;

const KINDS: [&str; 8] =
    ["Vaccination", "Allergy", "Condition", "Operation", "Visit", "Laboratory value", "Emergency contact", "Other"];

fn index(what: &What) -> usize {
    match what {
        What::Vaccination { .. } => 0,
        What::Allergy { .. } => 1,
        What::Condition { .. } => 2,
        What::Operation => 3,
        What::Visit { .. } => 4,
        What::Lab { .. } => 5,
        What::Contact { .. } => 6,
        What::Other => 7,
    }
}

fn written(d: NaiveDate) -> String {
    d.said("%-d %B %Y")
}

#[component]
pub fn RecordsPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let diary = daily.diary.read();
    let mut all: Vec<&Record> = diary.records.iter().collect();
    all.sort_by_key(|r| (index(&r.what), std::cmp::Reverse(r.day)));
    let mut groups: Vec<(&'static str, Vec<&Record>)> = Vec::new();
    for r in all {
        match groups.last_mut() {
            Some((name, list)) if *name == r.group() => list.push(r),
            _ => groups.push((r.group(), vec![r])),
        }
    }
    let soon = due(&diary.records, today(), 60);
    let in_store = use_hook(has_records);
    rsx! {
        Head { title: "Health records",
            button { class: "icon-button", "aria-label": "New record", onclick: move |_| open(app, Page::Record(String::new())), Glyph { icon: Icon::Plus } }
        }
        for (r, day) in soon { p { key: "{r.id}", class: "note", if day < today() { "{r.title} was due on {written(day)}." } else { "{r.title} is due on {written(day)}." } } }
        div { class: "rows",
            Row { icon: Icon::Alert, tone: "heart", title: "Emergency card", text: "What helpers should know, on one page", onclick: move |()| open(app, Page::Emergency) }
            Row { icon: Icon::Download, title: "From a clinic", text: if in_store { "A file of your records, a PDF with laboratory values, or Health Connect" } else { "A file of your records, or a PDF with laboratory values" }, onclick: move |()| { super::clinic::forget(); open(app, Page::Clinic); } }
            if !diary.records.is_empty() {
                Row { icon: Icon::Ask, title: "Ask about your data", text: "Such as when a vaccination was, or which are due", onclick: move |()| app.open(Screen::Training(crate::screens::training::Page::Ask)) }
            }
        }
        if groups.is_empty() {
            section { class: "card",
                Empty { icon: Icon::Book, title: "Nothing here yet", text: "Keep vaccinations, allergies, visits and laboratory values in one place. They stay on this device.",
                    button { class: "button lamp", onclick: move |_| open(app, Page::Record(String::new())), "Add a record" }
                }
            }
        }
        div { class: "record-groups",
            for (name, list) in groups {
                section { key: "{name}",
                    div { class: "section-head sub", h2 { "{name}" } }
                    div { class: "rows",
                        for r in list { Row { key: "{r.id}", title: r.title.clone(), text: r.detail(), onclick: { let id = r.id.clone(); move |()| open(app, Page::Record(id.clone())) } } }
                    }
                }
            }
        }
    }
}

#[component]
pub fn RecordPage(id: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let old = use_hook(|| daily.diary.peek().records.iter().find(|r| r.id == id).cloned());
    let mut kind = use_signal(|| old.as_ref().map_or(0, |r| index(&r.what)));
    let start = |f: &dyn Fn(&Record) -> String| old.as_ref().map(f).unwrap_or_default();
    let date = |d: Option<NaiveDate>| d.map(|d| d.to_string()).unwrap_or_default();
    let title = use_signal(|| start(&|r| r.title.clone()));
    let day = use_signal(|| old.as_ref().map_or_else(|| today().to_string(), |r| date(r.day)));
    let note = use_signal(|| start(&|r| r.note.clone()));
    let mut emergency = use_signal(|| old.as_ref().is_some_and(|r| r.emergency));
    // The two or three words that belong to the kind.
    let words = old.as_ref().map(|r| match &r.what {
        What::Vaccination { dose, product, lot, again } => [dose.clone(), product.clone(), lot.clone(), date(*again)],
        What::Allergy { reaction } => [reaction.clone(), String::new(), String::new(), String::new()],
        What::Condition { until } => [String::new(), String::new(), String::new(), date(*until)],
        What::Visit { with, questions } => [with.clone(), questions.clone(), String::new(), String::new()],
        What::Lab { value, unit, low, high } => {
            let n = |v: &Option<f64>| v.map(|v| v.to_string()).unwrap_or_default();
            [value.to_string(), unit.clone(), n(low), n(high)]
        }
        What::Contact { phone } => [phone.clone(), String::new(), String::new(), String::new()],
        What::Operation | What::Other => Default::default(),
    });
    let words = words.unwrap_or_default();
    let a = use_signal(|| words[0].clone());
    let b = use_signal(|| words[1].clone());
    let c = use_signal(|| words[2].clone());
    let d = use_signal(|| words[3].clone());
    let which = *kind.read();
    let known = old.as_ref().map(|r| (r.id.clone(), r.title.clone()));
    let new = known.is_none();
    let gone = known.clone().unwrap_or_default();
    let save = move |()| {
        if title.peek().trim().is_empty() {
            return app.warn("Give it a name.");
        }
        let text = |s: Signal<String>| s.peek().trim().to_string();
        let date = |s: Signal<String>| match s.peek().trim() {
            "" => Ok(None),
            t => t.parse::<NaiveDate>().map(Some).map_err(|_| ()),
        };
        let (Ok(on), Ok(later)) = (date(day), if matches!(*kind.peek(), 0 | 2) { date(d) } else { Ok(None) }) else {
            return app.warn("Type a day as 2026-01-31.");
        };
        let what = match *kind.peek() {
            0 => What::Vaccination { dose: text(a), product: text(b), lot: text(c), again: later },
            1 => What::Allergy { reaction: text(a) },
            2 => What::Condition { until: later },
            3 => What::Operation,
            4 => What::Visit { with: text(a), questions: text(b) },
            5 => match number(&a.peek()) {
                Some(value) => What::Lab { value, unit: text(b), low: number(&c.peek()), high: number(&d.peek()) },
                None => return app.warn("Type the value."),
            },
            6 if text(a).is_empty() => return app.warn("Type the phone number."),
            6 => What::Contact { phone: text(a) },
            _ => What::Other,
        };
        let id = known.clone().map_or_else(|| paceborne_store::new_id(now().0), |k| k.0);
        let r = Record { id, title: text(title), day: on, note: text(note), emergency: *emergency.peek(), what };
        if daily.keep(&r) {
            app.back();
        }
    };
    rsx! {
        Head { title: if new { "New record" } else { KINDS[which] },
            if !new { button { class: "icon-button", "aria-label": "Delete this record", onclick: move |_| { daily.unkeep::<Record>(&gone.0, &gone.1); app.back(); }, Glyph { icon: Icon::Trash } } }
        }
        if new { Choice { label: "What it is", options: KINDS.map(String::from).to_vec(), chosen: Some(which), onchange: move |i| kind.set(i) } }
        section { class: "card form",
            Field { label: ["Against what", "Against what", "Name", "What was done", "What for", "What was measured", "Name", "Name"][which], value: title }
            if which == 0 {
                div { class: "pair", Field { label: "Which dose", value: a, hint: "Such as 2 of 3" } Field { label: "Product", value: b } Field { label: "Batch number", value: c } Field { label: "Next one due", kind: "date", value: d } }
            }
            if which == 1 { Field { label: "What happens", value: a } }
            if which == 2 { Field { label: "Over since, if it is", kind: "date", value: d } }
            if which == 4 { Field { label: "With whom", value: a } Area { label: "Questions to ask, one a line", value: b, rows: 4 } }
            if which == 5 {
                div { class: "pair", Field { label: "Value", number: true, value: a } Field { label: "Unit", value: b } Field { label: "Range from", number: true, value: c } Field { label: "Range to", number: true, value: d } }
                if let Some(text) = lab::about(&title.read()) { p { class: "muted", "{text} What your value means depends on you and on the laboratory. Ask the one who ordered the test." } }
                p { class: "fine", "Take the range from the same sheet. Laboratories measure differently." }
            }
            if which == 6 { Field { label: "Phone number", kind: "tel", value: a } } else { Field { label: "Day", kind: "date", value: day } }
            Area { label: "Note", value: note }
        }
        div { class: "rows", Switch { title: "On the emergency card", text: "Helpers see it there", on: *emergency.read() || which == 6, onchange: move |on| emergency.set(on) } }
        SaveButton { onclick: save }
    }
}

/// What helpers get to see.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Card {
    name: String,
    born: Option<String>,
    parts: Vec<(&'static str, Vec<(String, String)>)>,
    calls: Vec<(String, String)>,
}

fn card(app: App, daily: Daily) -> Card {
    let profile = app.profile.read();
    let diary = daily.diary.read();
    let on: Vec<&Record> =
        diary.records.iter().filter(|r| r.emergency || matches!(r.what, What::Contact { .. })).collect();
    let part = |i: &[usize]| -> Vec<(String, String)> {
        on.iter()
            .filter(|r| i.contains(&index(&r.what)))
            .map(|r| {
                (
                    r.title.clone(),
                    [value(&r.detail()).into_owned(), r.note.clone()]
                        .into_iter()
                        .filter(|t| !t.is_empty())
                        .collect::<Vec<_>>()
                        .join(". "),
                )
            })
            .collect()
    };
    let medicines: Vec<(String, String)> =
        diary.medicines.iter().filter(|m| m.is_on(today())).map(|m| (m.name.clone(), m.dose.clone())).collect();
    let calls: Vec<(String, String)> = on
        .iter()
        .filter_map(|r| match &r.what {
            What::Contact { phone } => Some((r.title.clone(), phone.clone())),
            _ => None,
        })
        .collect();
    Card {
        name: if profile.name.is_empty() { t("Name not given").into() } else { profile.name.clone() },
        born: profile.birth_year.map(|y| say!("Born in {y}")),
        parts: vec![
            (t("Allergies"), part(&[1])),
            (t("Conditions"), part(&[2, 3])),
            (t("Medicines"), medicines),
            (t("Also"), part(&[0, 4, 5, 7])),
        ],
        calls,
    }
}

/// Keeps the card on the lock screen up to date, or takes it away.
pub fn follow(app: App, daily: Daily) {
    let mut last = use_signal(|| None::<Option<Card>>);
    use_effect(move || {
        if !system::IS_ANDROID || *app.sample.read() || daily.known.read().is_none() {
            return;
        }
        let new = daily.settings.read().card_outside.then(|| card(app, daily));
        if last.peek().as_ref() != Some(&new) {
            system::ask(json!({ "do": "emergency", "card": new }));
            last.set(Some(new));
        }
    });
}

/// One page to hold out to somebody who helps.
#[component]
pub fn EmergencyPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let Card { name, born, parts, calls } = card(app, daily);
    let outside = daily.settings.read().card_outside;
    let show = move |yes: bool| {
        if yes && !system::has(system::NOTIFY) {
            system::request(&[system::NOTIFY]);
        }
        daily.set(|s| s.card_outside = yes);
    };
    rsx! {
        Head { title: "Emergency card" }
        section { class: "card emergency",
            h2 { "{name}" }
            if let Some(born) = born { p { "{born}" } }
            for (name, list) in parts {
                h3 { "{name}" }
                if list.is_empty() { p { class: "muted", "Nothing noted" } } else {
                    ul { class: "plain-list", for (title, text) in list { li { key: "{title}", b { "{title}" } if !text.is_empty() { " {text}" } } } }
                }
            }
            h3 { "Call" }
            if calls.is_empty() { p { class: "muted", "Nobody noted" } }
            for (name, phone) in calls { a { key: "{phone}", class: "button second full", href: "tel:{phone}", "{name}, {phone}" } }
        }
        if system::IS_ANDROID {
            div { class: "rows", Switch { title: "Show on the lock screen", text: "Anybody who holds the phone can read this card without unlocking it", on: outside, onchange: show } }
        } else {
            p { class: "fine", "The card opens only in this app. For a locked phone, also fill in the emergency information of the phone itself." }
        }
        div { class: "actions", button { class: "button second", onclick: move |_| open(app, Page::Records), "Change what is on it" } }
    }
}
