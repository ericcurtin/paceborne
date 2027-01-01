// SPDX-License-Identifier: Apache-2.0
//! Segments: the list, one with its times, and the page that makes one from a part of a way.

use super::{
    maps::{MapPage, Page},
    routes::{Grounds, NameSheet},
};
use crate::{
    atlas::Atlas,
    model::{local, App, Screen},
    segments::{same_kind, Mine, Rival, Try},
    ui::{
        charts::{Beside, RouteShape},
        icons::{Glyph, Icon},
        map::{use_chart, Layers, Tap},
        parts::{Empty, Head, Row, Segments, Sheet, Stat, Stepper, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    sport::Rate,
    track::way,
    units::{clock, Units},
    Activity, Point, Sport,
};
use paceborne_formats::course::Course;
use paceborne_map::{Overlay, Tone};
use paceborne_route::{
    segment::{NoMatch, SHORTEST},
    Segment,
};
use paceborne_session::RaceState;
use paceborne_words::{rsx, say, Dated};
use std::sync::Arc;

/// A cut runs from one kept place to another, so it comes out a little shorter than asked for.
const LEAST: f64 = SHORTEST + 20.0;

const LONG: [&str; 4] = ["Any", "Short", "Middle", "Long"];
const STEEP: [&str; 3] = ["Any", "Flat", "Hilly"];
const SURFACE: [&str; 3] = ["Any", "Paved", "Unpaved"];

/// Short is under a kilometre, long is over three. Hilly climbs two metres in a hundred, and the
/// surface is that of more than half of it.
fn fits(m: &Mine, long: usize, steep: usize, surface: usize) -> bool {
    let s = &m.segment;
    let of_length = match long {
        1 => s.meters < 1000.0,
        2 => (1000.0..=3000.0).contains(&s.meters),
        3 => s.meters > 3000.0,
        _ => true,
    };
    let hilly = s.up.map(|up| up / s.meters.max(1.0) >= 0.02);
    let paved = m.mix.and_then(|m| m.is_paved());
    of_length && (steep == 0 || hilly == Some(steep == 2)) && (surface == 0 || paved == Some(surface == 1))
}

fn facts(m: &Mine, units: Units) -> String {
    let mut text = units.distance_named(m.segment.meters);
    if let Some(up) = m.segment.up.filter(|u| *u >= 5.0) {
        text += &say!("  \u{b7}  {} up", units.height(up));
    }
    if let Some(paved) = m.mix.and_then(|m| m.is_paved()) {
        text += &say!("  \u{b7}  {}", if paved { "paved" } else { "unpaved" });
    }
    text
}

/// With fewer segments than this the list is short enough to read without a choice.
const MANY: usize = 5;

#[component]
pub fn SegmentList() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    use_hook(|| atlas.segments.refresh());
    use_hook(|| atlas.segments.survey(atlas.shelf(), atlas.settings.peek().online));
    let units = app.profile.read().units;
    let all = atlas.segments.all.read();
    let mut long = use_signal(|| 0usize);
    let mut steep = use_signal(|| 0usize);
    let mut surface = use_signal(|| 0usize);
    let unknown = all.iter().filter(|m| m.mix.and_then(|m| m.is_paved()).is_none()).count();
    let mut order: Vec<&Mine> = all.iter().filter(|m| fits(m, long(), steep(), surface())).collect();
    order.sort_by_key(|m| !m.segment.starred);
    // The newest way is the likeliest one to take a part of.
    let newest =
        app.activities.read().iter().find(|a| a.sport.is_outdoor() && a.summary.meters > 500.0).map(|a| a.id.clone());
    rsx! {
        Head { title: "Segments" }
        if let Some(id) = newest {
            button { class: "button full", onclick: move |_| app.open(Screen::Map(Page::CutActivity(id.clone()))), Glyph { icon: Icon::Plus, size: 20 } "Make one from my last activity" }
        }
        if all.len() > 1 {
            div { class: "rows", Row { icon: Icon::Map, title: "All on one map", text: "Touch a line to open it", onclick: move |()| app.open(Screen::Map(Page::SegmentMap)) } }
        }
        if all.len() >= MANY {
            div { class: "field", span { "Length" } Segments { label: "Length", options: LONG.map(String::from).to_vec(), chosen: long(), onchange: move |i| long.set(i) } }
            div { class: "field", span { "Ground" } Segments { label: "Ground", options: STEEP.map(String::from).to_vec(), chosen: steep(), onchange: move |i| steep.set(i) } }
            div { class: "field", span { "Surface" } Segments { label: "Surface", options: SURFACE.map(String::from).to_vec(), chosen: surface(), onchange: move |i| surface.set(i) } }
            if surface() > 0 && unknown > 0 {
                p { class: "fine", if unknown == 1 { "The surface of one segment is not known." } else { "The surface of {unknown} segments is not known." } " It is looked up on the map." }
            }
        }
        if order.is_empty() && !all.is_empty() {
            p { class: "muted", role: "status", "No segment of yours is like that." }
        } else if order.is_empty() {
            Empty { icon: Icon::Flag, title: "No segments yet", text: "Take a hill or a lap out of an activity or a route. Your times on it are found in everything that you recorded." }
        } else {
            div { class: "rows",
                for m in order {
                    button { key: "{m.segment.id}", class: "row", onclick: { let id = m.segment.id.clone(); move |_| app.open(Screen::Map(Page::Segment(id.clone()))) },
                        span { class: "route-thumb", "aria-hidden": "true", RouteShape { points: m.segment.line.clone(), small: true } }
                        span { class: "row-text", b { "{m.segment.name}" } span { "{facts(m, units)}" } }
                        if m.segment.starred { span { class: "tone-lamp", "aria-label": "Starred", Glyph { icon: Icon::Star, size: 18 } } }
                        if let Some(best) = m.best() { span { class: "row-value", "{clock(best.seconds)}" } }
                        Glyph { icon: Icon::Next, size: 18 }
                    }
                }
            }
        }
        Looking {}
        p { class: "fine", "Segments and times stay on this device." }
    }
}

/// The segment under a touch.
fn touched<'a>(all: &'a [Mine], tap: &Tap) -> Option<&'a Mine> {
    let far = |m: &Mine| m.segment.line.iter().map(|p| p.distance(tap.pos)).fold(f64::INFINITY, f64::min);
    let near = all.iter().map(|m| (far(m), m)).filter(|(far, _)| *far < tap.reach);
    near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, m)| m)
}

/// All own segments on one map.
#[component]
pub fn SegmentMap() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let chart = use_chart();
    let layers = use_memo(move || {
        let all = atlas.segments.all.read();
        chart.fit(Bounds::of(all.iter().flat_map(|m| m.segment.line.iter().copied())));
        let lines = all.iter().map(|m| Overlay::route(m.segment.line.iter().copied(), Tone::Strong));
        let pins = all
            .iter()
            .enumerate()
            .filter_map(|(i, m)| Some(Overlay::Pin { pos: *m.segment.line.first()?, text: format!("{}", i + 1) }));
        Layers::new(lines.chain(pins).collect())
    });
    let open = move |id: &str| app.open(Screen::Map(Page::Segment(id.into())));
    let all = atlas.segments.all.read();
    rsx! {
        MapPage { chart, title: "Your segments", label: "Map of your segments", layers: layers(),
            ontap: move |tap: Tap| {
                let id = touched(&atlas.segments.all.peek(), &tap).map(|m| m.segment.id.clone());
                if let Some(id) = id { open(&id) }
            },
            p { class: "muted", if all.is_empty() { "You have no segments yet." } else { "The numbers stand where each one begins." } }
            div { class: "rows",
                for (i, m) in all.iter().enumerate() {
                    button { key: "{m.segment.id}", class: "row", onclick: { let id = m.segment.id.clone(); move |_| open(&id) },
                        span { class: "row-text", b { "{i + 1}  {m.segment.name}" } span { "{facts(m, units)}" } }
                        if let Some(best) = m.best() { span { class: "row-value", "{clock(best.seconds)}" } }
                        Glyph { icon: Icon::Next, size: 18 }
                    }
                }
            }
        }
    }
}

#[component]
fn Looking() -> Element {
    let atlas = use_context::<Atlas>();
    let busy = *atlas.segments.busy.read();
    rsx! { p { class: "fine", role: "status", if busy { "Looking for your times\u{2026}" } } }
}

/// The way to the segments from other screens.
#[component]
pub fn SegmentsRow() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let text = match atlas.segments.all.read().len() {
        0 => "Your times on a hill or a lap".to_string(),
        1 => "One segment".into(),
        n => say!("{n} segments"),
    };
    rsx! { Row { icon: Icon::Flag, title: "Segments", text, onclick: move |()| app.open(Screen::Map(Page::Segments)) } }
}

fn first_time(n: usize) -> String {
    match n {
        1 => "Your best time".into(),
        2 => "Second best".into(),
        3 => "Third best".into(),
        n => say!("Number {n} of your times"),
    }
}

/// The segments that an activity went over, and the button for a new one.
#[component]
pub fn ActivitySegments(activity: Activity) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    use_hook(|| atlas.segments.refresh());
    let all = atlas.segments.all.read();
    let mut found: Vec<(&Mine, usize, &Try)> = all
        .iter()
        .filter(|m| !m.segment.dangerous)
        .filter_map(|m| m.tries.iter().enumerate().find(|(_, t)| t.activity == activity.id).map(|(i, t)| (m, i, t)))
        .collect();
    found.sort_by_key(|(_, _, t)| t.from);
    let id = activity.id.clone();
    let mut asks = use_signal(|| false);
    let others = all.iter().filter(|m| may_match(m, &activity) && !m.tries.iter().any(|t| t.activity == activity.id));
    let others: Vec<Segment> = others.map(|m| m.segment.clone()).collect();
    rsx! {
        if *asks.read() { Missed { id: id.clone(), segments: others.clone(), onclose: move |()| asks.set(false) } }
        section { class: "card",
            div { class: "section-head", style: "margin:0",
                h2 { "Segments" }
                button { class: "button small second", onclick: move |_| app.open(Screen::Map(Page::CutActivity(id.clone()))), "New segment" }
            }
            if found.is_empty() {
                p { class: "muted", "None on this way. Make one from a hill or a lap, and your times on it are compared." }
            }
            div { class: "rows flat",
                for (m, i, t) in found {
                    Row { key: "{m.segment.id}", icon: if i == 0 && m.tries.len() > 1 { Icon::Medal } else { Icon::Flag }, tone: if i == 0 && m.tries.len() > 1 { "lamp" } else { "" },
                        title: m.segment.name.clone(), text: if m.tries.len() > 1 { first_time(i + 1) } else { "Your first time".to_string() }, value: clock(t.seconds),
                        onclick: { let id = m.segment.id.clone(); move |()| app.open(Screen::Map(Page::Segment(id.clone()))) } }
                }
            }
            if !others.is_empty() {
                button { class: "text-button", onclick: move |_| asks.set(true), "Is one missing?" }
            }
        }
    }
}

fn may_match(m: &Mine, activity: &Activity) -> bool {
    !m.segment.dangerous && same_kind(m.segment.sport, activity.sport)
}

/// Why an activity has no time on a segment, in words.
fn reason(why: NoMatch, units: Units) -> String {
    match why {
        NoMatch::Start => "You passed near it, but not its start.".into(),
        NoMatch::End => "You began it, but did not come to its end.".into(),
        NoMatch::Direction => "You went the other way round.".into(),
        NoMatch::Left { after, by } => {
            say!("After {} you were {} beside the way.", units.distance_named(after), units.height(by))
        }
    }
}

/// A segment without a time, for the user to see.
#[derive(Clone, PartialEq)]
struct Miss {
    name: String,
    why: String,
    segment: Vec<Pos>,
    /// The part of the way near it.
    way: Vec<Pos>,
    /// Where it does not fit.
    at: Option<Pos>,
}

fn miss(s: &Segment, way: &[Pos], why: NoMatch, units: Units) -> Miss {
    let near = |p: &&Pos| s.line.iter().step_by(3).any(|a| a.distance(**p) < 200.0);
    let at = match why {
        NoMatch::Start => s.line.first(),
        NoMatch::End => s.line.last(),
        NoMatch::Direction => None,
        NoMatch::Left { after, .. } => {
            let last = s.line.len().saturating_sub(1);
            s.line.get(((after / s.meters.max(1.0) * last as f64).round() as usize).min(last))
        }
    };
    let way = way.iter().filter(near).copied().collect();
    Miss { name: s.name.clone(), why: reason(why, units), segment: s.line.clone(), way, at: at.copied() }
}

/// The segments near a way that got no time from it, each with the reason.
#[component]
fn Missed(id: String, segments: Vec<Segment>, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let found = use_hook(|| {
        let points = app.store().borrow().points(&id).unwrap_or_default();
        let way: Vec<Pos> = points.iter().filter_map(|p| p.pos).step_by(5).collect();
        let near = |s: &&Segment| s.line.iter().step_by(4).any(|a| way.iter().any(|b| a.distance(*b) < 60.0));
        let why = |s: &Segment| Some(miss(s, &way, s.find(&points).err()?, units));
        segments.iter().filter(near).filter_map(why).collect::<Vec<_>>()
    });
    rsx! {
        Sheet { title: "Segments without a time", onclose,
            if found.is_empty() {
                p { class: "muted", "No other segment is near this way." }
            } else {
                p { class: "fine", "The wide line is the segment, the thin one is your way. The ring shows where they part." }
            }
            ul { class: "reasons",
                for m in found {
                    li { b { "{m.name}" } span { "{m.why}" }
                        Beside { segment: m.segment, way: m.way, at: m.at }
                    }
                }
            }
        }
    }
}

/// One segment with all times.
#[component]
pub fn SegmentPage(id: String) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let chart = use_chart();
    let mut more = use_signal(|| false);
    let mut renames = use_signal(|| false);
    let mut rivals = use_signal(|| false);
    let mut goal = use_signal(|| None::<f64>);
    let mut every = use_signal(|| false);
    let mut compares = use_signal(|| false);
    let over = use_signal(Layers::default);
    use_hook(|| atlas.segments.refresh());
    use_hook(|| atlas.segments.survey(atlas.shelf(), atlas.settings.peek().online));
    let key = id.clone();
    let layers = use_memo(move || {
        let Some(m) = atlas.segments.get(&key) else { return Layers::default() };
        let line = &m.segment.line;
        chart.fit(Bounds::of(line.iter().copied()));
        Layers::new(vec![
            Overlay::route(line.iter().copied(), Tone::Strong),
            Overlay::Arrows { way: line.as_slice().into() },
        ])
    });
    let Some(m) = atlas.segments.get(&id) else {
        return rsx! {
            Head { title: "Segment" }
            Empty { icon: Icon::Flag, title: "This segment is gone", text: "It was deleted." }
        };
    };
    let s = m.segment.clone();
    let shown = if every() { m.tries.len() } else { 5 };
    let best = m.best().map_or(0.0, |t| t.seconds);
    let latest = m.last().and_then(|l| m.tries.iter().position(|t| t == l)).map(|i| (i, m.tries[i].clone()));
    let keep = {
        let s = s.clone();
        move |change: &dyn Fn(&mut Segment)| {
            let mut next = s.clone();
            change(&mut next);
            atlas.segments.keep(next);
        }
    };
    let (star, named, danger, aim) = (keep.clone(), keep.clone(), keep.clone(), keep);
    let gone = s.id.clone();
    let start = s.goal_s.unwrap_or(if best > 0.0 { best } else { s.meters / 3.0 });
    rsx! {
        MapPage { chart, title: s.name.clone(), sub: s.sport.name(), label: "The segment", layers: layers(), over: over(),
            actions: rsx! {
                button { class: "icon-button", "aria-label": "Star", "aria-pressed": "{s.starred}", onclick: move |_| star(&|s| s.starred = !s.starred),
                    span { class: if s.starred { "tone-lamp" }, Glyph { icon: Icon::Star, size: 22 } }
                }
                button { class: "icon-button", "aria-label": "More", onclick: move |_| more.set(true), Glyph { icon: Icon::More, size: 22 } }
            },
            dl { class: "stats tight",
                Stat { name: "Distance", value: units.distance(s.meters), unit: units.long_name() }
                if let Some(up) = s.up.filter(|u| *u >= 5.0) { Stat { name: "Climb", value: units.height(up) } }
                if !s.dangerous && best > 0.0 { Stat { name: "Best", value: clock(best) } }
                if let (Some(g), false) = (s.goal_s, s.dangerous) { Stat { name: "Goal", value: clock(g) } }
            }
            if let Some(mix) = m.mix { Grounds { mix } }
            if let Some(r) = m.rival.as_ref().filter(|_| !s.dangerous) { p { "You race {r.name} here: {clock(r.seconds)}." } }
            if s.dangerous {
                p { class: "muted", "Marked as dangerous. Your times are hidden, and nothing races you here." }
            } else if compares() && m.tries.len() > 1 {
                super::compare::Compare { mine: m.clone(), over, onclose: move |()| compares.set(false) }
            } else if m.tries.is_empty() {
                p { class: "muted", "No time yet. Go over it from its start to its end, and your time appears here." }
            } else {
                if let Some((i, t)) = latest.filter(|_| m.tries.len() > 1) {
                    p { class: "muted", "The last time: {clock(t.seconds)}, " if i == 0 { "your best." } else { "{gap(t.seconds - best)} behind your best." } }
                }
                ol { class: "tries",
                    for (i, t) in m.tries.iter().take(shown).enumerate() {
                        li { key: "{t.activity}-{t.from}",
                            button { onclick: { let id = t.activity.clone(); move |_| app.open(Screen::Activity(id.clone())) },
                                span { class: "place", "{i + 1}" }
                                span { class: "row-text", b { "{clock(t.seconds)}" } span { "{day(app, t)}" } }
                                span { class: "try-more",
                                    if s.sport.rate() != Rate::None { span { "{units.rate(s.sport, Some(s.meters / t.seconds.max(1.0)))} {units.rate_name(s.sport)}" } }
                                    if let Some(h) = t.avg_heart { span { "{h:.0} bpm" } }
                                }
                            }
                        }
                    }
                }
                div { class: "actions",
                    if m.tries.len() > shown { button { class: "button small second", onclick: move |_| every.set(true), "All {m.tries.len()} times" } }
                    if m.tries.len() > 1 { button { class: "button small second", onclick: move |_| compares.set(true), "Compare two" } }
                }
            }
            Looking {}
        }
        if *more.read() {
            Sheet { title: s.name.clone(), onclose: move |()| more.set(false),
                div { class: "rows flat",
                    Row { icon: Icon::Edit, title: "Change the name", onclick: move |()| { more.set(false); renames.set(true); } }
                    if !s.dangerous { Row { icon: Icon::Flag, title: "Set a goal", value: s.goal_s.map(clock).unwrap_or_default(), onclick: move |()| { more.set(false); goal.set(Some((start / 5.0).round() * 5.0)); } } }
                    if !s.dangerous { Row { icon: Icon::People, title: "Race another person", value: m.rival.as_ref().map(|r| r.name.clone()).unwrap_or_default(), onclick: move |()| { more.set(false); rivals.set(true); } } }
                    if !s.dangerous && m.rival.is_none() && m.tries.len() > 1 { Switch { title: "Race the last time", text: "And not your best one", on: m.chase_last, onchange: { let id = s.id.clone(); move |on| atlas.segments.chase_last(&id, on) } } }
                    Switch { title: "Dangerous", text: "Hides the times and stops the race there", on: s.dangerous, onchange: move |on| danger(&|s| s.dangerous = on) }
                    Row { icon: Icon::Trash, tone: "heart", title: "Delete", onclick: move |()| {
                        more.set(false);
                        app.back();
                        if atlas.segments.delete(&gone) { app.say("The segment was deleted. Your activities are unchanged."); }
                    } }
                }
            }
        }
        if *renames.read() {
            NameSheet { title: "Name of the segment", name: s.name.clone(), onclose: move |()| renames.set(false),
                onsave: move |text: String| { renames.set(false); named(&|s| s.name.clone_from(&text)); } }
        }
        if *rivals.read() {
            RivalSheet { id: s.id.clone(), rival: m.rival.clone(), onclose: move |()| rivals.set(false) }
        }
        if let Some(seconds) = goal() {
            Sheet { title: "Goal", onclose: move |()| goal.set(None),
                if best > 0.0 { p { class: "muted", "Your best time is {clock(best)}." } }
                Stepper { label: "Time to reach", text: clock(seconds), onstep: move |d: i32| goal.set(Some((seconds + f64::from(d) * 5.0).max(5.0))) }
                div { class: "actions",
                    if s.goal_s.is_some() { button { class: "button second", onclick: { let aim = aim.clone(); move |_| { goal.set(None); aim(&|s| s.goal_s = None); } }, "No goal" } }
                    button { class: "button", onclick: move |_| { goal.set(None); aim(&|s| s.goal_s = Some(seconds)); }, "Save" }
                }
            }
        }
    }
}

/// Who to race on a segment. Only the time is known, so that person goes at one speed.
#[component]
fn RivalSheet(id: String, rival: Option<Rival>, onclose: EventHandler<()>) -> Element {
    let atlas = use_context::<Atlas>();
    let old = rival.is_some();
    let rival = rival.unwrap_or_default();
    let whole = rival.seconds.round() as u32;
    let mut name = use_signal(|| rival.name.clone());
    let mut minutes = use_signal(|| if old { (whole / 60).to_string() } else { String::new() });
    let mut rest = use_signal(|| if old { format!("{:02}", whole % 60) } else { String::new() });
    let number = |s: &str| if s.trim().is_empty() { Some(0u32) } else { s.trim().parse().ok() };
    let seconds =
        number(&minutes.read()).zip(number(&rest.read()).filter(|s| *s < 60)).map(|(m, s)| f64::from(m * 60 + s));
    let ready = seconds.filter(|s| (5.0..36_000.0).contains(s)).filter(|_| !name.read().trim().is_empty());
    let (keep, none) = (id.clone(), id);
    rsx! {
        Sheet { title: "Race another person", onclose,
            div { class: "form",
                label { class: "field", span { "Name" } input { maxlength: "40", initial_value: "{name}", oninput: move |e| name.set(e.value()) } }
                div { class: "pair",
                    label { class: "field", span { "Minutes" } input { inputmode: "numeric", maxlength: "3", initial_value: "{minutes}", oninput: move |e| minutes.set(e.value()) } }
                    label { class: "field", span { "Seconds" } input { inputmode: "numeric", maxlength: "2", initial_value: "{rest}", oninput: move |e| rest.set(e.value()) } }
                }
                p { class: "fine", "While you record, you see and hear how far you are ahead or behind. The other one is taken to go at one speed all the way." }
                div { class: "actions",
                    if old { button { class: "button second", onclick: move |_| { atlas.segments.against(&none, None); onclose.call(()); }, "Race my own time" } }
                    button { class: "button", disabled: ready.is_none(), onclick: move |_| {
                        let Some(seconds) = ready else { return };
                        atlas.segments.against(&keep, Some(Rival { name: name.peek().trim().into(), seconds }));
                        onclose.call(());
                    }, "Save" }
                }
            }
        }
    }
}

fn gap(seconds: f64) -> String {
    if seconds < 60.0 {
        say!("{:.0} s", seconds.max(1.0))
    } else {
        clock(seconds)
    }
}

pub fn day(app: App, t: &Try) -> String {
    let offset = app.activity(&t.activity).map_or(0, |a| a.offset_min);
    local(t.start_ms, offset).said("%-d %B %Y")
}

/// A route as if somebody had gone it, with a place at least every 10 metres.
pub fn as_points(course: &Course) -> Vec<Point> {
    let mut out = Vec::new();
    for w in course.places.windows(2) {
        let long = (w[1].dist - w[0].dist).max(0.0);
        let steps = (long / 10.0).ceil().max(1.0) as u32;
        for i in 0..steps {
            let part = f64::from(i) / f64::from(steps);
            let alt = w[0].alt.zip(w[1].alt).map(|(a, b)| a + (b - a) * part as f32);
            let pos = w[0].pos.moved(w[0].pos.bearing(w[1].pos), long * part);
            out.push(Point { pos: Some(pos), dist: w[0].dist + long * part, alt, ..Point::default() });
        }
    }
    out.extend(course.places.last().map(|p| Point { pos: Some(p.pos), dist: p.dist, alt: p.alt, ..Point::default() }));
    out
}

/// The end that a touch moves, and where to: the passes near the finger, and of those the one that
/// is nearest along the way to one of the ends.
fn nearest(points: &[Point], tap: &Tap, ends: (f64, f64)) -> Option<(bool, f64)> {
    let far = |p: &Point| p.pos.map_or(f64::INFINITY, |pos| pos.distance(tap.pos));
    let closest = points.iter().map(&far).fold(f64::INFINITY, f64::min);
    let reach = closest + 15.0;
    let near = points.iter().filter(|p| closest <= tap.reach * 2.0 && far(p) <= reach);
    let along = near.flat_map(|p| [(true, p.dist, (p.dist - ends.0).abs()), (false, p.dist, (p.dist - ends.1).abs())]);
    along.min_by(|a, b| a.2.total_cmp(&b.2)).map(|(first, dist, _)| (first, dist))
}

fn at(points: &[Point], dist: f64) -> Option<Pos> {
    let i = points.partition_point(|p| p.dist < dist).min(points.len().checked_sub(1)?);
    points[i..].iter().chain(points[..i].iter().rev()).find_map(|p| p.pos)
}

/// Makes a segment from a part of an activity or of a route.
#[component]
pub fn CutPage(id: String, route: bool) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let chart = use_chart();
    let mut naming = use_signal(|| false);
    let (points, sport): (Arc<Vec<Point>>, Sport) = use_hook(|| {
        if route {
            atlas.book.get(&id).map(|r| (as_points(&r.course), r.course.sport))
        } else {
            let points = app.store().borrow().points(&id).unwrap_or_default();
            app.activity(&id).map(|a| (points, a.sport))
        }
        .map(|(p, s)| (Arc::new(p), s))
        .unwrap_or_default()
    });
    let long = points.last().map_or(0.0, |p| p.dist);
    let mut ends = use_signal(|| {
        let from = (long * 0.3).min(long - LEAST).max(0.0);
        (from, (from + 1000.0).min(long * 0.7).max(from + LEAST))
    });
    let whole = points.clone();
    let layers = use_memo(move || {
        let way: Arc<[Option<Pos>]> = way(&whole).into();
        chart.fit(Bounds::of(way.iter().flatten().copied()));
        Layers::new(vec![Overlay::Line { way, tone: Tone::Quiet }])
    });
    let part = points.clone();
    let over = use_memo(move || {
        let (from, to) = ends();
        let inside: Vec<Point> = part.iter().filter(|p| p.dist >= from && p.dist <= to).cloned().collect();
        let mut out = vec![Overlay::Line { way: way(&inside).into(), tone: Tone::Strong }];
        for (name, dist) in [("B", to), ("A", from)] {
            out.extend(at(&part, dist).map(|pos| Overlay::Pin { pos, text: name.into() }));
        }
        Layers::new(out)
    });
    if points.iter().filter(|p| p.pos.is_some()).nth(5).is_none() || long < LEAST {
        return rsx! {
            Head { title: "New segment" }
            Empty { icon: Icon::Flag, title: "No way to cut", text: "This is too short for a segment, or it has no places." }
        };
    }
    let (from, to) = ends();
    let mut move_end = move |first: bool, to: f64| {
        let (a, b) = *ends.peek();
        ends.set(if first { (to.clamp(0.0, b - LEAST), b) } else { (a, to.max(a + LEAST).min(long)) });
    };
    let touched = points.clone();
    let source = points.clone();
    let step = if long > 20_000.0 { 25 } else { 10 };
    rsx! {
        MapPage { chart, title: "New segment", label: "Map of the way. Enter moves the nearer end", layers: layers(), over: over(),
            ontap: move |tap: Tap| {
                let hit = nearest(&touched, &tap, *ends.peek());
                if let Some((first, dist)) = hit { move_end(first, dist); }
            },
            p { class: "muted", "Set where it starts and ends, or touch the way." }
            for (first, name, value) in [(true, "A", from), (false, "B", to)] {
                label { key: "{name}", class: "play cut",
                    b { "{name}" }
                    input { r#type: "range", min: "0", max: "{long:.0}", step: "{step}", value: "{value:.0}", "aria-label": if first { "Start" } else { "End" }, "aria-valuetext": "{units.distance_named(value)}",
                        style: "--part:{value / long * 100.0:.1}%",
                        oninput: move |e| if let Ok(v) = e.value().parse::<f64>() { move_end(first, v); } }
                    span { "{units.distance(value)}" }
                }
            }
            button { class: "button lamp full", onclick: move |_| naming.set(true), "Save {units.distance_named(to - from)}" }
        }
        if *naming.read() {
            NameSheet { title: "Name of the segment", name: "", onclose: move |()| naming.set(false),
                onsave: move |name: String| {
                    naming.set(false);
                    let id = format!("segment-{}", paceborne_tracker::link::now_ms());
                    let Some(segment) = Segment::cut(&id, &name, sport, &source, from, to) else {
                        return app.warn("This part is too short, or it has no places.");
                    };
                    if atlas.segments.keep(segment) {
                        app.back();
                        app.open(Screen::Map(Page::Segment(id)));
                    }
                } }
        }
    }
}

/// The seconds between two times, for reading at a glance.
pub fn versus(ahead: f64) -> (&'static str, String) {
    let size = apart(ahead);
    match ahead.abs().round() {
        s if s < 1.0 => ("", "Even".into()),
        _ if ahead > 0.0 => ("ahead", say!("{size} ahead")),
        _ => ("behind", say!("{size} behind")),
    }
}

fn apart(ahead: f64) -> String {
    let s = ahead.abs().round();
    if s < 60.0 {
        say!("{s} s")
    } else {
        clock(s)
    }
}

fn beside(ahead: f64, who: &str) -> String {
    let size = apart(ahead);
    match versus(ahead).0 {
        "ahead" => say!("{size} ahead of {who}"),
        "behind" => say!("{size} behind {who}"),
        _ => say!("Even with {who}"),
    }
}

/// The race with an own time or another person on a segment, while recording.
#[component]
pub fn RaceStrip(race: RaceState, units: Units) -> Element {
    let part = race.done / (race.done + race.left).max(1.0) * 100.0;
    let (tone, against) = race.ahead.map(versus).unzip();
    let first = race.ahead.is_none();
    rsx! {
        div { class: "duel", role: if race.finished { "status" },
            div { class: "duel-line",
                b { class: "duel-name", "{race.name}" }
                b { class: "duel-gap {tone.unwrap_or_default()}",
                    match (race.finished, race.ahead) {
                        (true, Some(a)) if a > 0.0 => "New best".to_string(),
                        (true, None) => "First time".into(),
                        _ => against.unwrap_or_default(),
                    }
                }
            }
            div { class: "duel-bar", i { style: "width:{part:.1}%" } }
            div { class: "duel-line muted",
                span { "{clock(race.seconds)}" }
                span {
                    if let (Some(beat), Some(who)) = (race.beat, race.who.as_ref()) {
                        "{beside(beat, who)}"
                    } else if race.finished {
                        match race.ahead {
                            Some(a) if a > 0.0 => say!("{} faster than before", apart(a)),
                            Some(_) => say!("Against your best time, {}", units.distance_named(race.done)),
                            None => units.distance_named(race.done),
                        }
                    } else if first { "No time to beat yet" } else if let Some(who) = &race.who { "Against {who}, {units.distance_named(race.left)} left" } else if race.other { "Your last time, {units.distance_named(race.left)} left" } else { "{units.distance_named(race.left)} left" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_route::Mix;

    #[test]
    fn says_who_is_ahead() {
        assert_eq!(beside(3.0, "Mira"), "3 s ahead of Mira");
        assert_eq!(beside(-9.2, "Mira"), "9 s behind Mira");
        assert_eq!(beside(0.2, "Mira"), "Even with Mira");
    }

    #[test]
    fn shows_where_a_way_leaves_a_segment() {
        let here = Pos::new(52.0, 4.0);
        let line: Vec<Pos> = (0..=50).map(|i| here.moved(90.0, f64::from(i) * 10.0)).collect();
        let s = Segment { line: line.clone(), meters: 500.0, ..Segment::default() };
        let far = here.moved(0.0, 5000.0);
        let m = miss(&s, &[line[3], far], NoMatch::Left { after: 250.0, by: 70.0 }, Units::Metric);
        assert_eq!((m.at, m.way.len()), (Some(line[25]), 1));
        assert_eq!(miss(&s, &line, NoMatch::End, Units::Metric).at, Some(line[50]));
    }

    #[test]
    fn a_list_can_be_made_shorter() {
        let of = |meters, up| Mine::new(Segment { meters, up, ..Segment::default() });
        assert!(fits(&of(400.0, None), 0, 0, 0) && fits(&of(400.0, Some(20.0)), 1, 2, 0));
        assert!(!fits(&of(400.0, Some(20.0)), 2, 0, 0) && !fits(&of(400.0, Some(20.0)), 1, 1, 0));
        assert!(fits(&of(5000.0, Some(20.0)), 3, 1, 0));
        // Without heights nobody knows, and without a map the surface stays open.
        assert!(!fits(&of(400.0, None), 0, 1, 0) && !fits(&of(400.0, None), 0, 2, 0));
        assert!(!fits(&of(400.0, None), 0, 0, 1) && !fits(&of(400.0, None), 0, 0, 2));
        let mix = Mix { meters: 400.0, paved: 100.0, unpaved: 300.0, ..Mix::default() };
        let mut path = of(400.0, None);
        path.mix = Some(mix);
        assert!(fits(&path, 0, 0, 2) && !fits(&path, 0, 0, 1));
    }

    #[test]
    fn a_touch_finds_the_nearest_segment() {
        let start = Pos::new(-48.9, -12.3);
        let mine = |id: &str, north: f64| {
            let line = (0..10).map(|i| start.moved(0.0, north).moved(90.0, f64::from(i) * 20.0)).collect();
            Mine::new(Segment { id: id.into(), line, ..Segment::default() })
        };
        let all = [mine("a", 0.0), mine("b", 100.0)];
        let at = |north: f64| Tap { pos: start.moved(0.0, north), reach: 45.0 };
        let found = |north: f64| touched(&all, &at(north)).map(|m| m.segment.id.as_str());
        assert_eq!((found(10.0), found(70.0), found(300.0)), (Some("a"), Some("b"), None));
    }

    #[test]
    fn small_gaps_are_even() {
        assert_eq!(versus(0.3), ("", "Even".into()));
        assert_eq!(versus(12.4), ("ahead", "12 s ahead".into()));
        assert_eq!(versus(-75.0), ("behind", "1:15 behind".into()));
    }

    #[test]
    fn a_touch_moves_the_nearer_end() {
        let start = Pos::new(-48.9, -12.3);
        // Out and back on the same way.
        let points: Vec<Point> = (0..=200)
            .map(|i| {
                let dist = f64::from(i) * 10.0;
                Point { pos: Some(start.moved(90.0, 1000.0 - (1000.0 - dist).abs())), dist, ..Point::default() }
            })
            .collect();
        let tap = |meters: f64| Tap { pos: start.moved(90.0, meters), reach: 30.0 };
        let (first, dist) = nearest(&points, &tap(300.0), (100.0, 1900.0)).unwrap();
        assert!(first && (dist - 300.0).abs() < 20.0);
        let (first, dist) = nearest(&points, &tap(400.0), (100.0, 1500.0)).unwrap();
        assert!(!first && (dist - 1600.0).abs() < 20.0, "the way back is nearer to the end, {dist}");
        assert!(nearest(&points, &Tap { pos: start.moved(0.0, 500.0), reach: 30.0 }, (0.0, 1.0)).is_none());
    }

    #[test]
    fn a_route_can_be_cut_too() {
        let start = Pos::new(-48.9, -12.3);
        let course = Course::new("R", Sport::Run, [(start, Some(1.0)), (start.moved(0.0, 800.0), Some(41.0))]);
        let points = as_points(&course);
        assert!(points.len() > 80 && points.windows(2).all(|w| w[1].dist - w[0].dist < 10.1));
        let s = Segment::cut("s", "S", Sport::Run, &points, 200.0, 600.0).unwrap();
        assert!((s.meters - 400.0).abs() < 25.0 && s.up.is_some_and(|u| (u - 20.0).abs() < 3.0), "{s:?}");
    }
}
