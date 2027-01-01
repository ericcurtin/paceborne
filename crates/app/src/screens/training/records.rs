// SPDX-License-Identifier: Apache-2.0
use super::{
    curves::{ticks, Curves, Series},
    parts::{Nothing, Why, Working},
    Training,
};
use crate::{
    model::{day_name, today, use_view, App, Screen},
    ui::{
        icons::Icon,
        parts::{Empty, Head, Segments, Stat},
    },
};
use chrono::Datelike;
use dioxus::prelude::*;
use paceborne_core::{
    sport::Sport,
    units::{clock, Units},
};
use paceborne_train::{
    best::{self, Kind, Mark},
    critical, insight, strengths,
};
use paceborne_words::{rsx, say};

pub fn text_of(mark: &Mark, units: Units) -> String {
    match mark.kind {
        Kind::RunTime(_) | Kind::RideTime(_) | Kind::SportTime(..) => clock(mark.value),
        Kind::LongestRun | Kind::LongestRide | Kind::LongestWalk | Kind::Longest(_) => units.distance_named(mark.value),
        Kind::BiggestClimb | Kind::MostClimbing => units.height(mark.value),
        Kind::Power(_) => say!("{:.0} W", mark.value),
    }
}

fn group(kind: &Kind) -> usize {
    match kind {
        Kind::RunTime(_) | Kind::LongestRun => 0,
        Kind::LongestWalk => 2,
        Kind::SportTime(s, _) | Kind::Longest(s) => match s {
            Sport::Wheelchair => 3,
            Sport::Handcycle => 4,
            _ => 5,
        },
        _ => 1,
    }
}

fn time_name(seconds: u32) -> String {
    match seconds {
        s if s < 60 => say!("{s} s"),
        s if s < 3600 => say!("{} min", s / 60),
        s => say!("{} h", f64::from(s) / 3600.0),
    }
}

#[component]
pub fn RecordsPage() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let units = app.profile.read().units;
    let all = training.all.read();
    let mut year = use_view("year", || None::<i32>);
    let mut years: Vec<i32> = all.iter().map(|i| i.entry.day.year()).collect();
    years.sort_unstable();
    years.dedup();
    years.reverse();
    let only = year.read().filter(|y| years.contains(y));
    let counted: Vec<insight::Insight> =
        all.iter().filter(|i| only.is_none_or(|y| i.entry.day.year() == y)).cloned().collect();
    let records = insight::records(&counted);
    let groups = ["Running", "Cycling", "Walking", "Wheelchair", "Handcycle", "Velomobile"];
    let has: Vec<usize> = (0..groups.len()).filter(|g| records.all().any(|(k, _)| group(k) == *g)).collect();
    let mut chosen = use_view("chosen", || None::<usize>);
    if has.is_empty() && only.is_none() {
        return rsx! {
            Head { title: "Records" }
            Working {}
            Nothing { div { class: "card", Empty { icon: Icon::Clock, title: "No records yet", text: "Your best times, longest outings and biggest climbs are found by themselves in what you record or bring in." } } }
        };
    }
    let now = chosen.read().filter(|c| has.contains(c)).or(has.first().copied()).unwrap_or(0);
    let curve = best::join_curves(counted.iter().map(|i| i.power.as_slice()));
    // The last weeks say nothing about a year that is over.
    let recent =
        |i: &&insight::Insight| only.is_none_or(|y| y == today().year()) && (today() - i.entry.day).num_days() <= 42;
    let fresh = best::join_curves(all.iter().filter(recent).map(|i| i.power.as_slice()));
    let list: Vec<(String, Vec<Mark>)> = records
        .all()
        .filter(|(k, _)| group(k) == now && !matches!(k, Kind::Power(_)))
        .map(|(k, m)| (k.name(), m.to_vec()))
        .collect();
    rsx! {
        Head { title: "Records" }
        Working {}
        if years.len() > 1 {
            div { class: "chips years", role: "group", "aria-label": "Year",
                button { class: "chip plain", "aria-pressed": "{only.is_none()}", onclick: move |_| year.set(None), "Ever" }
                for y in years {
                    button { key: "{y}", class: "chip plain", "aria-pressed": "{only == Some(y)}", onclick: move |_| year.set(Some(y)), "{y}" }
                }
            }
        }
        if has.is_empty() { p { class: "muted", "No records in this year." } }
        if has.len() > 1 {
            Segments { label: "Sport", options: has.iter().map(|g| groups[*g].to_string()).collect::<Vec<_>>(), chosen: has.iter().position(|g| *g == now).unwrap_or(0),
                onchange: { let has = has.clone(); move |i: usize| chosen.set(Some(has[i])) } }
        }
        if now == 1 && curve.len() > 2 { Power { curve, fresh, name: only.map_or_else(|| "Ever".to_string(), |y| y.to_string()) } }
        div { class: "rows records",
            for (name, marks) in list {
                div { key: "{name}", class: "record",
                    h3 { "{name}" }
                    for (i, m) in marks.into_iter().enumerate() {
                        button { key: "{i}", class: if i == 0 { "record-row first" } else { "record-row" },
                            onclick: { let id = m.activity.clone(); move |_| app.open(Screen::Activity(id.clone())) },
                            span { "{i + 1}." }
                            b { "{text_of(&m, units)}" }
                            span { "{day_name(m.day)}" }
                        }
                    }
                }
            }
        }
        Why { topic: "best-efforts" }
    }
}

/// The best mean power for every length of time.
#[component]
fn Power(curve: Vec<(u32, f64)>, fresh: Vec<(u32, f64)>, name: String) -> Element {
    let training = use_context::<Training>();
    let of = |list: &[(u32, f64)], name: &str, tone| {
        let at = |t: u32| list.iter().find(|(s, _)| *s == t).map(|(_, w)| *w);
        Series {
            name: name.into(),
            tone,
            values: curve.iter().map(|(t, _)| at(*t)).collect(),
            texts: curve.iter().map(|(t, _)| at(*t).map_or_else(String::new, |w| say!("{w:.0} W"))).collect(),
        }
    };
    let mut series = vec![of(&curve, &name, "one")];
    if fresh.len() > 2 {
        series.push(of(&fresh, "Last 6 weeks", "two"));
    }
    let high = curve.iter().map(|c| c.1).fold(0.0, f64::max);
    let names: Vec<String> = curve.iter().map(|(t, _)| time_name(*t)).collect();
    let each = curve.len().div_ceil(5).max(1);
    let marks: Vec<_> = names.iter().cloned().enumerate().step_by(each).collect();
    let grid = ticks(0.0, high).into_iter().map(|v| (v, say!("{v:.0} W"))).collect::<Vec<_>>();
    let start = curve.iter().position(|(t, _)| *t == 1200);
    let model = critical::critical_power(if fresh.len() > 2 { &fresh } else { &curve });
    let threshold = training.who.read().threshold_power;
    let weight = training.who.read().weight_kg;
    rsx! {
        section { class: "card",
            h2 { "Best power by time" }
            Curves { label: "Best mean power by length of time", series, names, marks, grid, start }
            dl { class: "stats",
                if let Some(t) = threshold {
                    Stat { name: "Threshold", value: "{t:.0}", unit: "W" }
                    if let Some(kg) = weight { Stat { name: "Per kilogram", value: "{t / kg:.1}", unit: "W/kg" } }
                }
                if let Some(c) = model { Stat { name: "Critical power", value: "{c.rate:.0}", unit: "W" } }
            }
            if let Some(all) = weight.and_then(|kg| strengths::strengths(&curve, kg, training.who.read().male)) {
                h3 { "What you are good at" }
                for s in all {
                    div { key: "{s.name}", class: "split worked power",
                        span { "{s.name}, {time_name(s.seconds)}" }
                        span { class: "meter", i { style: "width:{(s.share * 100.0).min(100.0):.0}%" } }
                        b { "{s.rate:.1}" }
                    }
                }
                p { class: "fine",
                    if let Some((most, least)) = strengths::apart(&all) { "You are best at {most.name.to_lowercase()}. {least.name} have the most room to grow." } else { "You are about equally good at all four." }
                    " In watts for a kilogram. A full bar is the best in the world."
                }
                Why { topic: "strengths", text: "How these are compared" }
            }
            Why { topic: "power-curve" }
            if model.is_some() { Why { topic: "critical", text: "What critical power is" } }
        }
    }
}
