// SPDX-License-Identifier: Apache-2.0
//! The screens that are mostly a map.

use super::{routes, segments};
use crate::{
    atlas::Atlas,
    model::{local, App, Screen},
    ui::{
        charts::Line,
        icons::{Glyph, Icon},
        map::{use_chart, Agree, Chart, Drawn, Layers, MapView, Tap},
        parts::{Empty, Head, Row, Segments, Sheet, Stat, Switch},
    },
    ways::Saved,
};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    sport::Rate,
    track::way,
    units::{clock, Units},
    Activity, Point,
};
use paceborne_map::{
    overlay::{Ramp, Shade},
    style::{css, Kind, FACING, STEEP},
    Maps, Overlay, Source, Tone,
};
use paceborne_words::{rsx, say, Dated};
use std::{sync::Arc, time::Duration};

/// The screens about maps and routes.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    /// The way of an activity on the whole screen.
    Trace(String),
    /// The way so far, while something is recorded.
    Live,
    Routes,
    Route(String),
    /// Draws a route, or changes one that is there.
    Plan(Option<String>),
    /// Finds a round trip.
    Round,
    Settings,
    /// Maps for places without a connection.
    Offline,
    Save,
    /// Places that are left out of what is shared.
    Private,
    /// Places to cross a road, where nobody is chased.
    Crossings,
    Segments,
    SegmentMap,
    Segment(String),
    /// Makes a segment from an activity, or from a route.
    CutActivity(String),
    CutRoute(String),
    /// Everywhere that the user has been.
    Heat,
    /// Marked trails around a place, and one of them by its name.
    Trails,
    Trail(String),
    /// Routes that can be loaded.
    Ready,
    /// A flight over the way of an activity, or of a route.
    Fly(String),
    FlyRoute(String),
    /// The ground of an area from the side.
    Hills(Bounds),
    /// A route on paper.
    Paper(String),
}

impl Page {
    pub fn name(&self) -> &'static str {
        match self {
            Page::Trace(_) => "Map",
            Page::Live => "Map",
            Page::Routes => "Routes",
            Page::Route(_) => "Route",
            Page::Plan(_) => "Plan a route",
            Page::Round => "Suggest a loop",
            Page::Settings => "Maps",
            Page::Offline => "Saved maps",
            Page::Save => "Save an area",
            Page::Private => "Private places",
            Page::Crossings => "Crossings",
            Page::Segments | Page::SegmentMap => "Segments",
            Page::Heat => "Where you have been",
            Page::Trails => "Trails near you",
            Page::Ready => "Ready routes",
            Page::Trail(_) => "Trail",
            Page::Fly(_) | Page::FlyRoute(_) => "Fly over",
            Page::Hills(_) => "Hills in 3D",
            Page::Paper(_) => "Print",
            Page::Segment(_) => "Segment",
            Page::CutActivity(_) | Page::CutRoute(_) => "New segment",
        }
    }

    pub fn from_name(name: &str) -> Option<Page> {
        Some(match name {
            "live" => Page::Live,
            "routes" => Page::Routes,
            "plan" => Page::Plan(None),
            "round" => Page::Round,
            "settings" => Page::Settings,
            "offline" => Page::Offline,
            "save" => Page::Save,
            "private" => Page::Private,
            "crossings" => Page::Crossings,
            "segments" => Page::Segments,
            "segment-map" => Page::SegmentMap,
            "heat" => Page::Heat,
            "trails" => Page::Trails,
            "ready" => Page::Ready,
            _ => match name.split_once(':')? {
                ("trace", id) => Page::Trace(id.into()),
                ("route", id) => Page::Route(id.into()),
                ("plan", id) => Page::Plan(Some(id.into())),
                ("segment", id) => Page::Segment(id.into()),
                ("fly", id) => Page::Fly(id.into()),
                ("fly-route", id) => Page::FlyRoute(id.into()),
                ("paper", id) => Page::Paper(id.into()),
                ("cut", id) => Page::CutActivity(id.into()),
                ("cut-route", id) => Page::CutRoute(id.into()),
                _ => return None,
            },
        })
    }
}

#[component]
pub fn MapScreen(page: Page) -> Element {
    match page {
        Page::Trace(id) => rsx! { TracePage { id } },
        Page::Live => rsx! { super::live_map::LiveMap {} },
        Page::Routes => rsx! { routes::Routes {} },
        Page::Route(id) => rsx! { routes::RoutePage { id } },
        Page::Plan(id) => rsx! { routes::Planner { id, round: false } },
        Page::Round => rsx! { routes::Planner { id: None, round: true } },
        Page::Settings => rsx! { MapSettings {} },
        Page::Offline => rsx! { super::offline::Offline {} },
        Page::Save => rsx! { super::offline::SaveArea {} },
        Page::Private => rsx! { super::private::Private {} },
        Page::Crossings => rsx! { super::crossings::Crossings {} },
        Page::Heat => rsx! { super::heat::HeatPage {} },
        Page::Trails => rsx! { super::trails::TrailsPage {} },
        Page::Ready => rsx! { super::ready::ReadyPage {} },
        Page::Trail(name) => rsx! { super::trails::TrailPage { name } },
        Page::Fly(id) => rsx! { super::fly::FlyPage { id, route: false } },
        Page::FlyRoute(id) => rsx! { super::fly::FlyPage { id, route: true } },
        Page::Hills(area) => rsx! { super::hills::HillsPage { area } },
        Page::Paper(id) => rsx! { super::paper::PaperPage { id } },
        Page::Segments => rsx! { segments::SegmentList {} },
        Page::SegmentMap => rsx! { segments::SegmentMap {} },
        Page::Segment(id) => rsx! { segments::SegmentPage { id } },
        Page::CutActivity(id) => rsx! { segments::CutPage { id, route: false } },
        Page::CutRoute(id) => rsx! { segments::CutPage { id, route: true } },
    }
}

/// A map over the whole screen with a card of its own.
#[component]
pub fn MapPage(
    chart: Chart,
    title: String,
    #[props(default)] sub: String,
    label: String,
    #[props(default)] layers: Layers,
    #[props(default)] over: Layers,
    #[props(default)] contours: bool,
    #[props(default)] frame: bool,
    ontap: Option<EventHandler<Tap>>,
    ondraw: Option<EventHandler<Drawn>>,
    #[props(default = VNode::empty())] actions: Element,
    #[props(default = VNode::empty())] tools: Element,
    children: Element,
) -> Element {
    let app = use_context::<App>();
    let mut kinds = use_signal(|| false);
    rsx! {
        div { class: "map-page",
            MapView { chart, label, layers, over, contours, frame, ontap, ondraw, tools: rsx! { {tools} KindButton { onclick: move |()| kinds.set(true) } }, panel: children,
                header { class: "map-head",
                    button { class: "icon-button", "aria-label": "Back", onclick: move |_| { app.back(); }, Glyph { icon: Icon::Back } }
                    div { class: "head-text",
                        h1 { "{title}" }
                        if !sub.is_empty() { p { "{sub}" } }
                    }
                    div { class: "head-actions", {actions} }
                }
            }
            if *kinds.read() { KindSheet { area: chart.open_area(), onclose: move |()| kinds.set(false) } }
        }
    }
}

#[component]
fn KindButton(onclick: EventHandler<()>) -> Element {
    rsx! { button { class: "map-one", "aria-label": "Kind of map", onclick: move |_| onclick.call(()), Glyph { icon: Icon::Layers, size: 22 } } }
}

const WINDS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

/// Chooses what the map shows, for all maps of the app.
#[component]
fn KindSheet(area: Option<Bounds>, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let (now, hills) = (atlas.settings.read().kind, atlas.settings.read().heights.is_some());
    let photos = atlas.settings.read().photos.is_some() && (atlas.online() || now == Kind::Photo);
    let kinds = Kind::ALL.into_iter().filter(move |k| match k {
        Kind::Street | Kind::Winter => true,
        Kind::Photo => photos,
        _ => hills,
    });
    let name = |kind: Kind| match kind {
        Kind::Street => ("Street", "Quiet, with the ways to run on"),
        Kind::Outdoor => ("Outdoor", "With lines of equal height"),
        Kind::Winter => ("Winter", "Pale ground, as under snow"),
        Kind::Steep => ("Steepness", "How steep the ground is"),
        Kind::Facing => ("Sun side", "Which way the slopes face"),
        Kind::Photo => ("Satellite", "The ground from space in 2017, 10 m for each point"),
    };
    let legend: Vec<(String, String)> = match now {
        Kind::Steep => {
            let next = STEEP.iter().skip(1).map(|s| Some(s.0)).chain([None]);
            STEEP
                .iter()
                .zip(next)
                .map(|(s, next)| {
                    (css(s.1), next.map_or(format!("{}\u{b0} +", s.0), |n| say!("{}\u{2013}{n}\u{b0}", s.0)))
                })
                .collect()
        }
        Kind::Facing => FACING.iter().zip(WINDS).map(|(c, w)| (css(*c), w.to_string())).collect(),
        _ => vec![],
    };
    rsx! {
        Sheet { title: "Kind of map", onclose,
            div { class: "choices", role: "radiogroup", "aria-label": "Kind of map",
                for kind in kinds {
                    Choice { key: "{kind:?}", title: name(kind).0, text: name(kind).1, on: kind == now, onclick: move |()| atlas.set(|s| s.kind = kind) }
                }
            }
            if !legend.is_empty() {
                ul { class: "map-legend", "aria-label": "Colours",
                    for (color, text) in legend { li { key: "{text}", i { style: "background:{color}" } "{text}" } }
                }
                p { class: "fine", "Worked out from height data that is too coarse for short steep places. This is no avalanche forecast: read the bulletin of the region." }
            }
            if now == Kind::Photo {
                p { class: "fine", "The pictures come from EOX in Austria, which sees the part of the map you look at. They are kept on this device, but not in saved areas." }
            }
            if let Some(area) = area {
                Row { icon: Icon::Mountain, title: "Hills in 3D", text: "This part of the map from the side", onclick: move |()| { onclose.call(()); app.open(Screen::Map(Page::Hills(area))); } }
            }
            button { class: "button full", onclick: move |_| onclose.call(()), "Done" }
        }
    }
}

fn marked(points: &[Point]) -> Arc<[(Pos, f64)]> {
    points.iter().filter_map(|p| Some((p.pos?, p.dist))).collect()
}

/// What colours the way of an activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tint {
    Plain,
    Speed,
    Heart,
    Height,
}

/// A value for each place, made even over a stretch so that the colours are calm.
fn shaded(points: &[Point], tint: Tint) -> Vec<(Pos, Option<f64>)> {
    let around = |i: usize, meters: f64| {
        let at = points[i].dist;
        let from = points[..=i].partition_point(|p| p.dist < at - meters);
        let to = i + points[i..].partition_point(|p| p.dist <= at + meters);
        &points[from..to]
    };
    let mean = |part: &[Point], value: fn(&Point) -> Option<f64>| {
        let (mut sum, mut n) = (0.0, 0u32);
        for v in part.iter().filter(|p| p.moving).filter_map(value) {
            sum += v;
            n += 1;
        }
        (n > 0).then(|| sum / f64::from(n))
    };
    (0..points.len())
        .filter_map(|i| {
            let pos = points[i].pos?;
            let value = match tint {
                Tint::Plain => None,
                Tint::Speed => mean(around(i, 30.0), |p| p.speed.map(f64::from)),
                Tint::Heart => mean(around(i, 10.0), |p| p.heart.map(f64::from)),
                Tint::Height => {
                    let part = around(i, 35.0);
                    part.first().zip(part.last()).and_then(|(a, b)| {
                        let far = b.dist - a.dist;
                        (far > 15.0).then_some(f64::from(b.alt? - a.alt?) / far)
                    })
                }
            };
            Some((pos, value))
        })
        .collect()
}

/// The way of an activity as a picture in its page.
#[component]
pub fn TraceCard(id: String, points: ReadSignal<Vec<Point>>, pins: ReadSignal<Vec<(Pos, String)>>) -> Element {
    let app = use_context::<App>();
    let chart = use_chart();
    let layers = use_memo(move || {
        let points = points.read();
        let way: Arc<[Option<Pos>]> = way(&points).into();
        chart.fit(Bounds::of(way.iter().flatten().copied()));
        let mut all = vec![Overlay::Line { way, tone: Tone::Strong }, Overlay::Marks { way: marked(&points) }];
        all.extend(pins.read().iter().map(|(pos, text)| Overlay::Pin { pos: *pos, text: text.clone() }));
        Layers::new(all)
    });
    let atlas = use_context::<Atlas>();
    let names = use_resource(move || {
        let ends = {
            let points = points.read();
            let mut way = points.iter().filter_map(|p| p.pos);
            way.next().map(|first| (first, way.next_back().unwrap_or(first)))
        };
        // Asks again when the map is switched on.
        let _ = atlas.online();
        let shelf = atlas.shelf();
        async move {
            let (first, last) = ends?;
            let find = move || Some((shelf.maps().whereabouts(first)?, shelf.maps().whereabouts(last)));
            tokio::task::spawn_blocking(find).await.ok().flatten()
        }
    });
    let from_to = match &*names.read() {
        Some(Some((a, Some(b)))) if a != b => Some(say!("From {a} to {b}")),
        Some(Some((a, _))) => Some(a.clone()),
        _ => None,
    };
    rsx! {
        div { class: "map-card",
            MapView { chart, label: "The way of this activity", layers: layers(), still: true }
            if let Some(text) = from_to { p { class: "map-where", "{text}" } }
            button { class: "map-open", "aria-label": "Open the map", onclick: move |_| app.open(Screen::Map(Page::Trace(id.clone()))),
                span { Glyph { icon: Icon::Expand, size: 20 } }
            }
        }
    }
}

const TINTS: [(&str, Tint); 4] =
    [("Pace", Tint::Speed), ("Heart", Tint::Heart), ("Slope", Tint::Height), ("Plain", Tint::Plain)];

#[component]
fn TracePage(id: String) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let key = id.clone();
    let points = use_memo(move || app.store().borrow().points(&key).unwrap_or_default());
    let Some(a) = app.activity(&id).filter(|_| points.read().iter().any(|p| p.pos.is_some())) else {
        return rsx! {
            Head { title: "Map" }
            Empty { icon: Icon::Route, title: "No way to show", text: "This activity has no places, or it was deleted." }
        };
    };
    let chart = use_chart();
    let tints: Vec<(&str, Tint)> = {
        let points = points.read();
        let has = |t: Tint| t == Tint::Plain || shaded(&points, t).iter().filter(|p| p.1.is_some()).count() > 10;
        TINTS.into_iter().filter(|t| (t.1 != Tint::Speed || a.sport.rate() != Rate::None) && has(t.1)).collect()
    };
    let first = tints[0].1;
    let mut tint = use_signal(|| first);
    let layers = use_memo(move || {
        let points = points.read();
        let way: Arc<[Option<Pos>]> = way(&points).into();
        chart.fit(Bounds::of(way.iter().flatten().copied()));
        let shade = match tint() {
            Tint::Plain => None,
            Tint::Speed => Some(Shade::Speed),
            Tint::Heart => Some(Shade::Heart),
            Tint::Height => Some(Shade::Slope),
        };
        let line = match shade {
            Some(shade) => Overlay::Shaded { way: shaded(&points, tint()).into(), shade },
            None => Overlay::Line { way, tone: Tone::Strong },
        };
        Layers::new(vec![line, Overlay::Marks { way: marked(&points) }])
    });
    // The place on the way, in milliseconds from the start.
    let mut at = use_signal(|| None::<u32>);
    let mut playing = use_signal(|| false);
    let last = points.read().last().map_or(1, |p| p.t).max(1);
    let play = move |_| {
        if playing() {
            return playing.set(false);
        }
        playing.set(true);
        if at.peek().is_none_or(|t| t + 1000 >= last) {
            at.set(Some(0));
        }
        spawn(async move {
            // A short run takes half a minute, a long one a little more.
            let step = f64::from(last) / (28.0 + f64::from(last) / 600_000.0) * 0.125;
            while *playing.peek() {
                tokio::time::sleep(Duration::from_millis(125)).await;
                let next = at.peek().unwrap_or(0) + step as u32;
                at.set(Some(next.min(last)));
                if next >= last {
                    playing.set(false);
                }
            }
        });
    };
    let here: Option<Point> = at().and_then(|t| {
        let points = points.read();
        let i = points.partition_point(|p| p.t < t).min(points.len() - 1);
        points[i..].iter().chain(points[..i].iter().rev()).find(|p| p.pos.is_some()).cloned()
    });
    let over = here
        .as_ref()
        .and_then(|p| p.pos)
        .map_or_else(Layers::default, |pos| Layers::new(vec![Overlay::Here { pos, accuracy: None, heading: None }]));
    let graph = use_memo(move || graph(&points.read(), tint()));
    let keep = {
        let (id, sport) = (id.clone(), a.sport);
        move |_| {
            let title = app.activity(&id).map_or(String::new(), |a| a.title());
            let Some(route) = Saved::from_track(&title, sport, &points.peek()) else {
                return app.warn("This way is too short for a route.");
            };
            let to = route.id.clone();
            if atlas.book.keep(route) {
                app.open(Screen::Map(Page::Route(to)));
                app.say("Kept with your routes.");
            }
        }
    };
    let when = local(a.start_ms, a.offset_min).said("%-d %B %Y");
    let title = a.title();
    let flies = id.clone();
    let seconds = here.as_ref().map_or(0.0, |p| f64::from(p.t) / 1000.0);
    rsx! {
        MapPage { chart, title, sub: when, label: "The way of this activity", layers: layers(), over,
            actions: rsx! {
                button { class: "icon-button", "aria-label": "Keep as a route", onclick: keep, Glyph { icon: Icon::Route, size: 22 } }
                button { class: "icon-button", "aria-label": "Fly over it", onclick: move |_| app.open(Screen::Map(Page::Fly(flies.clone()))), Glyph { icon: Icon::Fly, size: 22 } }
            },
            if tints.len() > 1 {
                Segments { label: "Colour", options: tints.iter().map(|t| t.0.to_string()).collect::<Vec<_>>(),
                    chosen: tints.iter().position(|t| t.1 == tint()).unwrap_or(0),
                    onchange: { let tints = tints.clone(); move |i: usize| tint.set(tints[i].1) } }
            }
            Key { activity: a.clone(), points, tint: tint(), dark: atlas.tint() }
            div { class: "play",
                button { class: "round-button", "aria-label": if playing() { "Stop" } else { "Play the way" }, onclick: play,
                    Glyph { icon: if playing() { Icon::Pause } else { Icon::Go }, size: 22 }
                }
                div { class: "graph",
                    Line { values: graph.read().values.clone(), label: graph.read().label, tone: graph.read().tone, low: graph.read().low, high: graph.read().high, height: 44 }
                    input { r#type: "range", min: "0", max: "{last}", step: "1000", value: "{at().unwrap_or(0)}", "aria-label": "Time on the way", "aria-valuetext": "{clock(seconds)}",
                        style: "--part:{f64::from(at().unwrap_or(0)) / f64::from(last) * 100.0:.1}%",
                        oninput: move |e| { playing.set(false); at.set(e.value().parse::<f64>().ok().map(|v| v as u32)); } }
                }
            }
            if let Some(p) = here { Moment { activity: a, point: p, units } }
        }
    }
}

/// What the line over the slider shows: means over equal parts of the time.
#[derive(Clone, PartialEq)]
struct Graph {
    values: Vec<Option<f64>>,
    label: &'static str,
    tone: &'static str,
    low: Option<f64>,
    high: Option<f64>,
}

fn graph(points: &[Point], tint: Tint) -> Graph {
    const PARTS: usize = 120;
    let (label, tone, value): (_, _, fn(&Point) -> Option<f64>) = match tint {
        Tint::Speed => ("Speed over the time", "water", |p| p.speed.filter(|_| p.moving).map(f64::from)),
        Tint::Heart => ("Heart rate over the time", "heart", |p| p.heart.map(f64::from)),
        Tint::Height | Tint::Plain => ("Height over the time", "move", |p| p.alt.map(f64::from)),
    };
    let long = points.last().map_or(1, |p| p.t).max(1);
    let mut sums = vec![(0.0, 0u32); PARTS];
    for p in points {
        if let Some(v) = value(p) {
            let part = &mut sums[(u64::from(p.t) * PARTS as u64 / u64::from(long)).min(PARTS as u64 - 1) as usize];
            *part = (part.0 + v, part.1 + 1);
        }
    }
    let values: Vec<Option<f64>> = sums.into_iter().map(|(sum, n)| (n > 0).then(|| sum / f64::from(n))).collect();
    let mut known: Vec<f64> = values.iter().flatten().copied().collect();
    known.sort_by(f64::total_cmp);
    // A few very slow or fast moments do not press the rest flat.
    let at = |part: f64| known.get((known.len() as f64 * part) as usize).copied();
    let (low, high) = match tint {
        Tint::Speed => (at(0.03).map(|v| v * 0.9), at(0.97).map(|v| v * 1.05)),
        Tint::Heart => (at(0.0).map(|v| v - 3.0), at(0.999).map(|v| v + 1.0)),
        // Ten metres at least, or flat ground looks like hills.
        _ => (at(0.0).map(|v| v - 2.0), at(0.0).zip(at(0.999)).map(|(a, b)| b.max(a + 10.0))),
    };
    Graph { values, label, tone, low, high }
}

/// The numbers at one place of the way.
#[component]
fn Moment(activity: Activity, point: Point, units: Units) -> Element {
    let sport = activity.sport;
    let speed = point.speed.map(f64::from);
    rsx! {
        dl { class: "stats tight five",
            Stat { name: "Time", value: clock(f64::from(point.t) / 1000.0) }
            Stat { name: units.long_name(), value: units.distance(point.dist) }
            if sport.rate() != Rate::None { Stat { name: if sport.rate() == Rate::Speed { "Speed" } else { "Pace" }, value: units.rate(sport, speed) } }
            if let Some(h) = point.heart { Stat { name: "Heart rate", value: "{h}" } }
            if let Some(h) = point.alt { Stat { name: "Height", value: units.height(f64::from(h)) } }
        }
    }
}

/// What the colours mean.
#[component]
fn Key(activity: Activity, points: ReadSignal<Vec<Point>>, tint: Tint, dark: paceborne_map::style::Theme) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let sport = activity.sport;
    let shade = match tint {
        Tint::Plain => return rsx! {},
        Tint::Speed => Shade::Speed,
        Tint::Heart => Shade::Heart,
        Tint::Height => Shade::Slope,
    };
    let ramp = Ramp::fit(shade, dark, shaded(&points.read(), tint).iter().filter_map(|p| p.1));
    let name = |v: f64| match tint {
        Tint::Speed => units.rate(sport, Some(v)),
        Tint::Heart => format!("{v:.0}"),
        _ => format!("{}{:.0} %", if v < 0.0 { "\u{2212}" } else { "" }, v.abs() * 100.0),
    };
    let unit = match tint {
        Tint::Speed => units.rate_name(sport).to_string(),
        Tint::Heart => "bpm".into(),
        _ => "up or down".into(),
    };
    let colors: Vec<String> = ramp.colors.iter().map(|c| css(*c)).collect();
    rsx! {
        div { class: "map-key",
            span { "{name(ramp.low)}" }
            i { style: "background:linear-gradient(90deg,{colors.join(\",\")})" }
            span { "{name(ramp.high)} {unit}" }
        }
    }
}

/// Bytes for people.
pub fn bytes(n: u64) -> String {
    match n {
        0..=999_999 => say!("{} kB", n / 1000),
        1_000_000..=9_999_999 => say!("{:.1} MB", n as f64 / 1e6),
        _ => say!("{} MB", n / 1_000_000),
    }
}

/// Runs something with the maps on another thread and gives the answer when it is there.
pub async fn with_maps<T: Send + 'static>(
    atlas: Atlas,
    work: impl FnOnce(Arc<Maps>) -> T + Send + 'static,
) -> Option<T> {
    let shelf = atlas.shelf();
    tokio::task::spawn_blocking(move || work(shelf.maps())).await.ok()
}

#[component]
fn MapSettings() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let mut asks = use_signal(|| false);
    let mut room = use_resource(move || {
        let _ = atlas.turn.read();
        with_maps(atlas, |m| m.room().ok())
    });
    let s = atlas.settings.read().clone();
    let sample = *app.sample.read();
    let limits = [50u64, 200, 500, 1000];
    let heights: Vec<Source> = Source::heights();
    let sources: Vec<Source> = Source::maps();
    let keeps = use_resource(move || {
        let shelf = atlas.shelf();
        async move { tokio::task::spawn_blocking(move || shelf.keeps()).await.unwrap_or(true) }
    });
    let used = (*room.read()).flatten().flatten();
    let photos = s.photos.iter().filter(|_| s.kind == Kind::Photo);
    let mut credits: Vec<_> =
        std::iter::once(&s.map).chain(&s.heights).chain(photos).flat_map(|s| s.credits.clone()).collect();
    credits.dedup_by(|a, b| a.text == b.text);
    rsx! {
        Head { title: "Maps" }
        div { class: "columns",
            div {
                div { class: "rows",
                    Switch { title: "Load maps from the network", text: "Off, the app shows only what is saved on this device", on: s.online,
                        onchange: move |on| if on { asks.set(true) } else { atlas.set(|s| s.online = false) } }
                    Row { icon: Icon::Download, title: "Saved maps", text: "For places without a connection", onclick: move |()| app.open(Screen::Map(Page::Offline)) }
                    Row { icon: Icon::Lock, title: "Private places", text: "Left out of what you share", onclick: move |()| app.open(Screen::Map(Page::Private)) }
                }
                if !sample {
                    section { class: "card",
                        h2 { "Map" }
                        div { class: "choices", role: "radiogroup", "aria-label": "Map",
                            for source in sources {
                                {
                                    let on = source.id == s.map.id;
                                    let text = source.host().unwrap_or_default().to_string();
                                    let name = source.name.clone();
                                    rsx! { Choice { key: "{source.id}", title: name, text, on, onclick: move |()| { let source = source.clone(); atlas.set(|s| s.map = source); } } }
                                }
                            }
                        }
                    }
                    section { class: "card",
                        h2 { "Heights of the land" }
                        p { class: "fine", "For hills on the map, the climb of a route and the view from above." }
                        div { class: "choices", role: "radiogroup", "aria-label": "Heights",
                            for source in heights {
                                {
                                    let on = s.heights.as_ref().is_some_and(|h| h.id == source.id);
                                    let text = source.host().unwrap_or_default().to_string();
                                    let name = source.name.clone();
                                    rsx! { Choice { key: "{source.id}", title: name, text, on, onclick: move |()| { let source = source.clone(); atlas.set(|s| s.heights = Some(source)); } } }
                                }
                            }
                            Choice { title: "None", text: "Flat map", on: s.heights.is_none(), onclick: move |()| atlas.set(|s| s.heights = None) }
                        }
                    }
                }
            }
            div {
                section { class: "card",
                    h2 { "Kept on this device" }
                    if !sample && keeps() == Some(false) {
                        p { class: "tone-bad", role: "alert", "Nothing can be kept here now. Is the storage full?" }
                    }
                    dl { class: "stats",
                        Stat { name: "Looked at", value: used.as_ref().map_or("\u{2013}".into(), |r| bytes(r.loose)) }
                        Stat { name: "Saved areas", value: used.as_ref().map_or("\u{2013}".into(), |r| bytes(r.kept)) }
                    }
                    div { class: "field", span { "Room for what was looked at, in MB" }
                        Segments { label: "Room in megabytes", options: limits.iter().map(u64::to_string).collect::<Vec<_>>(),
                            chosen: limits.iter().position(|l| l << 20 == s.limit).unwrap_or(1),
                            onchange: move |i: usize| atlas.set(|s| s.limit = limits[i] << 20) }
                    }
                    button { class: "button second small", onclick: move |_| {
                        spawn(async move {
                            let done = with_maps(atlas, |m| m.clear().is_ok()).await;
                            if done == Some(true) { app.say("Cleared. Saved areas are still here.") } else { app.warn("The maps could not be cleared.") }
                            room.restart();
                        });
                    }, "Clear what was looked at" }
                }
                section { class: "card",
                    h2 { "Credits" }
                    ul { class: "credits",
                        for c in credits {
                            li { key: "{c.text}", if c.link.is_empty() { "{c.text}" } else { a { href: "{c.link}", "{c.text}" } } }
                        }
                    }
                }
            }
        }
        if *asks.read() { Agree { onclose: move |()| asks.set(false) } }
    }
}

/// One of a list, with a mark on the chosen one.
#[component]
pub fn Choice(title: String, #[props(default)] text: String, on: bool, onclick: EventHandler<()>) -> Element {
    rsx! {
        button { class: "choice-row", role: "radio", "aria-checked": "{on}", onclick: move |_| onclick.call(()),
            span { class: "row-text", b { "{title}" } if !text.is_empty() { span { "{text}" } } }
            if on { Glyph { icon: Icon::Check, size: 20 } }
        }
    }
}

/// The way to the map settings from the general ones.
#[component]
pub fn SettingsRow() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    rsx! {
        Row { icon: Icon::Map, title: "Maps", text: "Network, heights and storage", value: if atlas.online() { "On" } else { "Off" },
            onclick: move |()| app.open(Screen::Map(Page::Settings)) }
    }
}
