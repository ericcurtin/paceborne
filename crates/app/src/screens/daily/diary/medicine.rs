// SPDX-License-Identifier: Apache-2.0
//! Medicines: what is due, what was taken and what is left.

use super::SaveButton;
use crate::{
    model::{day_name, today, App},
    screens::daily::{
        data::{clock, now, number, Daily},
        open,
        parts::{Area, Choice, DayPick, Field},
        sleep::{minute_of, time_field, WeekdayPick},
        Page,
    },
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Stat},
    },
};
use chrono::{Days, NaiveDate, Timelike as _, Weekday};
use dioxus::prelude::*;
use paceborne_diary::{
    medicine::{self, Dose, Due, Medicine, Rhythm, State, MISSED},
    Entry, Item,
};
use paceborne_words::{rsx, say};

pub fn due_now() -> Due {
    let t = chrono::Local::now();
    Due { day: today(), minute: t.hour() * 60 + t.minute() }
}

/// The planned dose that somebody means who says that the medicine was taken: the open one nearest to the present.
pub fn meant(medicines: &[Medicine], entries: &[Entry], id: &str, day: NaiveDate) -> Option<Due> {
    let now = due_now();
    let open = |p: &medicine::Planned| p.medicine == id && !matches!(p.state, State::Taken | State::Skipped);
    let far = |p: &medicine::Planned| if day == now.day { p.due.minute.abs_diff(now.minute) } else { p.due.minute };
    medicine::day(medicines, entries, day, now).into_iter().filter(open).min_by_key(far).map(|p| p.due)
}

/// Writes down that a dose was taken or left out, and counts the pieces. It is false when that could not be stored.
pub fn answer(daily: Daily, id: &str, due: Option<Due>, taken: bool) -> bool {
    let item = Item::Dose(Dose { medicine: id.into(), due, taken });
    let at = if due.is_none_or(|d| d.day == today()) { now().0 } else { daily.moment() };
    let kept = daily.add(item, at, "");
    if kept && taken {
        count(daily, id, -1.0);
    }
    kept
}

fn count(daily: Daily, id: &str, sign: f64) {
    let medicine = daily.diary.peek().medicines.iter().find(|m| m.id == id).cloned();
    if let Some(mut m) = medicine {
        if let (Some(left), Some(pieces)) = (m.left, m.pieces) {
            m.left = Some((left + sign * pieces).max(0.0));
            daily.keep(&m);
        }
    }
}

/// Takes an answer back.
fn undo(daily: Daily, id: &str, due: Due) {
    let entry = daily.diary.peek().entries.iter().rev().find_map(|e| match &e.item {
        Item::Dose(d) if d.medicine == id && d.due == Some(due) => Some((e.id.clone(), d.taken)),
        _ => None,
    });
    if let Some((entry, taken)) = entry {
        daily.delete(&entry);
        if taken {
            count(daily, id, 1.0);
        }
    }
}

pub fn rhythm_text(m: &Medicine) -> String {
    if m.times.is_empty() && m.rhythm != Rhythm::AsNeeded {
        return "No times yet. Open it to set them.".into();
    }
    let times: Vec<String> = m.times.iter().map(|t| clock(f64::from(*t))).collect();
    let when = match &m.rhythm {
        Rhythm::Daily => "Every day".to_string(),
        Rhythm::Weekdays(days) => days.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(", "),
        Rhythm::Every(1) => "Every day".into(),
        Rhythm::Every(n) => say!("Every {n} days"),
        Rhythm::Cycle { on, off } => say!("{on} days with it, {off} days without"),
        Rhythm::AsNeeded => return say!("When needed"),
    };
    say!("{when} at {}", times.join(&say!(" and ")))
}

#[component]
pub fn MedicinesPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let diary = daily.diary.read();
    let plan = medicine::day(&diary.medicines, &diary.entries, day, due_now());
    let missed = plan.iter().any(|p| p.state == State::Missed);
    let needed: Vec<&Medicine> =
        diary.medicines.iter().filter(|m| m.rhythm == Rhythm::AsNeeded && m.is_on(day)).collect();
    let mut low: Vec<(String, u32)> = diary
        .medicines
        .iter()
        .filter_map(|m| Some((m.name.clone(), m.days_left(today())?)))
        .filter(|l| l.1 <= 10)
        .collect();
    low.sort_by_key(|l| l.1);
    rsx! {
        Head { title: "Medicines",
            button { class: "icon-button", "aria-label": "New medicine", onclick: move |_| open(app, Page::Medicine(String::new())), Glyph { icon: Icon::Plus } }
        }
        if diary.medicines.is_empty() {
            section { class: "card",
                Empty { icon: Icon::Check, title: "No medicines", text: "Write down what you take and when. The app then keeps the list and can remind you. Follow what your doctor or pharmacist said, not this app.",
                    button { class: "button lamp", onclick: move |_| open(app, Page::Medicine(String::new())), "Add a medicine" }
                }
            }
        } else {
            DayPick { day: daily.day }
            for (name, days) in low { p { key: "{name}", class: "care", Glyph { icon: Icon::Alert, size: 20 } if days == 0 { "{name} is used up today." } else { "{name} is enough for {days} more days." } } }
            div { class: "columns",
                div {
                    section { class: "rows entries",
                        if plan.is_empty() { p { class: "row muted", "Nothing is planned for this day." } }
                        for p in plan {
                            div { key: "{p.medicine}{p.due.minute}", class: "row dose",
                                span { class: "badge", b { "{clock(f64::from(p.due.minute))}" } }
                                span { class: "row-text", b { "{p.name}" }
                                    span { "{p.dose}" match p.state { State::Taken => ", taken", State::Skipped => ", left out", State::Missed => ", not answered", State::Now => ", due now", State::Later => "" } }
                                }
                                if matches!(p.state, State::Taken | State::Skipped) {
                                    span { class: if p.state == State::Taken { "done-mark" } else { "done-mark off" }, "aria-hidden": "true", Glyph { icon: if p.state == State::Taken { Icon::Check } else { Icon::Close }, size: 20 } }
                                    button { class: "text-button", "aria-label": "Take back the answer for {p.name}", onclick: { let id = p.medicine.clone(); move |_| undo(daily, &id, p.due) }, "Undo" }
                                } else {
                                    button { class: "text-button", "aria-label": "Leave out {p.name}", onclick: { let id = p.medicine.clone(); move |_| { answer(daily, &id, Some(p.due), false); } }, "Skip" }
                                    button { class: "button small", "aria-label": "{p.name} taken", onclick: { let id = p.medicine.clone(); move |_| { answer(daily, &id, Some(p.due), true); } }, "Take" }
                                }
                            }
                        }
                    }
                    if missed { p { class: "note", "{MISSED}" } }
                    if !needed.is_empty() {
                        section {
                            div { class: "section-head sub", h2 { "When needed" } }
                            div { class: "rows",
                                for m in needed {
                                    div { key: "{m.id}", class: "row", span { class: "row-text", b { "{m.name}" } span { "{m.dose}" } }
                                        button { class: "button small second", "aria-label": "{m.name} taken now", onclick: { let id = m.id.clone(); move |_| { answer(daily, &id, None, true); } }, "Taken now" }
                                    }
                                }
                            }
                        }
                    }
                }
                section {
                    div { class: "section-head sub", h2 { "All medicines" } }
                    div { class: "rows",
                        for m in diary.medicines.iter() {
                            Row { key: "{m.id}", title: m.name.clone(), text: say!("{}. {}", m.dose, rhythm_text(m)), onclick: { let id = m.id.clone(); move |()| open(app, Page::Medicine(id.clone())) } }
                        }
                    }
                    p { class: "fine after", "This list does not check whether medicines go together. Ask your pharmacist." }
                }
            }
        }
    }
}

const RHYTHMS: [&str; 5] = ["Every day", "Some weekdays", "Every few days", "Days on and off", "When needed"];

#[component]
pub fn MedicinePage(id: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let old = use_hook(|| {
        let known = daily.diary.peek().medicines.iter().find(|m| m.id == id).cloned();
        known.unwrap_or(Medicine {
            id: String::new(),
            name: String::new(),
            dose: String::new(),
            rhythm: Rhythm::Daily,
            times: vec![8 * 60],
            from: today(),
            to: None,
            left: None,
            pieces: None,
            note: String::new(),
        })
    });
    let new = old.id.is_empty();
    let name = use_signal(|| old.name.clone());
    let dose = use_signal(|| old.dose.clone());
    let note = use_signal(|| old.note.clone());
    let (a, b) = match old.rhythm {
        Rhythm::Every(n) => (n, 7),
        Rhythm::Cycle { on, off } => (on, off),
        _ => (2, 7),
    };
    let mut kind = use_signal(|| match old.rhythm {
        Rhythm::Daily => 0usize,
        Rhythm::Weekdays(_) => 1,
        Rhythm::Every(_) => 2,
        Rhythm::Cycle { .. } => 3,
        Rhythm::AsNeeded => 4,
    });
    let mut weekdays = use_signal(|| match &old.rhythm {
        Rhythm::Weekdays(d) => d.clone(),
        _ => vec![Weekday::Mon],
    });
    let (every, off) = (use_signal(|| a.to_string()), use_signal(|| b.to_string()));
    let mut turn = use_signal(|| 0u32);
    let mut times = use_signal(|| old.times.iter().map(|t| time_field(*t)).collect::<Vec<String>>());
    let from = use_signal(|| old.from.to_string());
    let to = use_signal(|| old.to.map(|d| d.to_string()).unwrap_or_default());
    let left = use_signal(|| old.left.map(|v| v.to_string()).unwrap_or_default());
    let pieces = use_signal(|| old.pieces.map(|v| v.to_string()).unwrap_or_default());
    let kept = (!new && old.rhythm != Rhythm::AsNeeded).then(|| {
        let diary = daily.diary.read();
        medicine::kept(&old, &diary.entries, today() - Days::new(29), due_now())
    });
    let gone = (old.id.clone(), old.name.clone());
    let which = *kind.read();
    let base = old.clone();
    let save = move |()| {
        if name.peek().trim().is_empty() {
            return app.warn("Give the medicine a name.");
        }
        let whole = |s: Signal<String>| number(&s.peek()).filter(|v| (1.0..=365.0).contains(v)).map(|v| v as u32);
        let rhythm = match *kind.peek() {
            0 => Rhythm::Daily,
            1 if weekdays.peek().is_empty() => return app.warn("Choose at least one weekday."),
            1 => Rhythm::Weekdays(weekdays.peek().clone()),
            2 | 3 => match (whole(every), whole(off)) {
                (Some(n), _) if *kind.peek() == 2 => Rhythm::Every(n),
                (Some(on), Some(off)) => Rhythm::Cycle { on, off },
                _ => return app.warn("Type the number of days."),
            },
            _ => Rhythm::AsNeeded,
        };
        let mut minutes: Vec<u32> = Vec::new();
        if rhythm != Rhythm::AsNeeded {
            for t in times.peek().iter() {
                match minute_of(t) {
                    Some(m) => minutes.push(m),
                    None => return app.warn("Type every time as hours and minutes, such as 08:00."),
                }
            }
            minutes.sort_unstable();
            minutes.dedup();
            if minutes.is_empty() {
                return app.warn("Add at least one time.");
            }
        }
        let Ok(from) = from.peek().trim().parse::<NaiveDate>() else {
            return app.warn("Type the first day as 2026-01-31.");
        };
        let to = match to.peek().trim() {
            "" => None,
            t => match t.parse::<NaiveDate>() {
                Ok(d) if d >= from => Some(d),
                _ => return app.warn("The last day must come after the first."),
            },
        };
        let mut m = Medicine {
            id: base.id.clone(),
            name: name.peek().trim().into(),
            dose: dose.peek().trim().into(),
            rhythm,
            times: minutes,
            from,
            to,
            left: number(&left.peek()).filter(|v| *v >= 0.0),
            pieces: number(&pieces.peek()).filter(|v| *v > 0.0),
            note: note.peek().trim().into(),
        };
        if m.id.is_empty() {
            m.id = paceborne_store::new_id(now().0);
        }
        if m.left.is_some() && m.pieces.is_none() {
            m.pieces = Some(1.0);
        }
        if daily.keep(&m) {
            app.back();
        }
    };
    rsx! {
        Head { title: if new { "New medicine" } else { "Medicine" },
            if !new { button { class: "icon-button", "aria-label": "Delete this medicine", onclick: move |_| { daily.unkeep::<Medicine>(&gone.0, &gone.1); app.back(); }, Glyph { icon: Icon::Trash } } }
        }
        div { class: "columns",
            div {
                section { class: "card form",
                    Field { label: "Name", value: name }
                    Field { label: "One dose", value: dose, hint: "As it is on the prescription, such as 1 tablet, 50 mg" }
                }
                section { class: "card form",
                    h2 { "When" }
                    Choice { label: "How often", options: RHYTHMS.map(String::from).to_vec(), chosen: Some(which), onchange: move |i| kind.set(i) }
                    if which == 1 { WeekdayPick { label: "Weekdays", chosen: weekdays.read().clone(), onchange: move |d| weekdays.set(d) } }
                    if which == 2 { Field { label: "Every how many days", number: true, value: every } }
                    if which == 3 { div { class: "pair", Field { label: "Days with it", number: true, value: every } Field { label: "Days without", number: true, value: off } } }
                    if which != 4 {
                        for (i, t) in times.read().iter().enumerate() {
                            div { key: "{turn}-{i}", class: "with-button",
                                label { class: "field", span { "Time {i + 1}" } input { r#type: "time", initial_value: "{t}", oninput: move |e| times.with_mut(|l| if let Some(t) = l.get_mut(i) { *t = e.value() }) } }
                                button { class: "icon-button", "aria-label": "Take out time {i + 1}", onclick: move |_| { turn += 1; times.with_mut(|l| { l.remove(i); }) }, Glyph { icon: Icon::Trash, size: 20 } }
                            }
                        }
                        button { class: "button small second", onclick: move |_| times.with_mut(|l| l.push("20:00".into())), Glyph { icon: Icon::Plus, size: 18 } "Another time" }
                    }
                }
            }
            div {
                if let Some(k) = kept.filter(|k| k.planned > 0) {
                    section { class: "card",
                        h2 { "The last 30 days" }
                        dl { class: "stats",
                            Stat { name: "Taken", value: "{k.taken}", unit: "of {k.planned}" }
                            Stat { name: paceborne_words::meant("Left out (medicine)"), value: "{k.skipped}" }
                            Stat { name: "Not answered", value: "{k.missed}" }
                        }
                    }
                }
                section { class: "card form",
                    div { class: "pair",
                        Field { label: "First day", kind: "date", value: from }
                        Field { label: "Last day, if any", kind: "date", value: to }
                        Field { label: "Pieces left", number: true, value: left }
                        Field { label: "Pieces in one dose", number: true, value: pieces }
                    }
                    p { class: "fine", "With the pieces the app can say when the packet runs out." }
                    Area { label: "Note", value: note }
                }
                SaveButton { onclick: save }
                if !new { p { class: "fine", "From today back: {day_name(old.from)} was the first day." } }
            }
        }
    }
}
