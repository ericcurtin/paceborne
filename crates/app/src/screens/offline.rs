// SPDX-License-Identifier: Apache-2.0
//! Maps that are saved for places without a connection.

use super::maps::{bytes, with_maps, MapPage, Page};
use crate::{
    atlas::Atlas,
    model::{App, Screen},
    ui::{
        icons::{Glyph, Icon},
        map::{use_chart, Agree, Layers},
        parts::{Empty, Head, Row, Sheet, Stat},
    },
    ways,
};
use dioxus::prelude::*;
use paceborne_core::geo::{Bounds, Pos};
use paceborne_map::{
    offline::{haunts, Area, Estimate, KeepError, Progress, Shape, Wish},
    Maps, Missing, Overlay, Tone,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

/// Metres on each side of a route that are saved with it.
pub const BESIDE: f64 = 500.0;

/// A download that goes on while other screens are open.
#[derive(Clone)]
pub struct Loading {
    pub name: String,
    pub progress: Progress,
    stop: Arc<AtomicBool>,
}

enum Order {
    New(Wish),
    GoOn(i64),
}

fn load(app: App, atlas: Atlas, name: String, order: Order) {
    let mut loading = atlas.loading;
    if loading.peek().is_some() {
        return app.warn("One area is being saved. Wait for it, or stop it first.");
    }
    let stop = Arc::new(AtomicBool::new(false));
    loading.set(Some(Loading { name: name.clone(), progress: Progress::default(), stop: stop.clone() }));
    // It belongs to the app and not to the screen that asked for it.
    dioxus::core::spawn_forever(async move {
        let (send, mut news) = tokio::sync::watch::channel(Progress::default());
        let shelf = atlas.shelf();
        let halt = stop.clone();
        let mut work = tokio::task::spawn_blocking(move || {
            let report = |p: Progress| {
                send.send_if_modified(|old| {
                    let newer = p.done > old.done;
                    if newer {
                        *old = p;
                    }
                    newer
                });
                !halt.load(Ordering::Relaxed)
            };
            let maps: Arc<Maps> = shelf.maps();
            match &order {
                Order::New(wish) => maps.keep(wish, &report),
                Order::GoOn(id) => maps.keep_on(*id, &report),
            }
        });
        let done = loop {
            // A few times in a second is enough to look at.
            tokio::select! {
                done = &mut work => break done,
                () = tokio::time::sleep(std::time::Duration::from_millis(300)) => {
                    if news.has_changed().unwrap_or(false) {
                        let progress = *news.borrow_and_update();
                        if let Some(l) = loading.write().as_mut() { l.progress = progress; }
                    }
                }
            }
        };
        loading.set(None);
        atlas.again();
        match done {
            Ok(Ok(area)) if area.is_complete() => app.say(format!("{name} is saved.")),
            Ok(Ok(_)) if stop.load(Ordering::Relaxed) => app.say("Stopped. What was loaded is kept."),
            Ok(Ok(_)) => app.say(format!("One part of {name} is saved. Go on for the next one.")),
            Ok(Err(e)) => app.warn(trouble(&e)),
            Err(_) => app.warn("The area could not be saved."),
        }
    });
}

fn trouble(e: &KeepError) -> String {
    match e {
        KeepError::NotAllowed(name) => format!("{name} does not allow to save areas. Choose another map."),
        KeepError::TooLarge => "This area is too large. Come closer.".into(),
        KeepError::Missing(Missing::Off) => "Loading maps from the network is switched off.".into(),
        KeepError::Missing(Missing::NoNetwork) => "The connection was lost. What was loaded is kept.".into(),
        KeepError::Missing(Missing::Waiting(_) | Missing::Refused(_)) => {
            "The map server is busy. Go on a little later.".into()
        }
        KeepError::Missing(_) => "The map data could not be read.".into(),
        KeepError::Storage(_) => "The area could not be saved. Is the storage full?".into(),
    }
}

fn area_of(wish: &Wish) -> Option<Bounds> {
    match &wish.shape {
        Shape::Area(area) => Some(*area),
        Shape::Route { line, .. } => Bounds::of(line.iter().copied()),
    }
}

#[component]
pub fn Offline() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let mut open = use_signal(|| None::<i64>);
    let areas = use_resource(move || {
        let _ = atlas.turn.read();
        with_maps(atlas, |m| m.areas().unwrap_or_default())
    });
    let all = areas.read().clone().flatten();
    let chosen = open().and_then(|id| all.as_ref()?.iter().find(|a| a.id == id).cloned());
    let busy = atlas.loading.read().is_some();
    rsx! {
        Head { title: "Saved maps" }
        button { class: "button full", disabled: busy, onclick: move |_| app.open(Screen::Map(Page::Save)), Glyph { icon: Icon::Download, size: 20 } "Save an area" }
        Now {}
        match all {
            None => rsx! { p { class: "muted", role: "status", "Looking at what is saved" } },
            Some(all) if all.is_empty() && !busy => rsx! {
                Empty { icon: Icon::Map, title: "Nothing saved yet", text: "Save the map of a place before you go there. Then the map, the hills and the planner work there without a connection. A route can be saved from its own page." }
            },
            Some(all) => rsx! {
                div { class: "rows",
                    for a in all {
                        Row { key: "{a.id}", icon: if matches!(a.wish.shape, Shape::Route { .. }) { Icon::Route } else { Icon::Map }, title: a.wish.name.clone(),
                            text: if a.is_complete() { bytes(a.bytes) } else { format!("{}  \u{b7}  {} % of it", bytes(a.bytes), a.have * 100 / a.tiles.max(1)) },
                            onclick: move |()| open.set(Some(a.id)) }
                    }
                }
            },
        }
        Ready {}
        if let Some(a) = chosen {
            Sheet { title: a.wish.name.clone(), onclose: move |()| open.set(None),
                Small { area: a.clone() }
                dl { class: "stats",
                    Stat { name: "On this device", value: bytes(a.bytes) }
                    Stat { name: "Parts of the map", value: if a.is_complete() { a.tiles.to_string() } else { format!("{} of {}", a.have, a.tiles) } }
                }
                div { class: "actions",
                    button { class: "button second", onclick: move |_| {
                        open.set(None);
                        spawn(async move {
                            let done = with_maps(atlas, move |m| m.drop_area(a.id).is_ok()).await;
                            if done == Some(true) { app.say("Deleted.") } else { app.warn("The area could not be deleted.") }
                            atlas.again();
                        });
                    }, "Delete" }
                    if !a.is_complete() {
                        button { class: "button", disabled: busy, onclick: { let name = a.wish.name.clone(); move |_| { open.set(None); load(app, atlas, name.clone(), Order::GoOn(a.id)); } }, "Go on" }
                    }
                }
            }
        }
    }
}

/// An area where somebody goes out often.
#[derive(Clone, PartialEq)]
struct Haunt {
    name: String,
    area: Bounds,
    times: usize,
}

/// How many outings are looked at, the latest first.
const LOOKED: usize = 200;

/// Areas that are ready to be saved: those where the own outings are.
#[component]
fn Ready() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let mut open = use_signal(|| None::<Haunt>);
    let found = use_resource(move || {
        let _ = atlas.turn.read();
        let activities = app.activities.read();
        let ids: Vec<String> = activities
            .iter()
            .filter(|a| a.sport.is_outdoor() && a.summary.meters > 50.0)
            .take(LOOKED)
            .map(|a| a.id.clone())
            .collect();
        async move {
            let mut outings = Vec::new();
            for (i, id) in ids.iter().enumerate() {
                let points = app.store().borrow().points(id).unwrap_or_default();
                outings.extend(Bounds::of(points.iter().filter_map(|p| p.pos)));
                // Touches come first.
                if i % 4 == 3 {
                    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
                }
            }
            with_maps(atlas, move |m| {
                let kept = m.areas().unwrap_or_default();
                let has = |b: Bounds| {
                    let inside =
                        |a: Bounds| a.contains(Pos::new(b.south, b.west)) && a.contains(Pos::new(b.north, b.east));
                    kept.iter().any(|a| matches!(a.wish.shape, Shape::Area(a) if inside(a)))
                };
                let new = haunts(&outings).into_iter().filter(|(b, _)| !has(*b)).take(4);
                new.enumerate()
                    .map(|(i, (area, times))| {
                        let name = m
                            .whereabouts(area.center())
                            .map_or(format!("Your area {}", i + 1), |n| format!("Around {n}"));
                        Haunt { name, area, times }
                    })
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default()
        }
    });
    let found = found.read().clone().unwrap_or_default();
    if found.is_empty() {
        return rsx! {};
    }
    rsx! {
        h2 { "Where you go out" }
        div { class: "rows",
            for h in found {
                Row { key: "{h.name}{h.times}", icon: Icon::Download, title: h.name.clone(), text: "{h.times} outings there", onclick: move |()| open.set(Some(h.clone())) }
            }
        }
        if let Some(h) = open() {
            SaveWish { title: h.name.clone(), text: "The map and the heights of the area of your outings, with 2 kilometres around it.", wish: Wish::area(&h.name, h.area), onclose: move |()| open.set(None) }
        }
    }
}

/// A small map of a saved area.
#[component]
fn Small(area: ReadSignal<Area>) -> Element {
    let chart = use_chart();
    let layers = use_memo(move || {
        let wish = &area.read().wish;
        chart.fit(area_of(wish));
        Layers::new(match &wish.shape {
            Shape::Area(_) => vec![],
            Shape::Route { line, .. } => vec![Overlay::route(line.iter().copied(), Tone::Strong)],
        })
    });
    rsx! { div { class: "map-card low", crate::ui::map::MapView { chart, label: "The saved area", layers: layers(), still: true } } }
}

/// The download that runs now.
#[component]
pub fn Now() -> Element {
    let atlas = use_context::<Atlas>();
    let Some(l) = atlas.loading.read().clone() else { return rsx! {} };
    let p = l.progress;
    let part = if p.tiles == 0 { 0.0 } else { p.done as f64 / p.tiles as f64 * 100.0 };
    rsx! {
        section { class: "card", role: "status",
            div { class: "saving",
                div { b { "Saving {l.name}" } p { class: "fine", "{part:.0} %, {bytes(p.bytes)} loaded" } }
                button { class: "button small second", onclick: move |_| l.stop.store(true, Ordering::Relaxed), "Stop" }
            }
            div { class: "save-bar", role: "progressbar", "aria-label": "Saved so far", "aria-valuenow": "{part:.0}", "aria-valuemin": "0", "aria-valuemax": "100", i { style: "width:{part:.1}%" } }
        }
    }
}

/// What saving takes, in words.
#[component]
fn Cost(estimate: Option<Result<Estimate, KeepError>>) -> Element {
    match estimate {
        None => rsx! { p { class: "muted", role: "status", "Working out how much it is" } },
        Some(Err(e)) => rsx! { p { class: "tone-bad", role: "status", "{trouble(&e)}" } },
        Some(Ok(e)) if e.have >= e.tiles => {
            rsx! { p { class: "muted", role: "status", "All of it is on this device already. Saving keeps it here." } }
        }
        Some(Ok(e)) => rsx! {
            dl { class: "stats tight",
                Stat { name: "To load, about", value: bytes(e.bytes) }
                if e.downloads > 1 { Stat { name: "Downloads", value: e.downloads.to_string() } }
            }
            if e.downloads > 1 {
                p { class: "fine", "The map server allows a limited amount at a time. You start each part yourself." }
            }
        },
    }
}

/// Chooses an area by moving the map.
#[component]
pub fn SaveArea() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let chart = use_chart();
    let mut asks = use_signal(|| false);
    let mut naming = use_signal(|| false);
    use_hook(|| match ways::last_place(app) {
        Some(pos) => chart.go(pos, 12.6),
        None => chart.go(Pos::new(48.0, 9.0), 4.2),
    });
    let estimate = use_resource(move || {
        let area = chart.open_area();
        async move {
            let area = area?;
            // The hand rests first.
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            with_maps(atlas, move |m| m.estimate(&Wish::area("", area))).await
        }
    });
    let cost = estimate.read().clone().flatten();
    let can = matches!(&cost, Some(Ok(e)) if e.downloads <= 12);
    let far = matches!(&cost, Some(Ok(e)) if e.downloads > 12);
    rsx! {
        MapPage { chart, title: "Save an area", label: "Map to choose an area", frame: true,
            p { class: "muted", "Move the map until everything you need is inside the frame." }
            if far { p { class: "tone-bad", role: "status", "This area is too large. Come closer." } } else { Cost { estimate: cost } }
            button { class: "button lamp full", disabled: !can || atlas.loading.read().is_some(),
                onclick: move |_| if atlas.online() { naming.set(true) } else { asks.set(true) }, "Save this area" }
        }
        if *asks.read() { Agree { onclose: move |()| asks.set(false) } }
        if *naming.read() {
            super::routes::NameSheet { title: "Save the area", name: "", onclose: move |()| naming.set(false),
                onsave: move |name: String| {
                    naming.set(false);
                    if let Some(area) = chart.open_area() {
                        load(app, atlas, name.clone(), Order::New(Wish::area(&name, area)));
                        app.back();
                        if app.screen() != Screen::Map(Page::Offline) { app.open(Screen::Map(Page::Offline)); }
                    }
                } }
        }
    }
}

/// Asks before the map along a route is saved.
#[component]
pub fn SaveRoute(name: String, line: Vec<Pos>, onclose: EventHandler<()>) -> Element {
    let wish = Wish::route(&name, line, BESIDE);
    rsx! { SaveWish { title: "Save the map along this route", text: "The map and the heights, 500 metres to each side.", wish, onclose } }
}

/// Says what saving takes, and saves.
#[component]
fn SaveWish(title: String, text: String, wish: Wish, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let ask = wish.clone();
    let estimate = use_resource(move || {
        let wish = ask.clone();
        async move { with_maps(atlas, move |m| m.estimate(&wish)).await }
    });
    let cost = estimate.read().clone().flatten();
    let can = matches!(cost, Some(Ok(_)));
    if !atlas.online() {
        return rsx! { Agree { onclose } };
    }
    rsx! {
        Sheet { title, onclose,
            p { class: "muted", "{text}" }
            Cost { estimate: cost }
            button { class: "button full", disabled: !can || atlas.loading.read().is_some(), onclick: move |_| {
                onclose.call(());
                load(app, atlas, wish.name.clone(), Order::New(wish.clone()));
                if app.screen() != Screen::Map(Page::Offline) { app.open(Screen::Map(Page::Offline)); }
            }, "Save" }
        }
    }
}
