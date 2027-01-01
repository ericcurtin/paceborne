// SPDX-License-Identifier: Apache-2.0
//! Mood, tension and symptoms.

use super::{moment, now_text, Entries, SaveButton};
use crate::{
    model::{today, App},
    screens::daily::{
        data::Daily,
        open,
        parts::{dots, Choice, DayPick, Trend, Typed, Why, Words},
        Page,
    },
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Row, Segments},
    },
};
use dioxus::prelude::*;
use paceborne_diary::{
    mood::{self, Mood, Symptom, STRESS, SYMPTOMS, TAGS, WORDS},
    Item,
};
use paceborne_words::rsx;

#[component]
pub fn MoodPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut feel = use_signal(|| None::<usize>);
    let mut stress = use_signal(|| None::<usize>);
    let tags = use_signal(Vec::<String>::new);
    let mut note = use_signal(String::new);
    let mut what = use_signal(|| 0usize);
    let diary = daily.diary.read();
    let moods = mood::by_day(&diary.entries, false);
    let tension = mood::by_day(&diary.entries, true);
    let links = mood::links(&diary.entries);
    let low = mood::is_low(&diary.entries, today());
    let save = move |()| {
        let (mut feel, mut stress, mut tags) = (feel, stress, tags);
        let Some(m) = *feel.peek() else { return app.warn("Choose how you feel.") };
        let item = Mood { mood: m as u8 + 1, stress: (*stress.peek()).map(|s| s as u8 + 1), tags: tags.peek().clone() };
        if daily.add(Item::Mood(item), moment(daily, &now_text()), &note.peek()) {
            feel.set(None);
            stress.set(None);
            tags.set(Vec::new());
            note.set(String::new());
        }
    };
    let word = |list: [&'static str; 5]| move |v: f64| list[(v.round().clamp(1.0, 5.0) as usize) - 1].to_string();
    rsx! {
        Head { title: "Mood and symptoms" }
        DayPick { day: daily.day }
        if low { p { class: "note", role: "status", "{mood::LOW}" } }
        div { class: "columns",
            div {
                Segments { label: "What to write down", options: vec!["Mood".into(), "Symptoms".into()], chosen: *what.read(), onchange: move |i| what.set(i) }
                if *what.read() == 0 {
                    section { class: "card form",
                        h2 { "How do you feel?" }
                        Faces { chosen: *feel.read(), onchange: move |i| feel.set(Some(i)) }
                        h3 { "Tension" }
                        Choice { label: "Tension", options: STRESS.map(String::from).to_vec(), chosen: *stress.read(), onchange: move |i| { let v = if *stress.peek() == Some(i) { None } else { Some(i) }; stress.set(v); } }
                        h3 { "What was there" }
                        Words { label: "What was there", options: TAGS.map(String::from).to_vec(), chosen: tags }
                        label { class: "field", span { "Note" } Typed { rows: 2, value: note } }
                        SaveButton { disabled: feel.read().is_none(), onclick: save }
                    }
                } else { SymptomForm {} }
                Entries { kinds: vec!["mood", "symptom"], title: "This day" }
            }
            div {
                section { class: "card",
                    h2 { "Mood" }
                    Trend { name: "Mood", dots: dots(&moods, 30, word(WORDS)), low: Some(1.0), high: Some(5.0), height: 110 }
                    if !tension.is_empty() {
                        h2 { "Tension" }
                        Trend { name: "Tension", dots: dots(&tension, 30, word(STRESS)), tone: "water", low: Some(1.0), high: Some(5.0), height: 110 }
                    }
                    Why { topic: "mood" }
                }
                div { class: "rows", Row { icon: Icon::Clock, tone: "lamp", title: "One day on a line", text: "Your mood beside sleep, steps and heart rate", onclick: move |()| open(app, Page::DayLine) } }
                section { class: "card",
                    h2 { "What goes together" }
                    if links.is_empty() { p { class: "muted", "Nothing clear yet. A word needs at least five days with it and five without." } } else {
                        ul { class: "plain-list",
                            for l in links { li { key: "{l.tag}", "With " b { "{l.tag}" } " your mood was " if l.difference > 0.0 { "better" } else { "lower" } ", by {l.difference.abs():.1} of 5 steps. {l.with} days with it, {l.without} without." } }
                        }
                        p { class: "fine", "That two things come together does not mean that one makes the other." }
                    }
                }
            }
        }
    }
}

/// Five faces to choose from, the lowest mood first.
#[component]
pub fn Faces(chosen: Option<usize>, onchange: EventHandler<usize>) -> Element {
    rsx! {
        div { class: "faces", role: "radiogroup", "aria-label": "Mood",
            for (i, w) in WORDS.iter().enumerate() {
                button { key: "{w}", role: "radio", "aria-checked": "{chosen == Some(i)}", onclick: move |_| onchange.call(i), Face { mood: i } "{w}" }
            }
        }
    }
}

/// A drawn face, from sad to glad.
#[component]
fn Face(mood: usize) -> Element {
    let bend = 24.0 + (mood as f64 - 2.0) * 3.0;
    let ends = 24.0 - (mood as f64 - 2.0) * 1.2;
    rsx! {
        svg { class: "mood-face", view_box: "0 0 36 36", "aria-hidden": "true",
            circle { cx: "18", cy: "18", r: "15" }
            circle { class: "eye", cx: "12.8", cy: "14.5", r: "1.8" }
            circle { class: "eye", cx: "23.2", cy: "14.5", r: "1.8" }
            path { d: "M11.5 {ends:.1}Q18 {bend:.1} 24.5 {ends:.1}" }
        }
    }
}

const STRENGTH: [&str; 3] = ["Mild", "Clear", "Strong"];

#[component]
fn SymptomForm() -> Element {
    let daily = use_context::<Daily>();
    let mut strength = use_signal(|| 0usize);
    let mut own = use_signal(String::new);
    let add = move |name: String| {
        let item = Symptom { name, strength: *strength.peek() as u8 + 1 };
        daily.add(Item::Symptom(item), moment(daily, &now_text()), "")
    };
    rsx! {
        section { class: "card form",
            h2 { "What do you feel?" }
            Segments { label: "How strong", options: STRENGTH.map(String::from).to_vec(), chosen: *strength.read(), onchange: move |i| strength.set(i) }
            div { class: "words",
                for name in SYMPTOMS { button { key: "{name}", class: "chip", onclick: move |_| { add(name.into()); }, "{name}" } }
            }
            div { class: "with-button",
                label { class: "field", span { "Something else" } Typed { value: own } }
                button { class: "icon-button", "aria-label": "Write it down", disabled: own.read().trim().is_empty(), onclick: move |_| if add(own.peek().trim().to_string()) { own.set(String::new()) }, Glyph { icon: Icon::Plus } }
            }
            p { class: "fine", "One press writes it down. With chest pain, short breath at rest, or a sudden weakness on one side, call the emergency number." }
        }
    }
}
