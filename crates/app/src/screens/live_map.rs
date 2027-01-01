// SPDX-License-Identifier: Apache-2.0
//! The map while something is recorded: the way so far, and the user in the middle of it.

use super::maps::{MapPage, Page};
use crate::{
    model::{App, Screen},
    run,
    ui::{
        icons::{Glyph, Icon},
        map::{use_chart, Chart, Layers, MapView},
        parts::Stat,
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    sport::Rate,
    units::{clock, Units},
    Command, Phase,
};
use paceborne_formats::course::{Course, Turn};
use paceborne_map::{Overlay, Tone};
use paceborne_session::WayState;
use paceborne_tracker::{link::Ask, Way};
use paceborne_words::rsx;
use std::sync::Arc;

/// The way so far, fetched in parts.
#[derive(Clone, Copy, PartialEq)]
struct SoFar {
    /// What is drawn into the map. It grows in steps, because each one is a new picture.
    fixed: Signal<Arc<[Option<Pos>]>>,
    /// All that is known.
    all: Signal<Vec<Option<Pos>>>,
}

/// So many new places are drawn over the map before they become a part of it.
const STEP: usize = 40;

fn use_way(app: App) -> SoFar {
    let way = SoFar { fixed: use_signal(|| Arc::from([])), all: use_signal(Vec::new) };
    use_future(move || async move {
        let SoFar { mut fixed, mut all } = way;
        let mut next = 0;
        loop {
            let link = app.link.peek().clone();
            if let Some(link) = link.filter(|_| *app.awake.peek()) {
                let status = tokio::task::spawn_blocking(move || link.ask(&Ask::Way(next))).await;
                if let Some(Way { places, next: n }) = status.ok().flatten().and_then(|s| s.way) {
                    if n < next {
                        all.write().clear();
                    }
                    if n != next && !places.is_empty() {
                        all.write().extend(places);
                    }
                    next = n;
                    if all.peek().len() >= fixed.peek().len() + STEP
                        || (fixed.peek().is_empty() && all.peek().len() > 1)
                    {
                        let now: Arc<[Option<Pos>]> = all.peek().as_slice().into();
                        fixed.set(now);
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
        }
    });
    way
}

/// The route that is followed. It stays the same during a recording.
fn use_course(app: App) -> Signal<Option<Arc<Course>>> {
    let mut course = use_signal(|| None);
    let follows = use_memo(move || app.live.read().as_ref().is_some_and(|s| s.state.way.is_some()));
    use_effect(move || {
        let link = app.link.peek().clone();
        if let Some(link) = link.filter(|_| follows()) {
            spawn(async move {
                let status = tokio::task::spawn_blocking(move || link.ask(&Ask::Course)).await.ok().flatten();
                course.set(status.and_then(|s| s.course).map(Arc::new));
            });
        }
    });
    course
}

fn below(way: SoFar, course: Signal<Option<Arc<Course>>>) -> Layers {
    let way = way.fixed.read().clone();
    let mut all = Vec::new();
    if let Some(course) = &*course.read() {
        let line: Vec<Pos> = course.places.iter().map(|p| p.pos).collect();
        all.push(Overlay::route(line.iter().copied(), Tone::Quiet));
        all.push(Overlay::Arrows { way: line.into() });
    }
    if !way.is_empty() {
        all.push(Overlay::Line { way, tone: Tone::Strong });
    }
    Layers::new(all)
}

/// Half of a way there and back.
#[component]
pub fn TurnRound() -> Element {
    rsx! {
        div { class: "turn", role: "status", TurnSign { degrees: Some(180.0) } span { b { "Turn round here" } span { "Half of the way is done" } } }
    }
}

/// Where to go next on a route, for a short look.
#[component]
pub fn NextTurn(way: WayState, units: Units) -> Element {
    let left = units.distance_named(way.left);
    if way.finished {
        return rsx! { div { class: "turn", role: "status", TurnSign { degrees: None } span { b { "You have arrived" } span { "{way.name}" } } } };
    }
    if way.is_off {
        let (meters, degrees) = way.back;
        return rsx! {
            div { class: "turn off", role: "alert",
                // The words name a direction of the compass, so this is a needle and not a turn.
                span { class: "turn-sign", "aria-hidden": "true",
                    svg { view_box: "0 0 40 40", path { transform: "rotate({degrees:.0} 20 20)", d: "M20 33V8M11 17L20 7L29 17" } }
                }
                span { b { "Off the route" } span { "It is {units.height(meters)} to the {wind(degrees)}" } }
            }
        };
    }
    let Some((cue, meters)) = way.next else {
        return rsx! { div { class: "turn", TurnSign { degrees: Some(0.0) } span { b { "On to the end" } span { "{left} left" } } } };
    };
    rsx! {
        div { class: "turn",
            TurnSign { degrees: turn_degrees(cue.turn) }
            span { b { "{near(meters, units)}" } span { "{super::routes::phrase(&cue, units)}" } }
            span { class: "turn-left",
                b { "{left}" }
                span { if let Some(up) = way.up { "left, {units.height(up)} up" } else { "left" } }
            }
        }
    }
}

/// Metres that change calmly.
fn near(meters: f64, units: Units) -> String {
    if meters >= 950.0 {
        return units.distance_named(meters);
    }
    units.height((meters / 10.0).round() * 10.0)
}

fn wind(degrees: f64) -> &'static str {
    let names = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];
    names[(degrees.rem_euclid(360.0) / 45.0).round() as usize % 8]
}

fn turn_degrees(turn: Turn) -> Option<f64> {
    Some(match turn {
        Turn::Left => -90.0,
        Turn::SlightLeft => -42.0,
        Turn::SharpLeft => -135.0,
        Turn::Right => 90.0,
        Turn::SlightRight => 42.0,
        Turn::SharpRight => 135.0,
        Turn::Straight => 0.0,
        Turn::UTurn => 180.0,
        _ => return None,
    })
}

/// An arrow that comes from below and leaves in a direction; a flag when there is none.
#[component]
fn TurnSign(degrees: Option<f64>) -> Element {
    let Some(degrees) = degrees else {
        return rsx! { span { class: "turn-sign", "aria-hidden": "true", Glyph { icon: Icon::Here, size: 30 } } };
    };
    let (sin, cos) = degrees.to_radians().sin_cos();
    let back = degrees.abs() > 170.0;
    // The bend, and the tip of the arrow.
    let sharp = cos < -0.3;
    let (x, y) =
        if back { (22.0, 14.0) } else { (20.0 - (7.0 + 2.0 * cos.abs()) * sin, if sharp { 8.0 } else { 20.0 }) };
    let long = if sharp { 21.0 } else { 15.0 };
    let (tx, ty) = if back { (11.0, 29.0) } else { (x + long * sin, y - long * cos) };
    let wing = |a: f64| {
        let (s, c) = (degrees + a).to_radians().sin_cos();
        format!("{:.1} {:.1}", tx - 9.0 * s, ty + 9.0 * c)
    };
    let way =
        if back { "M28 35V17a8.5 8.5 0 0 0-17 0V28".to_string() } else { format!("M{x:.1} 35V{y:.1}L{tx:.1} {ty:.1}") };
    rsx! {
        span { class: "turn-sign", "aria-hidden": "true",
            svg { view_box: "0 0 40 40", path { d: "{way}" } path { d: "M{wing(38.0)}L{tx:.1} {ty:.1}L{wing(-38.0)}" } }
        }
    }
}

/// The newest part of the way, and where the user is.
fn above(app: App, way: SoFar) -> Layers {
    let live = app.live.read().as_ref().map(|s| (s.state.live.pos, s.state.live.accuracy));
    let all = way.all.read();
    let Some(pos) = live.and_then(|l| l.0).or_else(|| all.last().copied().flatten()) else { return Layers::default() };
    let from = way.fixed.read().len().saturating_sub(1).min(all.len());
    let tail: Vec<Option<Pos>> = all[from..].iter().copied().chain([Some(pos)]).collect();
    // Where to, from places far enough apart to mean something.
    let before = all.iter().rev().take(40).flatten().find(|p| p.distance(pos) > 8.0);
    let heading = before.map(|p| p.bearing(pos));
    let accuracy = live.and_then(|l| l.1).map(f64::from);
    Layers::new(vec![Overlay::Line { way: tail.into(), tone: Tone::Strong }, Overlay::Here { pos, accuracy, heading }])
}

/// Keeps the user in the middle until the map is moved by hand.
fn use_follow(app: App, chart: Chart, zoom: f64) {
    let mut first = use_signal(|| true);
    let mut last = use_signal(|| None::<Pos>);
    use_effect(move || {
        let Some(pos) = app.live.read().as_ref().and_then(|s| s.state.live.pos) else { return };
        if *first.peek() {
            first.set(false);
            last.set(Some(pos));
            chart.go(pos, zoom);
        } else if last.peek().is_none_or(|l| l.distance(pos) > 5.0) {
            last.set(Some(pos));
            chart.follow(pos);
        }
    });
}

/// The map as a part of the live screen. A touch opens the large one.
#[component]
pub fn LiveCard() -> Element {
    let app = use_context::<App>();
    let chart = use_chart();
    let way = use_way(app);
    use_follow(app, chart, 15.6);
    let course = use_course(app);
    let layers = use_memo(move || below(way, course));
    let known = app.live.read().as_ref().is_some_and(|s| s.state.live.pos.is_some()) || !way.all.read().is_empty();
    rsx! {
        div { class: "map-card live-map",
            if known {
                MapView { chart, label: "The way so far", layers: layers(), over: above(app, way), still: true }
            } else {
                p { class: "map-wait muted", role: "status", "The map comes with the first position." }
            }
            button { class: "map-open", "aria-label": "Open the map", onclick: move |_| app.open(Screen::Map(Page::Live)),
                span { Glyph { icon: Icon::Expand, size: 20 } }
            }
        }
    }
}

/// The map over the whole screen.
#[component]
pub fn LiveMap() -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let chart = use_chart();
    let way = use_way(app);
    use_follow(app, chart, 16.2);
    let course = use_course(app);
    let layers = use_memo(move || below(way, course));
    let phase = use_memo(move || app.live.read().as_ref().map(|s| s.state.live.phase));
    // The live screen below shows the end and opens what was recorded.
    use_effect(move || {
        if matches!(phase(), None | Some(Phase::Finished)) {
            spawn(async move {
                if *app.path.peek().last().unwrap_or(&Screen::Today) == Screen::Map(Page::Live) {
                    app.back();
                }
            });
        }
    });
    let Some(status) = app.live.read().clone() else { return rsx! {} };
    let live = status.state.live;
    let paused = live.phase == Phase::Paused;
    let has_rate = live.sport.rate() != Rate::None;
    let all = move |_| {
        let known = way.all.peek();
        let course = course.peek();
        let route = course.iter().flat_map(|c| c.places.iter().map(|p| p.pos));
        chart.look_at(Bounds::of(known.iter().flatten().copied().chain(route)));
    };
    let here = move |_| {
        if let Some(pos) = app.live.peek().as_ref().and_then(|s| s.state.live.pos) {
            chart.go(pos, 16.2);
        }
    };
    let moved = *chart.moved.read();
    rsx! {
        MapPage { chart, title: live.sport.name(), sub: if paused { "Paused" } else { "" }, label: "Map of the way so far", layers: layers(), over: above(app, way),
            tools: rsx! {
                button { class: "map-one", "aria-label": "The whole way", onclick: all, Glyph { icon: Icon::Route, size: 22 } }
                button { class: "map-one", "aria-label": "Follow me", "aria-pressed": "{!moved}", onclick: here, Glyph { icon: Icon::Here, size: 22 } }
            },
            if let Some(way) = &status.state.way { NextTurn { way: way.clone(), units } }
            if let Some(race) = &status.state.race { super::segments::RaceStrip { race: race.clone(), units } }
            div { class: "live-strip",
                dl { class: "stats tight",
                    if has_rate { Stat { name: "Distance", value: units.distance(live.meters), unit: units.long_name() } }
                    Stat { name: "Time", value: clock(live.moving_s) }
                    if has_rate { Stat { name: if live.sport.rate() == Rate::Speed { "Speed" } else { "Pace" }, value: units.rate(live.sport, live.speed), unit: units.rate_name(live.sport) } }
                    if let Some(h) = live.heart { Stat { name: "Heart rate", value: "{h}" } }
                }
                button { class: "round-button lamp", "aria-label": if paused { "Go on" } else { "Pause" },
                    onclick: move |_| run::tell(app, Ask::Do(if paused { Command::Resume } else { Command::Pause })),
                    Glyph { icon: if paused { Icon::Go } else { Icon::Pause }, size: 26 }
                }
            }
        }
    }
}
