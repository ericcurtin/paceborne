// SPDX-License-Identifier: Apache-2.0
//! The tab of the daily health: the scores of a day, what is off, and the way to everything else.

use super::daily::{
    self,
    known::Known,
    parts::{DayPick, Wait},
    scores::{hours_text, remark},
    sleep::Night as NightChart,
    Daily, Page,
};
use crate::{
    model::{clock, today, App, Screen},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Row, TabHead},
    },
};
use chrono::NaiveDate;
use dioxus::prelude::*;
use paceborne_core::units::{count, Scales};
use paceborne_diary::glucose::MG;
use paceborne_health::{day::Heart, usual::Usual, Kind};
use paceborne_words::{rsx, say};

pub fn kind_icon(kind: Kind) -> (Icon, &'static str) {
    match kind {
        Kind::Steps => (Icon::Steps, "move"),
        Kind::Distance => (Icon::Route, "move"),
        Kind::Floors | Kind::Ascent => (Icon::Stairs, "move"),
        Kind::Energy | Kind::ActiveEnergy => (Icon::Flame, "lamp"),
        Kind::Heart | Kind::BloodPressure => (Icon::Heart, "heart"),
        Kind::RestingHeart | Kind::Hrv => (Icon::Pulse, "heart"),
        Kind::Breathing | Kind::Vo2Max => (Icon::Lungs, "water"),
        Kind::Oxygen => (Icon::Oxygen, "water"),
        Kind::SkinTemperature | Kind::BodyTemperature => (Icon::Thermo, "lamp"),
        Kind::Weight | Kind::BodyFat => (Icon::Scale, ""),
        Kind::Glucose => (Icon::Water, "heart"),
        Kind::Water => (Icon::Water, "water"),
        Kind::Food => (Icon::Food, "lamp"),
    }
}

/// A value and its unit as people read them.
pub fn shown(kind: Kind, value: f64, value2: Option<f64>, scales: Scales) -> (String, String) {
    let unit = kind.unit().to_string();
    match kind {
        Kind::Steps => (count(value.round() as i64), String::new()),
        Kind::Distance => (scales.distance.distance(value), scales.distance.long_name().into()),
        Kind::Ascent => (scales.distance.height(value), String::new()),
        Kind::BloodPressure => match value2 {
            Some(lower) => (format!("{}/{}", value.round(), lower.round()), unit),
            None => (format!("{}", value.round()), unit),
        },
        // Kept in litres.
        Kind::Water => (count((value * 1000.0 / scales.drink_factor()).round() as i64), scales.drink_unit().into()),
        Kind::Energy | Kind::ActiveEnergy | Kind::Food => (count(value.round() as i64), unit),
        Kind::Weight => (format!("{:.1}", value / scales.weight_factor()), scales.weight_unit().into()),
        Kind::Glucose if scales.mg => (format!("{:.0}", value * MG), "mg/dL".into()),
        Kind::BodyTemperature => (format!("{:.1}", scales.warmth(value)), scales.warmth_unit().into()),
        Kind::BodyFat | Kind::Breathing | Kind::Glucose | Kind::Vo2Max => (format!("{value:.1}"), unit),
        // A change against the usual one. Only the first days of some sources are the temperature itself.
        Kind::SkinTemperature if value.abs() < 0.03 => ("0.0".into(), scales.warmth_unit().into()),
        Kind::SkinTemperature if value.abs() < 15.0 => {
            (format!("{:+.1}", scales.warmth_change(value)), scales.warmth_unit().into())
        }
        Kind::SkinTemperature => (format!("{:.1}", scales.warmth(value)), scales.warmth_unit().into()),
        _ => (format!("{}", value.round()), unit),
    }
}

/// `at 14:05, 52 to 131 today`.
pub fn heart_text(h: &Heart) -> String {
    let (low, high) = (h.low.round(), h.high.round());
    let at = clock(h.at_ms);
    if low == high {
        say!("at {at}")
    } else {
        say!("at {at}, {low} to {high} today")
    }
}

/// Kinds that have a tile when there is a value, in this order.
pub const TILES: [Kind; 17] = [
    Kind::Steps,
    Kind::RestingHeart,
    Kind::Hrv,
    Kind::Breathing,
    Kind::Weight,
    Kind::Heart,
    Kind::Distance,
    Kind::Floors,
    Kind::Energy,
    Kind::Oxygen,
    Kind::SkinTemperature,
    Kind::Vo2Max,
    Kind::BodyFat,
    Kind::BloodPressure,
    Kind::Glucose,
    Kind::Water,
    Kind::Food,
];

#[component]
pub fn Health() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let has = app.has_health();
    rsx! {
        TabHead { title: "Health" }
        if has {
            DayPick { day: daily.day }
            super::fresh::Newest {}
            if let Some(k) = known.as_ref() { Scores { k: Keep(k.clone()), day: *daily.day.read() } } else { Wait {} }
        } else {
            div { class: "card",
                Empty { icon: Icon::Pulse, title: "No tracker connected",
                    text: if crate::system::IS_ANDROID { "Watches, bands, rings and scales write to Health Connect on your phone. Paceborne reads it from there and keeps it on this device." } else if crate::system::IS_IPHONE { "Watches, bands, rings and scales write to the health data of the iPhone. Paceborne reads it from there and keeps it on this device." } else { "On an Android phone Paceborne reads watches, bands, rings and scales from Health Connect. Here you can write values down yourself." },
                    if crate::system::IS_PHONE {
                        button { class: "button lamp", onclick: move |_| app.open(Screen::Connect), "Connect a tracker" }
                    }
                }
            }
        }
        section {
            div { class: "section-head sub", h2 { "Write down" }
                button { class: "text-button", onclick: move |_| daily::open(app, Page::Diary), "Diary" }
            }
            daily::diary::Quick {}
        }
        section {
            div { class: "section-head sub", h2 { "Do something" } }
            div { class: "rows",
                Row { icon: Icon::Lungs, tone: "water", title: "Breathe and rest", text: "Breathing exercises, meditation and silence", onclick: move |()| daily::open(app, Page::Calm) }
                Row { icon: Icon::Gym, tone: "lamp", title: "Workouts", text: "Strength, mobility and yoga, shown step by step", onclick: move |()| daily::open(app, Page::Workouts) }
                Row { icon: Icon::Flame, tone: "lamp", title: "Goals and badges", text: "Goals, challenges, journeys and the look back", onclick: move |()| daily::open(app, Page::Aims) }
                Row { icon: Icon::Clock, title: "Reminders", text: "Bed, medicines, water and more, all off at first", onclick: move |()| daily::open(app, Page::Reminders) }
                Row { icon: Icon::Lap, title: "Tools", text: "Stopwatch, countdown, fasting timer, questions for a doctor", onclick: move |()| daily::open(app, Page::Tools) }
            }
        }
        section {
            div { class: "section-head sub", h2 { "Good to know" } }
            div { class: "rows",
                Row { icon: Icon::Info, title: "Coach", text: "What the rules advise today, and why", onclick: move |()| daily::open(app, Page::Coach) }
                Row { icon: Icon::Book, title: "Report", text: "On paper or as a PDF, also for a doctor", onclick: move |()| daily::open(app, Page::Report) }
                Row { icon: Icon::Link, title: "Sources", text: "Who sent what, and whom to trust first", onclick: move |()| daily::open(app, Page::Sources) }
                Row { icon: Icon::Book, title: "How everything is worked out", text: "Each value with its method and where it was published", onclick: move |()| daily::open(app, Page::Explanations) }
                Row { icon: Icon::Info, title: "Help", text: "Answers with a search", onclick: move |()| daily::open(app, Page::Help) }
            }
        }
        p { class: "fine", "Paceborne is not a medical device. These numbers come from consumer devices and can be wrong. If something worries you, see a doctor." }
    }
}

/// Lets a screen take what is known without comparing all of it.
#[derive(Clone)]
pub struct Keep(pub std::rc::Rc<Known>);

impl PartialEq for Keep {
    fn eq(&self, other: &Keep) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0)
    }
}

#[component]
fn Scores(k: Keep, day: NaiveDate) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let k = &k.0;
    let scales = app.profile.read().scales(daily.settings.read().mg);
    // The newest one says more about today than the mean of the day so far.
    let heart = (day == today()).then(|| app.day(day).heart).flatten();
    let ready = k.readiness.get(&day);
    let night = k.night(day);
    let sleep = k.sleep_scores.get(&day);
    let tension = k.tension.get(&day);
    let active = k.active.get(&day);
    let goal = f64::from(app.profile.read().goals.active_minutes_week) / 7.0;
    let why = |missing: Option<&paceborne_health::Missing>| {
        match missing {
            // The tile has the name already.
            Some(m) if ["Readiness", "Active minutes"].contains(&m.what) => {
                let why = paceborne_words::value(&m.why);
                let mut rest = why.chars();
                rest.next().into_iter().flat_map(char::to_uppercase).chain(rest).collect()
            }
            Some(m) => m.text(),
            None => "Too long ago".into(),
        }
    };
    let off: Vec<(Kind, String, Option<&'static str>)> =
        [Kind::RestingHeart, Kind::Hrv, Kind::Breathing, Kind::Oxygen, Kind::SkinTemperature, Kind::Weight]
            .into_iter()
            .filter_map(|kind| remark(k, kind, day).map(|(text, doctor)| (kind, text, doctor)))
            .collect();
    let absent: Vec<String> = [Kind::Hrv, Kind::RestingHeart, Kind::Oxygen, Kind::Floors, Kind::SkinTemperature]
        .iter()
        .filter(|kind| k.histories.get(kind).is_none_or(|h| h.days.is_empty()))
        .map(|kind| kind.name().to_lowercase())
        .collect();
    let night_open = day == today() && daily::sleep::night_runs();
    let waits = night_open && k.readiness.values().any(|s| s.figure.value.is_some());
    rsx! {
        if let Some(t) = k.together.get(&day) {
            button { class: "card press notice", onclick: move |_| daily::open(app, Page::Readiness),
                span { class: "tile-name", Glyph { icon: Icon::Info, size: 18 } "Several values are off together" }
                p { "{t.text}" }
            }
        }
        div { class: "scores",
            ScoreTile { name: "Readiness", icon: Icon::Pulse, tone: "lamp",
                value: ready.and_then(|s| s.figure.value).map(|v| format!("{v:.0}")),
                text: match ready {
                    Some(s) if s.figure.value.is_some() => s.word.to_string(),
                    _ if waits => "The night is not over yet".into(),
                    other => why(other.and_then(|s| s.figure.missing.first())),
                },
                part: ready.and_then(|s| s.figure.value).unwrap_or(0.0) / 100.0,
                onclick: move |()| daily::open(app, Page::Readiness) }
            ScoreTile { name: "Sleep", icon: Icon::Moon, tone: "sleep",
                value: night.map(|n| hours_text(n.asleep())),
                text: match (night, sleep.and_then(|s| s.figure.value)) {
                    (Some(_), Some(v)) => say!("{}, {v:.0} of 100", sleep.map_or("", |s| s.word)),
                    (Some(_), None) => "No score".into(),
                    _ if night_open => "The night is not over yet".into(),
                    _ => "Nothing recorded for this night".into(),
                },
                part: sleep.and_then(|s| s.figure.value).unwrap_or(0.0) / 100.0,
                onclick: move |()| app.open(Screen::Sleep) }
            ScoreTile { name: "Stress", icon: Icon::Heart, tone: "heart",
                value: tension.and_then(|s| s.figure.value).map(|v| format!("{v:.0}")),
                text: match tension { Some(s) if s.figure.value.is_some() => s.word.to_string(), other => why(other.and_then(|s| s.figure.missing.first())) },
                part: tension.and_then(|s| s.figure.value).unwrap_or(0.0) / 100.0,
                onclick: move |()| daily::open(app, Page::Stress) }
            ScoreTile { name: "Active", icon: Icon::Go, tone: "move",
                value: active.and_then(|a| a.figure.value).map(|v| say!("{v:.0} min")),
                text: match active { Some(a) if a.figure.value.is_some() => say!("{goal:.0} min a day reach your goal"), other => why(other.and_then(|a| a.figure.missing.first())) },
                part: active.and_then(|a| a.figure.value).unwrap_or(0.0) / goal.max(1.0),
                onclick: move |()| daily::open(app, Page::Active) }
        }
        if let Some(n) = night.filter(|n| n.sleep.has_stages()) {
            button { class: "card press", onclick: move |_| app.open(Screen::Sleep),
                span { class: "tile-name", span { class: "tone-sleep", Glyph { icon: Icon::Moon, size: 18 } } "The night" }
                NightChart { sleep: n.sleep.clone() }
            }
        }
        if !off.is_empty() {
            section {
                div { class: "section-head sub", h2 { "Not as usual" } }
                div { class: "rows",
                    for (kind, text, doctor) in off {
                        Row { key: "{kind.key()}", icon: kind_icon(kind).0, tone: kind_icon(kind).1, title: kind.name(), text: match doctor { Some(d) => format!("{text} {d}"), None => text }, onclick: move |()| app.open(Screen::Kind(kind)) }
                    }
                }
            }
        }
        section {
            div { class: "section-head sub", h2 { "Your values" }
                button { class: "text-button", onclick: move |_| daily::open(app, Page::Tiles), "Choose" }
            }
            div { class: "tiles",
                for kind in daily::tiles::chosen(&daily.settings.read().tiles) {
                    if let Some(heart) = heart.as_ref().filter(|_| kind == Kind::Heart) {
                        button { key: "{kind.key()}-today", class: "tile", onclick: move |_| app.open(Screen::Kind(kind)),
                            span { class: "tile-name", span { class: "tone-heart", Glyph { icon: Icon::Heart, size: 18 } } "{kind.name()}" }
                            b { "{heart.value.round()}" small { " {kind.unit()}" } }
                            span { "{heart_text(heart)}" }
                        }
                    } else if let Some(v) = k.histories.get(&kind).and_then(|h| h.days.get(&day)) {
                        Tile { key: "{kind.key()}", kind, value: v.value, value2: v.value2, scales,
                            usual: Usual::of(kind, &k.numbers(kind), day).ok().filter(|_| kind != Kind::BloodPressure).map(|u| (u.low, u.high)),
                            now: day == today() && kind.is_sum() }
                    }
                }
            }
        }
        if !absent.is_empty() {
            p { class: "fine", "Never seen here: {absent.join(\", \")}. Either no device measures it, or its app does not share it." }
        }
    }
}

#[component]
pub fn ScoreTile(
    name: String,
    icon: Icon,
    tone: String,
    value: Option<String>,
    text: String,
    part: f64,
    onclick: EventHandler<()>,
) -> Element {
    rsx! {
        button { class: "tile score {tone}", onclick: move |_| onclick.call(()),
            span { class: "tile-name", span { class: "tone-{tone}", Glyph { icon, size: 18 } } "{name}" }
            if let Some(value) = value {
                b { class: if value.len() > 7 { "long" }, "{value}" }
                span { class: "meter", "aria-hidden": "true", i { style: "width:{(part * 100.0).clamp(0.0, 100.0):.0}%" } }
            } else { b { class: "none", "–" } }
            span { "{text}" }
        }
    }
}

#[component]
fn Tile(kind: Kind, value: f64, value2: Option<f64>, scales: Scales, usual: Option<(f64, f64)>, now: bool) -> Element {
    let app = use_context::<App>();
    let (icon, tone) = kind_icon(kind);
    let (text, unit) = shown(kind, value, value2, scales);
    let usually = match usual {
        Some((low, high)) if now => {
            say!("So far. Usually {} to {}", shown(kind, low, None, scales).0, shown(kind, high, None, scales).0)
        }
        Some((low, high)) => {
            say!("Usually {} to {}", shown(kind, low, None, scales).0, shown(kind, high, None, scales).0)
        }
        None => String::new(),
    };
    rsx! {
        button { class: "tile", onclick: move |_| app.open(Screen::Kind(kind)),
            span { class: "tile-name", span { class: "tone-{tone}", Glyph { icon, size: 18 } } "{kind.name()}" }
            b { "{text}" if !unit.is_empty() { small { " {unit}" } } }
            span { "{usually}" }
        }
    }
}

pub fn about(kind: Kind) -> &'static str {
    match kind {
        Kind::Steps => "Counted by your phone or tracker. Adults over 60 gain most up to about 6,000 to 8,000 steps a day, younger ones up to about 8,000 to 10,000 (Paluch and others, The Lancet Public Health, 2022).",
        Kind::RestingHeart => "The pulse at full rest. It differs a lot from person to person, so compare it with your own values. It often rises for a few days with illness, alcohol, heat or hard training.",
        Kind::Hrv => "How much the time between heartbeats varies during sleep, as RMSSD. The comparison with your own values tells the most.",
        Kind::Oxygen => "How much oxygen the blood carries. Wrist devices are often a few per cent off. If you feel short of breath, see a doctor, whatever the number says.",
        Kind::Vo2Max => "How much oxygen your body can use at full effort. This is an estimate by your device and not a laboratory test.",
        Kind::SkinTemperature => "The change of skin temperature in the night against your usual one. When a source sends the temperature itself, the change is worked out from your own 28 days before. It often rises with a fever, a warm room or late in the cycle.",
        Kind::BloodPressure => "A single value says little. If yours is often 140/90 or higher at rest, talk to a doctor.",
        Kind::Floors => "One floor is three metres up on foot. Your tracker counts them all day. Paceborne counts only while you record, from the air pressure and your steps, on a phone with a pressure sensor.",
        _ => "Values are shown as the source sent them.",
    }
}
