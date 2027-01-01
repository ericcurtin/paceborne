// SPDX-License-Identifier: Apache-2.0
//! Blood pressure, blood glucose and single values.

use super::{glucose_text, moment, now_text, Entries, SaveButton};
use crate::{
    model::{today, App, Screen},
    screens::daily::{
        camera,
        data::{number, Daily},
        open,
        parts::{dots, Choice, DayPick, Field, FigureTile, Trend, Why},
        Page,
    },
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Row, Segments, Stat},
    },
};
use chrono::Days;
use dioxus::prelude::*;
use paceborne_core::units::counted;
use paceborne_diary::{
    glucose::{self, Glucose, Moment, MG},
    pressure::{self, Class, Pressure},
    record::{Vital, VITALS},
    Item,
};
use paceborne_health::{Kind, Numbers};
use paceborne_words::{rsx, say};

#[component]
pub fn PressurePage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let (upper, lower, pulse) = (use_signal(String::new), use_signal(String::new), use_signal(String::new));
    let time = use_signal(now_text);
    let mut urgent = use_signal(|| None::<&'static str>);
    let diary = daily.diary.read();
    let week = pressure::week(&diary.entries, today());
    let mean = |pick: fn(&Pressure) -> f64| -> Numbers {
        let mut sums: std::collections::BTreeMap<_, (f64, f64)> = Default::default();
        for e in &diary.entries {
            if let Item::Pressure(p) = &e.item {
                let s = sums.entry(e.day()).or_default();
                *s = (s.0 + pick(p), s.1 + 1.0);
            }
        }
        sums.into_iter().map(|(d, (sum, n))| (d, sum / n)).collect()
    };
    let (up, low) = (mean(|p| p.upper), mean(|p| p.lower));
    let save = move |()| {
        let (mut upper, mut lower, mut pulse) = (upper, lower, pulse);
        let (Some(u), Some(l)) = (number(&upper.peek()), number(&lower.peek())) else {
            return app.warn("Type the upper and the lower value.");
        };
        let p = Pressure { upper: u, lower: l, pulse: number(&pulse.peek()).map(|p| p.clamp(0.0, 400.0) as u16) };
        let danger = pressure::urgent(&p);
        if daily.add(Item::Pressure(p), moment(daily, &time.peek()), "") {
            urgent.set(danger);
            for s in [&mut upper, &mut lower, &mut pulse] {
                s.set(String::new());
            }
        }
    };
    rsx! {
        Head { title: "Blood pressure" }
        DayPick { day: daily.day }
        if let Some(text) = *urgent.read() { p { class: "care", role: "alert", Glyph { icon: Icon::Alert, size: 20 } "{text}" } }
        div { class: "columns",
            div {
                section { class: "card form",
                    div { class: "pair",
                        Field { label: "Upper", unit: "mmHg", number: true, value: upper }
                        Field { label: "Lower", unit: "mmHg", number: true, value: lower }
                        Field { label: "Pulse, if known", number: true, value: pulse }
                        Field { label: "Time", kind: "time", value: time }
                    }
                    SaveButton { disabled: upper.read().is_empty() || lower.read().is_empty(), onclick: save }
                }
                Entries { kinds: vec!["pressure"], title: "This day" }
                if !up.is_empty() {
                    section { class: "card",
                        h2 { "The last 30 days" }
                        h3 { "Upper value" }
                        Trend { name: "Upper value", dots: dots(&up, 30, |v| say!("{v:.0} mmHg")), tone: "heart", height: 110 }
                        h3 { "Lower value" }
                        Trend { name: "Lower value", dots: dots(&low, 30, |v| say!("{v:.0} mmHg")), tone: "heart", height: 110 }
                    }
                }
            }
            div {
                section { class: "card",
                    h2 { "Average of the last seven days" }
                    if let Some(w) = week {
                        p { class: "big mid", "{w.upper:.0}/{w.lower:.0} " small { "mmHg" } }
                        p { class: "muted", {say!("{} on {}", crate::ui::counted(w.readings, "reading", "readings"), crate::ui::counted(w.days, "day", "days"))} }
                        match w.class {
                            Some(c) => rsx! { h3 { "{c.name()}" } p { class: if c == Class::High { "care" }, "{c.text()}" } },
                            None => rsx! { p { class: "muted", "Too few readings to say more. Two or more on at least three days are needed." } },
                        }
                    } else { p { class: "muted", "No readings in the last seven days." } }
                    Why { topic: "blood-pressure" }
                }
                section { class: "card", h2 { "How to measure" } p { "{pressure::HOW}" } }
            }
        }
    }
}

#[component]
pub fn GlucosePage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let settings = daily.settings.read();
    let (mg, range) = (settings.mg, settings.glucose);
    let factor = if mg { MG } else { 1.0 };
    let value = use_signal(String::new);
    let time = use_signal(now_text);
    let mut at = use_signal(|| 0usize);
    let mut urgent = use_signal(|| None::<&'static str>);
    let diary = daily.diary.read();
    let from = today() - Days::new(13);
    let recent: Vec<(i64, f64)> = diary
        .entries
        .iter()
        .filter(|e| e.day() >= from)
        .filter_map(|e| match &e.item {
            Item::Glucose(g) => Some((e.at_ms, g.mmol)),
            _ => None,
        })
        .collect();
    let values: Vec<f64> = recent.iter().map(|r| r.1).collect();
    let shares = glucose::shares(&values, range);
    let indicator = glucose::indicator(&recent);
    let known = daily.known.read();
    let numbers = known.as_ref().map(|k| k.numbers(Kind::Glucose)).unwrap_or_default();
    let save = move |()| {
        let mut value = value;
        let Some(typed) = number(&value.peek()) else { return app.warn("Type the value.") };
        let mmol = typed / factor;
        let item = Item::Glucose(Glucose { mmol, moment: Moment::ALL[*at.peek()] });
        if daily.add(item, moment(daily, &time.peek()), "") {
            urgent.set(glucose::urgent(mmol));
            value.set(String::new());
        }
    };
    let bound = move |low: bool, text: String| {
        let Some(v) = number(&text).map(|v| v / factor).filter(|v| (2.0..=20.0).contains(v)) else { return };
        daily.set(|s| {
            let r = &mut s.glucose;
            if low && v < r.high {
                r.low = v
            } else if !low && v > r.low {
                r.high = v
            }
        });
    };
    let typed = |v: f64| if mg { format!("{:.0}", v * MG) } else { format!("{v:.1}") };
    rsx! {
        Head { title: "Blood glucose" }
        DayPick { day: daily.day }
        if let Some(text) = *urgent.read() { p { class: "care", role: "alert", Glyph { icon: Icon::Alert, size: 20 } "{text}" } }
        div { class: "columns",
            div {
                section { class: "card form",
                    Segments { label: "Unit", options: vec!["mmol/L".into(), "mg/dL".into()], chosen: usize::from(mg), onchange: move |i| daily.set(|s| s.mg = i == 1) }
                    div { class: "pair",
                        Field { label: "Value", unit: if mg { "mg/dL" } else { "mmol/L" }, number: true, value }
                        Field { label: "Time", kind: "time", value: time }
                    }
                    Choice { label: "When it was", options: Moment::ALL.iter().map(|m| m.name().to_string()).collect::<Vec<_>>(), chosen: Some(*at.read()), onchange: move |i| at.set(i) }
                    SaveButton { disabled: value.read().trim().is_empty(), onclick: save }
                }
                Entries { kinds: vec!["glucose"], title: "This day" }
                if !numbers.is_empty() {
                    section { class: "card", h2 { "Average of each day" }
                        Trend { name: "Glucose", dots: dots(&numbers, 30, move |v| glucose_text(v, mg)), tone: "heart", usual: None, goal: None }
                    }
                }
            }
            div {
                section { class: "card",
                    h2 { "The last 14 days" }
                    if let Some(s) = shares {
                        div { class: "shares", role: "img", "aria-label": "{s.below * 100.0:.0} % below, {s.within * 100.0:.0} % within, {s.above * 100.0:.0} % above your range",
                            if s.below > 0.0 { i { class: "below", style: "flex:{s.below}" } }
                            if s.within > 0.0 { i { class: "within", style: "flex:{s.within}" } }
                            if s.above > 0.0 { i { class: "above", style: "flex:{s.above}" } }
                        }
                        dl { class: "stats",
                            Stat { name: "Below", value: "{s.below * 100.0:.0}", unit: "%" }
                            Stat { name: "In your range", value: "{s.within * 100.0:.0}", unit: "%" }
                            Stat { name: "Above", value: "{s.above * 100.0:.0}", unit: "%" }
                        }
                        p { class: "fine", "Shares of " "{counted(s.count, \"reading\", \"readings\")}" ", not of time. The average is {glucose_text(s.mean, mg)}." }
                    } else { p { class: "muted", "No readings in this time." } }
                    Why { topic: "glucose" }
                }
                div { class: "tiles", FigureTile { name: "Glucose indicator", text: format!("{:.1} %", indicator.value.unwrap_or(0.0)), figure: indicator } }
                section { class: "card form",
                    h2 { "Your range" }
                    p { class: "muted", "Use the one that you agreed on with your doctor." }
                    // Written anew when the unit changes.
                    for unit in [mg] {
                        div { key: "{unit}", class: "pair",
                            label { class: "field", span { "From" } input { r#type: "text", inputmode: "decimal", initial_value: typed(range.low), onchange: move |e| bound(true, e.value()) } }
                            label { class: "field", span { "To" } input { r#type: "text", inputmode: "decimal", initial_value: typed(range.high), onchange: move |e| bound(false, e.value()) } }
                        }
                    }
                }
            }
        }
    }
}

/// Values that a device showed and no app sends.
#[component]
pub fn VitalsPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut kind = use_signal(|| 0usize);
    let value = use_signal(String::new);
    let time = use_signal(now_text);
    let chosen: Kind = VITALS[*kind.read()];
    let scales = app.profile.read().scales(false);
    let warm = chosen == Kind::BodyTemperature;
    let unit = if warm { scales.warmth_unit() } else { chosen.unit() };
    let (low, high) = chosen.possible();
    let (low, high) = if warm { (scales.warmth(low), scales.warmth(high)) } else { (low, high) };
    let save = move |()| {
        let mut value = value;
        let Some(v) = number(&value.peek()) else { return app.warn("Type the value.") };
        let vital = VITALS[*kind.peek()];
        if daily.add(
            Item::Vital(Vital { vital, value: if vital == Kind::BodyTemperature { scales.celsius(v) } else { v } }),
            moment(daily, &time.peek()),
            "",
        ) {
            value.set(String::new());
        }
    };
    rsx! {
        Head { title: "Other values" }
        DayPick { day: daily.day }
        section { class: "card form",
            Choice { label: "What was measured", options: VITALS.iter().map(|k| k.name().to_string()).collect::<Vec<_>>(), chosen: Some(*kind.read()), onchange: move |i| kind.set(i) }
            div { class: "pair",
                Field { label: "Value", unit, number: true, value, hint: "Between {low:.0} and {high:.0}" }
                Field { label: "Time", kind: "time", value: time }
            }
            SaveButton { disabled: value.read().trim().is_empty(), onclick: save }
        }
        div { class: "rows",
            if camera::has(Kind::RestingHeart) {
                Row { icon: Icon::Camera, tone: "heart", title: "Pulse by camera", text: "A fingertip on the lens, half a minute", onclick: move |()| open(app, Page::Camera(Kind::RestingHeart)) }
            }
            if camera::has(Kind::Breathing) {
                Row { icon: Icon::Camera, tone: "heart", title: "Breathing by camera", text: "The front camera counts the breaths", onclick: move |()| open(app, Page::Camera(Kind::Breathing)) }
            }
            Row { icon: Icon::Pulse, tone: "heart", title: "{chosen.name()} over time", onclick: move |()| app.open(Screen::Kind(chosen)) }
        }
        Entries { kinds: vec!["vital"], title: "This day" }
    }
}
