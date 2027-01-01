// SPDX-License-Identifier: Apache-2.0
use super::{parts::Working, Training};
use crate::{
    model::{midnight, scroll_up, today, use_view, App, Screen},
    screens::{
        daily::{known::DAYS, night, scores::hours_text, sources, Daily},
        health::shown,
    },
    ui::{
        charts::{Bar, Bars},
        parts::Head,
    },
};
use chrono::{Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_diary::{
    ask::{self as own, Value},
    food,
};
use paceborne_health::{sleep::nights, Kind, Numbers, Span};
use paceborne_store::Store;
use paceborne_train::ask::{answer, Answer, Column, EXAMPLES};
use paceborne_words::{rsx, say};

/// Every minute of these holds a value, so older days than the known ones are not read.
const DENSE: Kind = Kind::Heart;

/// The days of a value from `first` on, and the lower blood pressure.
async fn numbers(app: App, daily: Daily, value: Value, first: NaiveDate) -> (Numbers, Numbers) {
    if let Value::Eaten(which) = value {
        return (food::days(&daily.diary.peek().entries, which), Numbers::new());
    }
    if first > today() - Days::new(DAYS - 1) || value == Value::Of(DENSE) {
        if let Some(k) = daily.known.peek().as_ref() {
            return match value {
                Value::Sleep => (k.nights.iter().map(|n| (n.day, n.asleep())).collect(), Numbers::new()),
                Value::Of(kind) => k.histories.get(&kind).map(|h| (h.numbers(), h.lower())).unwrap_or_default(),
                Value::Eaten(_) => Default::default(),
            };
        }
    }
    let key = match value {
        Value::Sleep => sources::SLEEP,
        Value::Of(kind) => kind.key(),
        Value::Eaten(_) => return Default::default(),
    };
    let (order, no_sleep) = {
        let settings = daily.settings.peek();
        let order = settings.order.get(key).cloned().unwrap_or_else(|| app.profile.peek().origins.clone());
        (order, settings.no_sleep.clone())
    };
    let read = move |store: &Store| {
        let end = today() + Days::new(1);
        match value {
            Value::Sleep => {
                let mut sleeps = store.sleeps(midnight(first), midnight(end)).unwrap_or_default();
                sleeps.retain(|s| !no_sleep.iter().any(|(a, b)| s.start_ms >= *a && s.end_ms <= *b));
                let mut trusted = vec![night::OWN.to_string()];
                trusted.extend(order.into_iter().filter(|o| o != night::OWN));
                (nights(&sleeps, &trusted).0.iter().map(|n| (n.day, n.asleep())).collect(), Numbers::new())
            }
            Value::Of(kind) => {
                let spans: Vec<Span> = first
                    .iter_days()
                    .take_while(|d| *d < end)
                    .map(|day| Span { day, from_ms: midnight(day), to_ms: midnight(day + Days::new(1)) })
                    .collect();
                store.history(kind, &spans, &order).map(|h| (h.numbers(), h.lower())).unwrap_or_default()
            }
            Value::Eaten(_) => Default::default(),
        }
    };
    if *app.sample.peek() {
        return read(&app.store().borrow());
    }
    let dir = app.dir();
    let (send, answer) = tokio::sync::oneshot::channel();
    let _ = std::thread::Builder::new().name("ask".into()).spawn(move || {
        if let Ok(store) = Store::open(&dir) {
            let _ = send.send(read(&store));
        }
    });
    answer.await.unwrap_or_default()
}

async fn find(app: App, daily: Daily, training: Training, q: &str) -> Option<Answer> {
    let (numbers, lower) = match own::wants(q, today()) {
        Some((value, first)) => numbers(app, daily, value, first).await,
        None => Default::default(),
    };
    let scales = app.profile.peek().scales(daily.settings.peek().mg);
    let write = |value: Value, v: f64, lower: Option<f64>| match value {
        Value::Sleep => hours_text(v),
        // Salt is a matter of a few grams.
        Value::Eaten(which) if v < 20.0 => say!("{v:.1} {}", food::NAMES[which].1),
        Value::Eaten(which) => say!("{v:.0} {}", food::NAMES[which].1),
        Value::Of(kind) => {
            let (value, unit) = shown(kind, v, lower, scales);
            format!("{value} {unit}").trim().to_string()
        }
    };
    let diary = daily.diary.peek();
    let known = own::Known {
        numbers: &numbers,
        lower: &lower,
        records: &diary.records,
        medicines: &diary.medicines,
        text: &write,
    };
    own::answer(q, &known, today()).or_else(|| answer(q, &training.all.peek(), today(), app.profile.peek().units))
}

#[component]
fn Columns(columns: Vec<Column>) -> Element {
    rsx! {
        Bars { bars: columns.iter().map(|c| Bar { value: c.value, label: c.label.clone(), text: c.text.clone(), strong: c.strong }).collect::<Vec<_>>(), height: 88 }
    }
}

/// The own values that a question to a language model is about, drawn by the app.
#[component]
pub fn Drawn(text: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let training = use_context::<Training>();
    let found = use_resource(use_reactive!(|text| async move {
        if !training.is_ready() {
            return None;
        }
        find(app, daily, training, &text).await.filter(|a| !a.columns.is_empty())
    }));
    let found = found.read();
    let Some(Some(a)) = found.as_ref() else { return rsx! {} };
    rsx! {
        div { class: "told",
            section { class: "card",
                p { class: "muted", "From your own values" }
                p { class: "big", "{a.value}" }
                Columns { columns: a.columns.clone() }
                p { class: "fine", "Read as: {a.read}." }
            }
        }
    }
}

/// Questions in own words, answered from what is on this device.
#[component]
pub fn Ask() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let training = use_context::<Training>();
    let mut text = use_signal(String::new);
    let mut told = use_view("told", Vec::<(String, Option<Answer>)>::new);
    if !training.is_ready() {
        return rsx! { Head { title: "Ask about your data" } Working {} };
    }
    let mut ask = move |q: String| {
        let q = q.trim().to_string();
        if q.is_empty() {
            return;
        }
        text.set(String::new());
        spawn(async move {
            let a = find(app, daily, training, &q).await;
            told.write().insert(0, (q, a));
            scroll_up();
        });
    };
    let list = told.read();
    let examples = EXAMPLES.iter().chain(&own::EXAMPLES).copied();
    let asked: Vec<&str> = list.iter().map(|(q, _)| q.as_str()).collect();
    rsx! {
        Head { title: "Ask about your data" }
        form { class: "card form ask", onsubmit: move |e| { e.prevent_default(); let q = text.peek().clone(); ask(q) },
            label { class: "field", span { "Your question" }
                input { r#type: "text", enterkeyhint: "send", autocomplete: "off", value: "{text}", oninput: move |e| text.set(e.value()) }
            }
            div { class: "actions", button { class: "button lamp", r#type: "submit", disabled: text.read().trim().is_empty(), "Ask" } }
        }
        div { "aria-live": "polite", class: "told",
            for (i, (q, a)) in list.iter().enumerate() {
                section { key: "{list.len() - i}", class: "card",
                    p { class: "muted", "{q}" }
                    if let Some(a) = a {
                        p { class: "big", "{a.value}" }
                        for (n, line) in a.lines.iter().enumerate() { p { key: "{n}", "{line}" } }
                        if !a.columns.is_empty() {
                            Columns { columns: a.columns.clone() }
                        }
                        p { class: "fine", "Read as: {a.read}." }
                        if let Some(id) = a.activity.clone() {
                            button { class: "button small", onclick: move |_| app.open(Screen::Activity(id.clone())), "Open the activity" }
                        }
                    } else {
                        p { "This was not understood. Ask for a distance, a time, a best, your sleep, a measured value or a health record, and add a time such as \u{201c}last month\u{201d}." }
                    }
                }
            }
        }
        section {
            div { class: "section-head sub", h2 { "For example" } }
            div { class: "chips wrap",
                for q in examples.filter(|q| !asked.contains(q)) {
                    button { key: "{q}", class: "chip", onclick: move |_| ask(q.to_string()), "{q}" }
                }
            }
        }
        p { class: "fine", "Fixed rules on this device look for words such as run, last week or fastest. Nothing is sent anywhere, and no text is made up. It tells what is there, not what it means for your health." }
    }
}
