// SPDX-License-Identifier: Apache-2.0
//! Everywhere that the user has been, on one map. It is made and stays on the device.

use super::{
    maps::{MapPage, Page},
    photos,
};
use crate::{
    atlas::Atlas,
    model::{App, Screen},
    ui::{
        icons::Icon,
        map::{use_chart, Layers},
        parts::{Empty, Head, Row, Segments, Stat, Switch},
    },
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::Datelike as _;
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    track::way,
    Sport,
};
use paceborne_map::{Heat, Overlay};
use paceborne_words::{rsx, say};
use std::{sync::Arc, time::Duration};

#[derive(Clone)]
struct Trip {
    sport: Sport,
    year: i32,
    meters: f64,
    /// The pieces without the gaps.
    ways: Arc<Vec<Vec<Pos>>>,
    shots: Vec<Shot>,
}

/// A photo that has a place.
#[derive(Clone, PartialEq)]
struct Shot {
    activity: String,
    pos: Pos,
    /// For the page, as base64.
    small: Arc<str>,
}

/// More would hide the map.
const SHOTS: usize = 60;

impl PartialEq for Trip {
    fn eq(&self, other: &Trip) -> bool {
        Arc::ptr_eq(&self.ways, &other.ways)
    }
}

type Kind = (&'static str, fn(Sport) -> bool);

const KINDS: [Kind; 5] = [
    ("All", |_| true),
    ("Runs", Sport::is_run),
    ("Walks", Sport::is_walk),
    ("Rides", Sport::is_ride),
    ("Other", |s| !s.is_run() && !s.is_walk() && !s.is_ride()),
];

/// What to look at first: not the whole world when somebody was once far away.
const HOME: f64 = 25_000.0;

fn around(trips: &[Trip], near: Option<Pos>) -> Option<Bounds> {
    let all = trips.iter().flat_map(|t| t.ways.iter().flatten().copied());
    Bounds::of(all.filter(|p| near.is_none_or(|n| n.distance(*p) < HOME)))
}

#[component]
pub fn HeatPage() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let chart = use_chart();
    let mut kind = use_signal(|| 0usize);
    let mut year = use_signal(|| 0usize);
    let trips = use_resource(move || {
        let activities = app.activities.read().clone();
        async move {
            let mut out = Vec::new();
            for (i, a) in activities.iter().filter(|a| a.sport.is_outdoor() && a.summary.meters > 50.0).enumerate() {
                let points = app.store().borrow().points(&a.id).unwrap_or_default();
                let ways: Vec<Vec<Pos>> = way(&points)
                    .split(Option::is_none)
                    .map(|w| w.iter().flatten().copied().collect::<Vec<Pos>>())
                    .filter(|w| w.len() > 1)
                    .collect();
                if !ways.is_empty() {
                    let year = crate::model::local(a.start_ms, a.offset_min).year();
                    let taken = app.store().borrow().photos(&a.id).unwrap_or_default();
                    let shot = |p: &paceborne_store::Photo| {
                        let pos = photos::place(p, &points, a.start_ms)?;
                        Some(Shot { activity: a.id.clone(), pos, small: STANDARD.encode(&p.small).into() })
                    };
                    let shots = taken.iter().filter_map(shot).collect();
                    out.push(Trip { sport: a.sport, year, meters: a.summary.meters, ways: Arc::new(ways), shots });
                }
                // Touches come first.
                if i % 4 == 3 {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }
            Arc::new(out)
        }
    });
    let years = use_memo(move || {
        let mut years: Vec<i32> = trips.read().iter().flat_map(|t| t.iter().map(|t| t.year)).collect();
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        years
    });
    let kinds = use_memo(move || {
        let has = |f: fn(Sport) -> bool| trips.read().iter().any(|t| t.iter().any(|t| f(t.sport)));
        let found: Vec<Kind> = KINDS.into_iter().filter(|k| has(k.1)).collect();
        // One kind needs no choice.
        if found.len() > 2 {
            found
        } else {
            vec![KINDS[0]]
        }
    });
    let chosen = use_memo(move || {
        let kinds = kinds.read();
        let of_kind = kinds.get(kind()).unwrap_or(&KINDS[0]).1;
        let of_year = year().checked_sub(1).and_then(|i| years.read().get(i).copied());
        let trips = trips.read();
        let all = trips.iter().flat_map(|t| t.iter());
        all.filter(|t| of_kind(t.sport) && of_year.is_none_or(|y| y == t.year)).cloned().collect::<Vec<Trip>>()
    });
    let heat = use_resource(move || {
        let trips = chosen.read().clone();
        async move {
            let made = tokio::task::spawn_blocking(move || Heat::new(trips.iter().flat_map(|t| t.ways.iter())));
            made.await.ok().filter(|h| !h.is_empty()).map(Arc::new)
        }
    });
    // The first view is made once. A choice does not move the map away.
    let mut placed = use_signal(|| false);
    use_effect(move || {
        let trips = trips.read();
        let Some(trips) = trips.as_ref().filter(|t| !t.is_empty()) else { return };
        if !*placed.peek() {
            placed.set(true);
            chart.fit(around(trips, trips[0].ways[0].first().copied()));
        }
    });
    let mut with_photos = use_signal(|| false);
    let shots = use_memo(move || {
        let chosen = chosen.read();
        chosen.iter().flat_map(|t| t.shots.iter().cloned()).take(SHOTS).collect::<Vec<Shot>>()
    });
    let layers = use_memo(move || {
        let heat = heat.read();
        let glow = heat.iter().flatten().map(|h| Overlay::Heat(h.clone()));
        let shots = shots.read();
        let seen = shots.iter().enumerate().filter(|_| with_photos());
        let pins = seen.map(|(i, s)| Overlay::Pin { pos: s.pos, text: format!("{}", i + 1) });
        Layers::new(glow.chain(pins).collect())
    });
    let loaded = trips.read().is_some();
    if loaded && trips.read().as_ref().is_some_and(|t| t.is_empty()) {
        return rsx! {
            Head { title: "Where you have been" }
            Empty { icon: Icon::Map, title: "No ways yet", text: "Every outdoor activity adds its way to this map. What you take often glows stronger." }
        };
    }
    let (count, meters) = (chosen.read().len(), chosen.read().iter().map(|t| t.meters).sum::<f64>());
    let mut names = vec!["All years".to_string()];
    names.extend(years.read().iter().take(3).map(i32::to_string));
    rsx! {
        MapPage { chart, title: "Where you have been", label: "Map of all your ways", layers: layers(),
            if !loaded {
                p { class: "muted", role: "status", "Gathering your ways\u{2026}" }
            } else {
                if kinds.read().len() > 1 {
                    Segments { label: "Sport", options: kinds.read().iter().map(|k| k.0.to_string()).collect::<Vec<_>>(), chosen: kind(), onchange: move |i| kind.set(i) }
                }
                if years.read().len() > 1 {
                    Segments { label: "Year", options: names, chosen: year(), onchange: move |i| year.set(i) }
                }
                dl { class: "stats tight",
                    Stat { name: "Activities", value: "{count}" }
                    Stat { name: "Distance", value: units.distance(meters), unit: units.long_name() }
                }
                div { class: "map-key",
                    span { "Once" }
                    i { style: "background:{glow(atlas.tint())}" }
                    span { "Often" }
                }
                if !shots.read().is_empty() {
                    Switch { title: "Photos", text: if shots.read().len() == SHOTS { say!("The newest {SHOTS}") } else { String::new() }, on: with_photos(), onchange: move |on| with_photos.set(on) }
                    if with_photos() {
                        div { class: "photos",
                            for (i, s) in shots.read().iter().enumerate() {
                                button { key: "{i}", "aria-label": "Photo {i + 1}, open its activity", onclick: { let id = s.activity.clone(); move |_| app.open(Screen::Activity(id.clone())) },
                                    img { src: "data:image/jpeg;base64,{s.small}", alt: "" }
                                    span { "{i + 1}" }
                                }
                            }
                        }
                    }
                }
                button { class: "button second", onclick: move |_| chart.fit(around(&chosen.read(), None)), "Show everything" }
                p { class: "fine", "Made on this device. Nobody else sees it." }
            }
        }
    }
}

/// The colours of the layer, for its key.
fn glow(theme: paceborne_map::style::Theme) -> String {
    let colors: Vec<String> = [0.1, 0.4, 0.7, 1.0]
        .into_iter()
        .map(|part| {
            let (color, alpha) = paceborne_map::heat::color(part, theme);
            format!("rgb({} {} {} / {alpha:.2})", color >> 16, color >> 8 & 255, color & 255)
        })
        .collect();
    format!("linear-gradient(90deg,{})", colors.join(","))
}

/// The way here from other screens.
#[component]
pub fn HeatRow() -> Element {
    let app = use_context::<App>();
    rsx! { Row { icon: Icon::Map, title: "Where you have been", text: "All your ways on one map", onclick: move |()| app.open(Screen::Map(Page::Heat)) } }
}
