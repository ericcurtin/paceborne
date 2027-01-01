// SPDX-License-Identifier: Apache-2.0
//! Records from a file of a clinic or a laboratory: what is in it, and what of it to keep.

use super::SaveButton;
use crate::{
    model::{today, App, Screen},
    screens::{
        connect::FromClinics,
        daily::{data::Daily, look::FromPhoto, parts::Field, Page},
    },
    system,
    ui::{
        icons::Icon,
        parts::{Empty, Head, Row, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_coach::chat::Photo;
use paceborne_diary::{
    clinic::{looks_like_one, read, Found},
    record::{Record, What},
    sheet,
};
use paceborne_files::pdf;
use std::rc::Rc;

/// What the last file held, until it is kept or left.
static FOUND: GlobalSignal<Option<Rc<Found>>> = Signal::global(|| None);

/// A file that was left without saving does not come back.
pub fn forget() {
    *FOUND.write() = None;
}

const LONGEST: u64 = 64 << 20;

/// Takes the files that hold health records, and gives back the others.
pub fn take(app: App, files: Vec<Option<String>>) -> Vec<Option<String>> {
    let mut rest = Vec::new();
    let mut all: Option<Found> = None;
    for file in files {
        let small = file.as_ref().filter(|f| std::fs::metadata(f).is_ok_and(|m| m.len() < LONGEST));
        let bytes = small.and_then(|f| std::fs::read(f).ok()).unwrap_or_default();
        let is_pdf = pdf::is_one(&bytes);
        let text = std::str::from_utf8(&bytes).ok().filter(|t| !is_pdf && looks_like_one(t));
        if !is_pdf && text.is_none() {
            rest.push(file);
            continue;
        }
        if let Some(copy) = file.as_ref().filter(|_| system::IS_ANDROID) {
            let _ = std::fs::remove_file(copy);
        }
        let new = match text {
            Some(text) => read(text, today()).unwrap_or_default(),
            None => match sheet_of(&bytes) {
                Ok(found) => found,
                Err(why) => {
                    app.warn(why);
                    continue;
                }
            },
        };
        if all.as_ref().is_some_and(|a| a.is_sheet || new.is_sheet) {
            app.warn("Open the sheets of a laboratory one after the other, so that each keeps its own day.");
            continue;
        }
        let old = all.get_or_insert_default();
        old.is_sheet = new.is_sheet;
        if old.person.is_empty() {
            old.person = new.person;
        } else if !new.person.is_empty() && new.person != old.person {
            app.warn("The files are about different people. Open them one after the other.");
            return rest;
        }
        old.records.extend(new.records);
        old.medicines.extend(new.medicines);
        old.left_out += new.left_out;
    }
    if let Some(found) = all {
        *FOUND.write() = Some(Rc::new(found));
        app.open(Screen::Daily(Page::Clinic));
    }
    rest
}

fn sheet_of(bytes: &[u8]) -> Result<Found, &'static str> {
    let text = pdf::text(bytes).map_err(|why| match why {
        pdf::Refused::Locked => "This PDF has a password. Save a copy without one, then open that.",
        pdf::Refused::NoText | pdf::Refused::NotOne => {
            "This PDF holds no text that can be read. It is most likely a picture of the paper."
        }
    })?;
    sheet::read(&text, today()).ok_or("No laboratory values were found in this PDF.")
}

/// What stands on the sheet, to compare it.
fn as_printed(r: &Record) -> String {
    let What::Lab { value, unit, low, high } = &r.what else { return r.note.clone() };
    let range = match (low, high) {
        (Some(l), Some(h)) => format!(", range {l} to {h}"),
        (Some(l), None) => format!(", range from {l}"),
        (None, Some(h)) => format!(", range up to {h}"),
        (None, None) => String::new(),
    };
    format!("{value} {unit}").trim_end().to_string() + &range
}

/// The names of a group in the order of the file, each once.
fn names(all: impl Iterator<Item = String>) -> String {
    let mut out: Vec<String> = Vec::new();
    for n in all {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    let more = out.len().saturating_sub(6);
    out.truncate(6);
    let list = out.join(", ");
    if more > 0 {
        format!("{list} and {more} more")
    } else {
        list
    }
}

#[component]
pub fn ClinicPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut off = use_signal(Vec::<String>::new);
    let mut day = use_signal(String::new);
    use_effect(move || {
        let first = FOUND.read().as_ref().and_then(|f| f.records.first()?.day);
        day.set(first.map(|d| d.to_string()).unwrap_or_default());
        off.set(Vec::new());
    });
    let Some(found) = FOUND.read().clone() else {
        return rsx! {
            Head { title: "From a clinic" }
            section { class: "card form",
                p { "Many clinics, insurers and patient portals can give you your records as a file. Paceborne reads files in the format FHIR, which end in .json or .ndjson." }
                p { class: "muted", "Vaccinations, allergies, conditions, operations, visits, laboratory values and medicines are taken over. You see what is in the file before anything is kept. It stays on this device." }
                p { class: "muted", "From a laboratory you can also choose the sheet with your results as a PDF. The values are read on this device, and you compare them with the sheet." }
                button { class: "button lamp full", onclick: move |_| system::act("pick"), "Choose a file" }
            }
            FromClinics {}
            FromPhoto { what: Photo::Sheet, title: "Photo of a laboratory sheet", onread: move |t: String| match sheet::read(&t, today()) {
                Some(found) => *FOUND.write() = Some(Rc::new(Found { by_model: true, ..found })),
                None => app.warn("No laboratory values were found in this photo."),
            } }
        };
    };
    if found.is_sheet {
        return rsx! { SheetPage { found, day, off } };
    }
    let diary = daily.diary.read();
    let new: Vec<_> = found.records.iter().filter(|r| !diary.records.iter().any(|o| o.id == r.id)).cloned().collect();
    let pills: Vec<_> =
        found.medicines.iter().filter(|m| !diary.medicines.iter().any(|o| o.id == m.id)).cloned().collect();
    let here = found.records.len() + found.medicines.len() - new.len() - pills.len();
    let mut groups: Vec<(&'static str, usize, String)> = Vec::new();
    for r in &new {
        if !groups.iter().any(|g| g.0 == r.group()) {
            let list: Vec<_> = new.iter().filter(|o| o.group() == r.group()).collect();
            groups.push((r.group(), list.len(), names(list.iter().map(|r| r.title.clone()))));
        }
    }
    if !pills.is_empty() {
        groups.push(("Medicines", pills.len(), names(pills.iter().map(|m| m.name.clone()))));
    }
    let has_pills = !pills.is_empty();
    let nothing = groups.is_empty();
    let save = move |()| {
        let off = off.peek().clone();
        let records: Vec<_> = new.iter().filter(|r| !off.iter().any(|o| o == r.group())).cloned().collect();
        let pills = if off.iter().any(|o| o == "Medicines") { Vec::new() } else { pills.clone() };
        if daily.keep_all(&records) && daily.keep_all(&pills) {
            app.say(format!("{} records added", records.len() + pills.len()));
            app.back();
            *FOUND.write() = None;
        }
    };
    rsx! {
        Head { title: "From a clinic" }
        if !found.person.is_empty() { p { class: "note", "The file is about {found.person}." } }
        if nothing {
            section { class: "card",
                Empty { icon: Icon::Info, title: "Nothing new in this file", text: if here > 0 { "Everything that can be kept from it is here already." } else { "It holds no records that have a place here." } }
            }
        } else {
            div { class: "rows",
                for (name, count, text) in groups {
                    Switch { key: "{name}", title: format!("{name}: {count}"), text, on: !off.read().iter().any(|o| o == name), onchange: move |on| off.with_mut(|o| { o.retain(|n| n != name); if !on { o.push(name.into()); } }) }
                }
            }
            if has_pills { p { class: "fine", "Medicines come without times. Open each one and set when you take it. Until then nothing is planned and nothing reminds you." } }
            SaveButton { onclick: save }
        }
        if here > 0 && !nothing { p { class: "fine", "{here} are here already and stay as they are." } }
        if found.left_out > 0 { p { class: "fine", "Left out: {found.left_out}. Other kinds, taken back by the clinic, or without a name or a value." } }
        div { class: "rows", Row { icon: Icon::Download, title: "Choose another file", onclick: move |()| system::act("pick") } }
    }
}

/// Every value by itself, because a paper is read less surely than a file.
#[component]
fn SheetPage(found: Rc<Found>, day: Signal<String>, off: Signal<Vec<String>>) -> Element {
    let mut off = off;
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let on = day.read().trim().parse().ok();
    let all = sheet::dated(&found.records, on);
    let diary = daily.diary.read();
    let new: Vec<Record> = all.into_iter().filter(|r| !diary.records.iter().any(|o| o.id == r.id)).collect();
    let here = found.records.len() - new.len();
    let shown: Vec<_> = new.iter().map(|r| (r.id.clone(), r.title.clone(), as_printed(r))).collect();
    let nothing = new.is_empty();
    // A value that is switched off stays off on another day.
    let key = |title: &str, text: &str| format!("{title} {text}");
    let save = move |()| {
        let typed = day.peek().trim().to_string();
        if !typed.is_empty() && on.is_none() {
            return app.warn("Type a day as 2026-01-31.");
        }
        let off = off.peek().clone();
        let records: Vec<_> = new.iter().filter(|r| !off.contains(&key(&r.title, &as_printed(r)))).cloned().collect();
        if records.is_empty() {
            return app.warn("Every value is switched off.");
        }
        if daily.keep_all(&records) {
            app.say(if records.len() == 1 {
                "1 value added".into()
            } else {
                format!("{} values added", records.len())
            });
            app.back();
            *FOUND.write() = None;
        }
    };
    rsx! {
        Head { title: "From a laboratory" }
        p { class: "note", "Compare each value with the sheet before you save. Switch off what is wrong and type it in by hand." }
        if found.by_model { p { class: "note", "A language model copied these values from the photo. It can read a number wrong or make one up." } }
        section { class: "card form",
            Field { label: "Day the sample was taken", kind: "date", value: day }
        }
        if nothing {
            section { class: "card", Empty { icon: Icon::Info, title: "Nothing new on this sheet", text: "Its values are here already." } }
        } else {
            div { class: "rows",
                for (id, title, text) in shown {
                    Switch { key: "{id}", title: title.clone(), text: text.clone(), on: !off.read().contains(&key(&title, &text)), onchange: move |on| off.with_mut(|o| { let key = key(&title, &text); o.retain(|n| *n != key); if !on { o.push(key); } }) }
                }
            }
            SaveButton { onclick: save }
        }
        if here > 0 && !nothing { p { class: "fine", "{here} are here already and stay as they are." } }
        if found.left_out > 0 { p { class: "fine", if found.left_out == 1 { "One line could not be read for certain and is left out." } else { "{found.left_out} lines could not be read for certain and are left out." } " Look for them on the sheet." } }
        div { class: "rows", Row { icon: Icon::Download, title: "Choose another file", onclick: move |()| system::act("pick") } }
    }
}
