// SPDX-License-Identifier: Apache-2.0
//! What somebody writes down: the parts that every page of the diary shares, and the page of a day.

use super::{
    data::{clock_of, Daily},
    open,
    parts::{DayPick, Typed},
    sleep::{minute_of, time_field},
    Page,
};
use crate::{
    model::{midnight, today, App},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row},
    },
};
use chrono::Timelike as _;
use dioxus::prelude::*;
use paceborne_core::units::Scales;
use paceborne_diary::{glucose::MG, mood, record, Entry, Item};

pub mod clinic;
pub mod cycle;
pub mod food;
pub mod food_add;
pub mod food_own;
mod ideas;
mod looks;
pub mod medicine;
pub mod mind;
pub mod records;
pub mod say;
pub mod vitals;
pub mod water;
pub mod weight;

/// The clock now, as a time field holds it.
pub fn now_text() -> String {
    let now = chrono::Local::now();
    time_field(now.hour() * 60 + now.minute())
}

/// The moment of a new entry: the chosen day at the time in the field.
pub fn moment(daily: Daily, time: &str) -> i64 {
    let day = *daily.day.peek();
    match minute_of(time) {
        Some(_) if day == today() && time == now_text() => super::data::now().0,
        Some(m) => midnight(day) + i64::from(m) * 60_000,
        None => daily.moment(),
    }
}

/// How an entry reads in a list.
pub struct Line {
    pub icon: Icon,
    pub tone: &'static str,
    pub title: String,
    pub text: String,
}

pub fn weight_text(kg: f64, scales: Scales) -> String {
    format!("{:.1} {}", kg / scales.weight_factor(), scales.weight_unit())
}

pub fn glucose_text(mmol: f64, mg: bool) -> String {
    if mg {
        format!("{:.0} mg/dL", mmol * MG)
    } else {
        format!("{mmol:.1} mmol/L")
    }
}

pub fn line(e: &Entry, scales: Scales, names: &dyn Fn(&str) -> Option<String>) -> Line {
    let joined = |parts: Vec<String>| parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
    let (icon, tone, title, text) = match &e.item {
        Item::Water(d) => (Icon::Water, "water", d.what.name().to_string(), format!("{:.0} ml", d.ml)),
        Item::Meal(m) => {
            let from = food::amount_or_app(m);
            let kcal = m.nutrients().kcal.map(|k| format!("{k:.0} kcal")).unwrap_or("energy not known".into());
            (Icon::Food, "lamp", m.name.clone(), format!("{}, {from}, {kcal}", m.meal.name()))
        }
        Item::Weight(w) => {
            let fat = w.fat.map(|f| format!("{f:.1} % body fat")).unwrap_or_default();
            (Icon::Scale, "", weight_text(w.kg, scales), if fat.is_empty() { "Weight".into() } else { fat })
        }
        Item::Measure(m) => {
            (Icon::Scale, "", format!("{:.1} {}", m.cm / scales.body_factor(), scales.body_unit()), m.place.clone())
        }
        Item::Cycle(s) => {
            let test = s.ovulation_test.map(|t| if t { "Ovulation test positive" } else { "Ovulation test negative" });
            let mucus = s.mucus.map(|m| cycle::mucus_name(m).to_string()).unwrap_or_default();
            let text = joined(vec![mucus, test.unwrap_or("").into(), s.symptoms.join(", ")]);
            let flow = match s.flow {
                paceborne_diary::cycle::Flow::None => "No bleeding".to_string(),
                f => format!("Period, {}", f.name().to_lowercase()),
            };
            (Icon::Moon, "heart", flow, text)
        }
        Item::Glucose(g) => (Icon::Water, "heart", glucose_text(g.mmol, scales.mg), g.moment.name().to_string()),
        Item::Pressure(p) => {
            let pulse = p.pulse.map(|p| format!(", pulse {p}")).unwrap_or_default();
            (Icon::Heart, "heart", format!("{:.0}/{:.0} mmHg", p.upper, p.lower), format!("Blood pressure{pulse}"))
        }
        Item::Dose(d) => {
            let name = names(&d.medicine).unwrap_or("A medicine that was deleted".into());
            (Icon::Check, "move", name, if d.taken { "Taken".into() } else { "Skipped".into() })
        }
        Item::Mood(m) => {
            let word = |list: [&'static str; 5], v: u8| list[usize::from(v.clamp(1, 5)) - 1];
            let stress = m.stress.map(|s| word(mood::STRESS, s).to_string()).unwrap_or_default();
            (Icon::Heart, "lamp", word(mood::WORDS, m.mood).to_string(), joined(vec![stress, m.tags.join(", ")]))
        }
        Item::Symptom(s) => {
            let strength = ["", "Mild", "Clear", "Strong"][usize::from(s.strength.min(3))];
            (Icon::Thermo, "heart", s.name.clone(), strength.into())
        }
        Item::Note(p) => {
            let title = if p.title.is_empty() { "Note".to_string() } else { p.title.clone() };
            (Icon::Edit, "", title, p.prompt.clone())
        }
        Item::Vital(v) => {
            let (value, unit) = crate::screens::health::shown(v.vital, v.value, None, scales);
            (crate::screens::health::kind_icon(v.vital).0, "heart", format!("{value} {unit}"), v.vital.name().into())
        }
        Item::Calm(c) => (Icon::Lungs, "water", c.what.clone(), format!("{:.0} min", c.minutes)),
    };
    let text = if e.note.is_empty() { text } else { joined(vec![text, e.note.clone()]) };
    Line { icon, tone, title, text }
}

/// The entries of the chosen day, of some kinds or of all.
#[component]
pub fn Entries(#[props(default)] kinds: Vec<&'static str>, #[props(default)] title: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let scales = app.profile.read().scales(daily.settings.read().mg);
    let diary = daily.diary.read();
    let hides = crate::lock::hides_cycle(app, &diary.entries);
    let names = |id: &str| diary.medicines.iter().find(|m| m.id == id).map(|m| m.name.clone());
    let lines: Vec<(String, String, Line)> = diary
        .entries
        .iter()
        .rev()
        .filter(|e| e.day() == day && (kinds.is_empty() || kinds.contains(&e.item.kind())))
        .filter(|e| !(hides && matches!(e.item, Item::Cycle(_))))
        .map(|e| (e.id.clone(), clock_of(e), line(e, scales, &names)))
        .collect();
    if lines.is_empty() {
        return rsx! {};
    }
    rsx! {
        section {
            if !title.is_empty() { div { class: "section-head sub", h2 { "{title}" } } }
            div { class: "rows entries",
                for (id, clock, l) in lines {
                    div { key: "{id}", class: "row",
                        span { class: "badge {l.tone}", Glyph { icon: l.icon, size: 22 } }
                        span { class: "row-text", b { "{l.title}" } if !l.text.is_empty() { span { "{l.text}" } } }
                        span { class: "row-value muted", "{clock}" }
                        button { class: "icon-button", "aria-label": "Delete {l.title}", onclick: move |_| daily.delete(&id), Glyph { icon: Icon::Trash, size: 20 } }
                    }
                }
            }
        }
    }
}

/// The button under a form.
#[component]
pub fn SaveButton(
    #[props(default)] text: String,
    #[props(default)] disabled: bool,
    onclick: EventHandler<()>,
) -> Element {
    rsx! {
        button { class: "button lamp full", disabled, onclick: move |_| onclick.call(()), if text.is_empty() { "Save" } else { "{text}" } }
    }
}

/// The ways to write something down, for the tab and for the page of the diary.
#[component]
pub fn Quick() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let medicines = !daily.diary.read().medicines.is_empty();
    let cycle = daily.settings.read().cycle != paceborne_diary::cycle::Mode::Off;
    rsx! {
        div { class: "chips",
            button { class: "chip", onclick: move |_| open(app, Page::Water), Glyph { icon: Icon::Water, size: 20 } "Drink" }
            button { class: "chip", onclick: move |_| open(app, Page::Food), Glyph { icon: Icon::Food, size: 20 } "Food" }
            button { class: "chip", onclick: move |_| open(app, Page::Mood), Glyph { icon: Icon::Heart, size: 20 } "Mood" }
            button { class: "chip", onclick: move |_| open(app, Page::Weight), Glyph { icon: Icon::Scale, size: 20 } "Weight" }
            if medicines { button { class: "chip", onclick: move |_| open(app, Page::Medicines), Glyph { icon: Icon::Check, size: 20 } "Medicine" } }
            if cycle { button { class: "chip", onclick: move |_| open(app, Page::Cycle), Glyph { icon: Icon::Moon, size: 20 } "Cycle" } }
            button { class: "chip", onclick: move |_| open(app, Page::Diary), Glyph { icon: Icon::Plus, size: 20 } "More" }
        }
    }
}

#[component]
pub fn DiaryPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let none = !daily.diary.read().entries.iter().any(|e| e.day() == day);
    let go = move |page: Page| move |()| open(app, page.clone());
    let due = record::due(&daily.diary.read().records, today(), 60).len();
    rsx! {
        Head { title: "Diary" }
        DayPick { day: daily.day }
        div { class: "columns",
            div {
                say::Sentence {}
                if none {
                    section { class: "card", Empty { icon: Icon::Edit, title: "Nothing written down", text: "Everything here stays on this device. Write down only what helps you." } }
                } else { Entries { title: "This day" } }
                NoteForm {}
            }
            div {
                div { class: "rows", Row { icon: Icon::Clock, tone: "lamp", title: "One day on a line", text: "Sleep, steps, heart rate, mood and entries below each other", onclick: go(Page::DayLine) } }
                div { class: "rows",
                    Row { icon: Icon::Water, tone: "water", title: "Water and drinks", onclick: go(Page::Water) }
                    Row { icon: Icon::Food, tone: "lamp", title: "Food", text: "Search, barcode, own foods and recipes", onclick: go(Page::Food) }
                    Row { icon: Icon::Scale, title: "Weight and measures", onclick: go(Page::Weight) }
                    Row { icon: Icon::Heart, tone: "lamp", title: "Mood and symptoms", onclick: go(Page::Mood) }
                    Row { icon: Icon::Moon, tone: "heart", title: "Cycle", onclick: go(Page::Cycle) }
                }
                div { class: "rows",
                    Row { icon: Icon::Check, tone: "move", title: "Medicines", onclick: go(Page::Medicines) }
                    Row { icon: Icon::Heart, tone: "heart", title: "Blood pressure", onclick: go(Page::Pressure) }
                    Row { icon: Icon::Water, tone: "heart", title: "Blood glucose", onclick: go(Page::Glucose) }
                    Row { icon: Icon::Pulse, tone: "heart", title: "Heart traces and notices", text: "What your watch recorded and found", onclick: go(Page::Rhythm) }
                    Row { icon: Icon::Pulse, tone: "heart", title: "Other values", text: "Resting heart rate, oxygen, temperature and more", onclick: go(Page::Vitals) }
                    Row { icon: Icon::Book, title: "Health records", text: if due > 0 { format!("{due} due soon") } else { "Vaccinations, allergies, visits, emergency card".to_string() }, onclick: go(Page::Records) }
                }
            }
        }
    }
}

/// A page of the journal, with a question for those who want one.
#[component]
fn NoteForm() -> Element {
    let daily = use_context::<Daily>();
    let mut text = use_signal(String::new);
    let day = *daily.day.read();
    let mut asked = use_signal(|| false);
    let mut turn = use_signal(|| 0usize);
    let first = chrono::Datelike::ordinal(&day) as usize;
    let prompt = record::PROMPTS[(first + *turn.read()) % record::PROMPTS.len()];
    let mut save = move |()| {
        let note = text.peek().clone();
        let prompt = if *asked.peek() { prompt.to_string() } else { String::new() };
        let item = Item::Note(record::Page { title: String::new(), prompt });
        if daily.add(item, daily.moment(), &note) {
            text.set(String::new());
        }
    };
    rsx! {
        section { class: "card form",
            label { class: "field",
                span { if *asked.read() { "{prompt}" } else { "Journal" } }
                Typed { rows: 3, value: text }
            }
            div { class: "actions",
                button { class: "button small second", onclick: move |_| { if *asked.peek() { turn += 1; } asked.set(true); }, if *asked.read() { "Another question" } else { "Ask me a question" } }
                button { class: "button small", disabled: text.read().trim().is_empty(), onclick: move |_| save(()), "Save" }
            }
        }
    }
}
