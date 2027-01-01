// SPDX-License-Identifier: Apache-2.0
//! Routes: the list, one route, and the planner.

use super::friends::{threads::SendRoute, Friends};
use super::maps::{MapPage, Page};
use super::private;
use crate::{
    atlas::Atlas,
    model::{App, Screen},
    system,
    ui::{
        charts::{Line, RouteShape},
        icons::{Glyph, Icon},
        map::{use_chart, Drawn, Layers, Tap},
        parts::{Empty, Head, Row, Segments, Sheet, Stat, Stepper, Switch},
    },
    ways::{self, Saved, Wish},
};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{simplify, Bounds, Pos},
    units::{clock, Units},
};
use paceborne_formats::course::{Course, Cue, Turn};
use paceborne_map::{Overlay, Tone};
use paceborne_route::{
    cues::action,
    profile::{Ground, Hills},
    Mix, Mode, Plan, Profile, Toil,
};
use paceborne_words::{chosen, meant, rsx, say, value, Lang};
use std::sync::Arc;

#[component]
pub fn Routes() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let routes = atlas.book.routes.read();
    let mut order: Vec<&Saved> = routes.iter().collect();
    order.sort_by_key(|r| !r.starred);
    rsx! {
        Head { title: "Routes" }
        div { class: "actions",
            button { class: "button", onclick: move |_| app.open(Screen::Map(Page::Plan(None))), Glyph { icon: Icon::Plus, size: 20 } "Plan a route" }
            button { class: "button second", onclick: move |_| app.open(Screen::Map(Page::Round)), Glyph { icon: Icon::Loop, size: 20 } "Suggest a loop" }
        }
        if order.is_empty() {
            Empty { icon: Icon::Route, title: "No routes yet", text: "Touch a few places on the map, and the way between them is found for you. Or say how far you want to go." }
        } else {
            div { class: "rows",
                for r in order { RouteRow { key: "{r.id}", route: r.clone() } }
            }
        }
        div { class: "rows",
            super::segments::SegmentsRow {}
            super::ready::ReadyRow {}
            super::trails::TrailsRow {}
            super::heat::HeatRow {}
            Bring {}
            Row { icon: Icon::Map, title: "Maps", text: "Network, heights and storage", onclick: move |()| app.open(Screen::Map(Page::Settings)) }
        }
    }
}

fn facts(r: &Saved, units: Units) -> String {
    let mut text = units.distance_named(r.course.meters());
    if let Some(up) = r.up {
        text += &say!("  \u{b7}  {} up", units.height(up));
    }
    text
}

#[component]
fn RouteRow(route: Saved) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let id = route.id.clone();
    rsx! {
        button { class: "row", onclick: move |_| app.open(Screen::Map(Page::Route(id.clone()))),
            span { class: "route-thumb", "aria-hidden": "true", RouteShape { points: route.line(), small: true } }
            span { class: "row-text", b { "{route.course.name}" } span { "{facts(&route, units)}" } }
            if route.starred { span { class: "tone-lamp", "aria-label": "Starred", Glyph { icon: Icon::Star, size: 18 } } }
            Glyph { icon: Icon::Next, size: 18 }
        }
    }
}

/// The way to the routes from other screens.
#[component]
pub fn RoutesRow() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let text = match atlas.book.routes.read().len() {
        0 => "Plan one, or get a loop suggested".to_string(),
        1 => "One route".into(),
        n => say!("{n} routes"),
    };
    rsx! {
        Row { icon: Icon::Route, title: "Routes", text, onclick: move |()| app.open(Screen::Map(Page::Routes)) }
    }
}

/// Tells what came of reading files, and shows a single new route.
pub fn read_files(app: App, atlas: Atlas, files: Vec<(String, Vec<u8>)>) {
    let mut count = 0;
    for (name, bytes) in &files {
        count += atlas.book.read(name, bytes).unwrap_or(0);
    }
    match count {
        0 => app.warn("There is no route in this file. GPX, TCX and FIT files are read."),
        1 => {
            let id = atlas.book.routes.peek().first().map(|r| r.id.clone());
            if let Some(id) = id {
                app.open(Screen::Map(Page::Route(id)));
            }
        }
        n => app.say(say!("{n} routes were added.")),
    }
}

/// The row that brings in a file.
#[component]
fn Bring() -> Element {
    let data = use_context::<super::data::Data>();
    rsx! { Row { icon: Icon::Download, title: "Bring in a file", text: "GPX, TCX or FIT", onclick: move |()| data.pick_routes() } }
}

/// Heights at even steps, for a small picture.
fn heights(course: &Course) -> Vec<Option<f64>> {
    let p = &course.places;
    if p.iter().filter(|p| p.alt.is_some()).count() < 2 {
        return vec![];
    }
    let long = course.meters();
    (0..=120)
        .map(|i| {
            let at = long * f64::from(i) / 120.0;
            let n = p.partition_point(|p| p.dist < at).clamp(1, p.len() - 1);
            let (a, b) = (&p[n - 1], &p[n]);
            let part = ((at - a.dist) / (b.dist - a.dist).max(1e-6)).clamp(0.0, 1.0);
            Some(f64::from(a.alt?) + (f64::from(b.alt?) - f64::from(a.alt?)) * part)
        })
        .collect()
}

/// The hills of a route, with the lowest and the highest place.
#[component]
pub fn Hillside(values: Vec<Option<f64>>, units: Units) -> Element {
    let known = values.iter().flatten().copied();
    let (low, high) = known.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
    if !low.is_finite() {
        return rsx! {};
    }
    if high - low < 5.0 {
        return rsx! { p { class: "fine", "Flat, about {units.height(low)} above the sea." } };
    }
    // A route with small hills should look so.
    let top = high.max(low + 40.0);
    rsx! {
        div { class: "hills",
            Line { values, label: "Height along the route", tone: "move", low: Some(low - 2.0), high: Some(top), height: 64 }
            p { class: "hills-text", span { "Lowest {units.height(low)}" } span { "Highest {units.height(high)}" } }
        }
    }
}

fn overlays(line: &[Pos], marks: Vec<(Pos, f64)>) -> Vec<Overlay> {
    vec![
        Overlay::route(line.iter().copied(), Tone::Strong),
        Overlay::Arrows { way: line.into() },
        Overlay::Marks { way: marks.into() },
    ]
}

pub fn phrase(cue: &Cue, units: Units) -> String {
    if chosen() != Lang::English {
        let what = value(action(cue.turn));
        return match (cue.turn, cue.name.is_empty(), cue.note.is_empty()) {
            (Turn::Note, false, _) => cue.name.clone(),
            (Turn::Note, true, false) => cue.note.clone(),
            (Turn::UTurn, ..) | (_, true, _) => what.into(),
            _ => say!("{what}: {}", cue.name),
        };
    }
    paceborne_route::cues::phrase(cue, None, units).trim_end_matches('.').to_string()
}

fn marks(course: &Course) -> Vec<(Pos, f64)> {
    course.places.iter().map(|p| (p.pos, p.dist)).collect()
}

/// About how long, to whole minutes, because more would be a promise.
fn about(seconds: f64) -> String {
    let m = (seconds / 60.0).round().max(1.0) as u32;
    if m < 60 {
        say!("{m} min")
    } else {
        say!("{} h {:02}", m / 60, m % 60)
    }
}

#[component]
pub fn RoutePage(id: String) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let chart = use_chart();
    let mut more = use_signal(|| false);
    let mut cues = use_signal(|| false);
    let leave_out = use_signal(|| true);
    let mut saves = use_signal(|| false);
    let mut send = use_signal(|| false);
    let mut to_friends = use_signal(|| None::<Course>);
    let friends = use_context::<Friends>();
    let mut name = use_signal(|| None::<String>);
    let key = id.clone();
    let layers = use_memo(move || {
        let Some(r) = atlas.book.get(&key) else { return Layers::default() };
        let line = r.line();
        chart.fit(Bounds::of(line.iter().copied()));
        let mut all = overlays(&line, marks(&r.course));
        let places = r.course.cues.iter().filter(|c| !c.turn.is_way());
        all.extend(places.map(|c| Overlay::Pin { pos: c.pos, text: c.name.chars().take(1).collect() }));
        Layers::new(all)
    });
    use_hook(|| atlas.book.survey(atlas.shelf(), &id));
    let mut spot = use_signal(|| None::<Pos>);
    let key = id.clone();
    let tap = move |tap: Tap| {
        let on_it =
            atlas.book.get(&key).is_some_and(|r| r.line().iter().any(|p| p.distance(tap.pos) < tap.reach * 1.5));
        if on_it {
            spot.set(Some(tap.pos));
        }
    };
    let Some(route) = atlas.book.get(&id) else {
        return rsx! {
            Head { title: "Route" }
            Empty { icon: Icon::Route, title: "This route is gone", text: "It was deleted." }
        };
    };
    let star = {
        let route = route.clone();
        move |_| {
            atlas.book.keep(Saved { starred: !route.starred, ..route.clone() });
        }
    };
    let follow = {
        let id = id.clone();
        move |seconds: Option<f64>| {
            let mut chosen = atlas.book.chosen;
            let mut paced = atlas.book.paced;
            chosen.set(Some(id.clone()));
            paced.set(seconds.map(|s| (id.clone(), s)));
            let sport = atlas.book.get(&id).map(|r| r.course.sport);
            if let Some(sport) = sport {
                app.set(|p| p.last_sport = sport);
            }
            app.open(Screen::Start(None));
        }
    };
    let change = route.clone();
    let shared = route.course.clone();
    let way_there = route.course.places.first().map(|p| format!("{:.6},{:.6}", p.pos.lat, p.pos.lon));
    let hidden = *send.read() && private::zones(app).is_some_and(|z| private::touches(&route.line(), &z));
    let gone = id.clone();
    rsx! {
        MapPage { chart, title: route.course.name.clone(), label: "The route. Enter adds a place in the middle.", layers: layers(), ontap: tap,
            actions: rsx! {
                button { class: "icon-button", "aria-label": "Star", "aria-pressed": "{route.starred}", onclick: star,
                    span { class: if route.starred { "tone-lamp" }, Glyph { icon: Icon::Star, size: 22 } }
                }
                button { class: "icon-button", "aria-label": "More", onclick: move |_| more.set(true), Glyph { icon: Icon::More, size: 22 } }
            },
            dl { class: "stats tight",
                Stat { name: "Distance", value: units.distance(route.course.meters()), unit: units.long_name() }
                if let Some(up) = route.up { Stat { name: "Climb", value: units.height(up) } }
                Stat { name: "About", value: about(route.seconds) }
            }
            Hillside { values: heights(&route.course), units }
            if let Some(mix) = route.mix { Grounds { mix } }
            if let Some(up) = route.up {
                p { class: "muted", "Estimated effort: " b { "{effort(&route, up).name()}" } }
            }
            super::pacing::PacingRow { course: route.course.clone(), onfollow: { let follow = follow.clone(); move |s| follow(Some(s)) } }
            div { class: "actions",
                button { class: "button lamp", onclick: move |_| follow(None), Glyph { icon: Icon::Go, size: 20 } "Follow" }
                if !route.course.cues.is_empty() {
                    button { class: "button second", onclick: move |_| cues.set(true), if route.course.cues.iter().all(|c| c.turn.is_way()) { "{crate::ui::counted(route.course.cues.len(), \"turn\", \"turns\")}" } else { "Turns and places" } }
                }
            }
        }
        if *cues.read() {
            Sheet { title: "Turns", onclose: move |()| cues.set(false),
                ol { class: "turns",
                    for (i, cue) in route.course.cues.iter().enumerate() {
                        li { key: "{i}", span { "{phrase(cue, units)}" } b { "{units.distance_named(cue.dist)}" }
                            if !cue.turn.is_way() {
                                button { class: "icon-button", "aria-label": "Remove {phrase(cue, units)}", onclick: { let route = route.clone(); move |_| {
                                    let mut route = route.clone();
                                    route.course.cues.remove(i);
                                    atlas.book.keep(route);
                                } }, Glyph { icon: Icon::Trash, size: 20 } }
                            }
                        }
                    }
                }
            }
        }
        if let Some(pos) = *spot.read() {
            PlaceSheet { onclose: move |()| spot.set(None), onsave: { let route = route.clone(); move |(turn, name): (Turn, String)| {
                spot.set(None);
                let mut route = route.clone();
                route.course.add_place(Cue { pos, turn, name, ..Cue::default() });
                if atlas.book.keep(route) { app.say("The place is on the route."); }
            } } }
        }
        if *more.read() {
            Sheet { title: route.course.name.clone(), onclose: move |()| more.set(false),
                div { class: "rows flat",
                    if !change.through.is_empty() {
                        Row { icon: Icon::Edit, title: "Change the way", onclick: { let id = change.id.clone(); move |()| { more.set(false); app.open(Screen::Map(Page::Plan(Some(id.clone())))); } } }
                    }
                    Row { icon: Icon::Edit, title: "Change the name", onclick: { let old = change.course.name.clone(); move |()| { more.set(false); name.set(Some(old.clone())); } } }
                    Row { icon: Icon::Plus, title: "Make a copy", onclick: { let route = change.clone(); move |()| {
                        more.set(false);
                        let copy = route.copy();
                        let id = copy.id.clone();
                        if atlas.book.keep(copy) {
                            app.back();
                            app.open(Screen::Map(Page::Route(id)));
                            app.say("This is the copy.");
                        }
                    } } }
                    Row { icon: Icon::Fly, title: "Fly over it", text: "The way from the air", onclick: { let id = change.id.clone(); move |()| { more.set(false); app.open(Screen::Map(Page::FlyRoute(id.clone()))); } } }
                    Row { icon: Icon::Flag, title: "Make a segment from it", text: "Your times on a part of the way", onclick: { let id = change.id.clone(); move |()| { more.set(false); app.open(Screen::Map(Page::CutRoute(id.clone()))); } } }
                    Row { icon: Icon::Download, title: "Save the map along it", text: "For places without a connection", onclick: move |()| { more.set(false); saves.set(true); } }
                    Row { icon: Icon::Book, title: "Print it", text: "The map and the turns on one page", onclick: { let id = change.id.clone(); move |()| { more.set(false); app.open(Screen::Map(Page::Paper(id.clone()))); } } }
                    if let Some(start) = way_there.clone().filter(|_| !system::IS_ANDROID) {
                        a { class: "row", href: "https://www.openstreetmap.org/directions?to={start}",
                            span { class: "badge", Glyph { icon: Icon::Here, size: 22 } }
                            span { class: "row-text", b { "Find the way to its start" } span { "On openstreetmap.org, in your browser" } }
                            Glyph { icon: Icon::Next, size: 18 }
                        }
                    }
                    if let Some(start) = way_there.clone().filter(|_| system::IS_ANDROID) {
                        Row { icon: Icon::Here, title: "Find the way to its start", text: "Your navigation app gets the place", onclick: move |()| { more.set(false); system::ask(serde_json::json!({ "do": "navigate", "place": start })); } }
                    }
                    Row { icon: Icon::Share, title: "Share", text: "In a message or as a file", onclick: move |()| { more.set(false); send.set(true); } }
                    Row { icon: Icon::Trash, tone: "heart", title: "Delete", onclick: move |()| {
                        more.set(false);
                        app.back();
                        if atlas.book.delete(&gone) { app.say("The route was deleted."); }
                    } }
                }
            }
        }
        if *send.read() {
            Sheet { title: "Share the route", onclose: move |()| send.set(false),
                div { class: "rows flat",
                    private::LeaveOut { hidden, on: leave_out }
                    if friends.is_in() {
                        Row { icon: Icon::Speech, title: "In a message", text: "To somebody on your server", onclick: { let course = shared.clone(); move |()| { send.set(false); to_friends.set(ways::seen(app, &course, *leave_out.read())); } } }
                    }
                    for (kind, text, share) in FILES {
                        Row { key: "{kind}", icon: Icon::Share, title: kind, text, onclick: { let course = shared.clone(); move |()| { send.set(false); share(app, &course, *leave_out.read()); } } }
                    }
                }
            }
        }
        if let Some(course) = to_friends.read().clone() {
            SendRoute { course, onclose: move |()| to_friends.set(None) }
        }
        if *saves.read() {
            super::offline::SaveRoute { name: route.course.name.clone(), line: route.line(), onclose: move |()| saves.set(false) }
        }
        if name.read().is_some() {
            NameSheet { title: "Name of the route", name: name.read().clone().unwrap_or_default(), onclose: move |()| name.set(None),
                onsave: move |text: String| {
                    name.set(None);
                    let mut route = change.clone();
                    route.course.name = text;
                    atlas.book.keep(route);
                } }
        }
    }
}

type Share = fn(App, &Course, bool);

const FILES: [(&str, &str, Share); 3] = [
    ("GPX", "For nearly every app and watch", ways::share_gpx),
    ("FIT", "For watches and bike computers, with turns", ways::share_fit),
    ("TCX", "For older devices, with turns", ways::share_tcx),
];

const PLACES: [(&str, Turn); 5] = [
    ("Place", Turn::Note),
    ("Water", Turn::Water),
    ("Food", Turn::Food),
    ("Top", Turn::Summit),
    ("Danger", Turn::Danger),
];

/// A place with a name on the route.
#[component]
fn PlaceSheet(onclose: EventHandler<()>, onsave: EventHandler<(Turn, String)>) -> Element {
    let mut kind = use_signal(|| 0);
    let mut text = use_signal(String::new);
    let save = move || {
        let (word, turn) = PLACES[*kind.peek()];
        let name = text.peek().trim().to_string();
        onsave.call((turn, if name.is_empty() && turn == Turn::Note { word.into() } else { name }));
    };
    rsx! {
        Sheet { title: "A place on the route", onclose,
            Segments { label: "Kind of place", options: PLACES.iter().map(|p| p.0.to_string()).collect::<Vec<_>>(), chosen: *kind.read(), onchange: move |i| kind.set(i) }
            label { class: "field", span { "Name or note" }
                input { r#type: "text", initial_value: "", maxlength: "80", oninput: move |e| text.set(e.value()), onkeydown: move |e| if e.key() == Key::Enter { save() } }
            }
            p { class: "muted", "It is shown before you reach it, and the phone vibrates there." }
            button { class: "button full", onclick: move |_| save(), "Add" }
        }
    }
}

#[component]
pub fn NameSheet(title: String, name: String, onclose: EventHandler<()>, onsave: EventHandler<String>) -> Element {
    let mut text = use_signal(|| name);
    let mut save = move || {
        let name = text.peek().trim().to_string();
        if !name.is_empty() {
            text.set(name.clone());
            onsave.call(name);
        }
    };
    rsx! {
        Sheet { title, onclose,
            label { class: "field", span { "Name" }
                input { r#type: "text", initial_value: "{text}", maxlength: "80", oninput: move |e| text.set(e.value()),
                    onkeydown: move |e| if e.key() == Key::Enter { save() },
                    onmounted: move |e| async move { let _ = e.set_focus(true).await; } }
            }
            button { class: "button full", disabled: text.read().trim().is_empty(), onclick: move |_| save(), "Save" }
        }
    }
}

const MODES: [(&str, Mode); 5] =
    [("Run", Mode::Run), ("Walk", Mode::Walk), ("Hike", Mode::Hike), ("Ride", Mode::Ride), ("Gravel", Mode::Gravel)];

const MOST_PINS: usize = 12;

/// Plans a route by touch, or finds a round trip.
#[component]
pub fn Planner(id: Option<String>, round: bool) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let chart = use_chart();
    let old = use_hook(|| id.as_deref().and_then(|id| atlas.book.get(id)));
    let mut places = use_signal(|| old.as_ref().map_or(vec![], |r| r.through.clone()));
    let profile = use_signal(|| {
        old.as_ref().map_or_else(|| Profile::new(Mode::for_sport(app.profile.peek().last_sport)), |r| r.profile)
    });
    let mut meters = use_signal(|| 5.0 * app.profile.peek().units.long());
    let mut plans = use_signal(Vec::<Arc<Plan>>::new);
    let mut pick = use_signal(|| 0usize);
    let mut error = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let mut number = use_hook(|| CopyValue::new(0u32));
    let mut options = use_signal(|| false);
    let mut draws = use_signal(|| false);
    // How many places there were before and after each line that was drawn.
    let mut strokes = use_signal(Vec::<(usize, usize)>::new);
    let mut naming = use_signal(|| false);
    use_hook(|| {
        let known = old.as_ref().and_then(|r| Bounds::of(r.line()));
        if known.is_some() {
            chart.fit(known);
        } else if let Some(pos) = ways::last_place(app) {
            chart.go(pos, 14.6);
            if round {
                places.set(vec![pos]);
            }
        } else {
            chart.go(Pos::new(48.0, 9.0), 4.2);
        }
    });

    // Every change asks again; only the last answer counts.
    use_effect(move || {
        let (places, profile, meters) = (places.read().clone(), *profile.read(), *meters.read());
        let _ = atlas.turn.read();
        let mine = *number.peek() + 1;
        number.set(mine);
        if places.len() < if round { 1 } else { 2 } {
            plans.set(vec![]);
            error.set(None);
            busy.set(false);
            return;
        }
        busy.set(true);
        let shelf = atlas.shelf();
        spawn(async move {
            // Somebody who presses "more" four times wants one answer.
            tokio::time::sleep(std::time::Duration::from_millis(if round { 350 } else { 30 })).await;
            if *number.peek() != mine {
                return;
            }
            let pace = ways::pace_of(app, ways::sport_of(profile.mode));
            let wish = Wish { places, round: round.then_some(meters), profile, pace };
            let done = tokio::task::spawn_blocking(move || ways::plan(&shelf, &wish)).await;
            if *number.peek() != mine {
                return;
            }
            busy.set(false);
            pick.set(0);
            match done {
                Ok(Ok(found)) => {
                    if round {
                        chart.fit(Bounds::of(found.iter().flat_map(|p| p.course.places.iter().map(|p| p.pos))));
                    }
                    error.set(None);
                    plans.set(found);
                }
                Ok(Err(e)) => {
                    error.set(Some(ways::trouble(&e)));
                    plans.set(vec![]);
                }
                Err(_) => error.set(Some("The route could not be worked out.".into())),
            }
        });
    });

    let layers = use_memo(move || {
        let (plans, pick, places) = (plans.read(), *pick.read(), places.read());
        let mut all = Vec::new();
        for (i, p) in plans.iter().enumerate() {
            if i != pick {
                all.push(Overlay::route(p.course.places.iter().map(|p| p.pos), Tone::Quiet));
            }
        }
        if let Some(p) = plans.get(pick) {
            let line: Vec<Pos> = p.course.places.iter().map(|p| p.pos).collect();
            // The places have numbers of their own.
            all.extend(overlays(&line, if round { marks(&p.course) } else { Vec::new() }));
        }
        // The last place of a round trip is its first.
        let same = places.len() > 2 && places.first() == places.last();
        let shown = if same { &places[..places.len() - 1] } else { &places[..] };
        // A line that was drawn has too many places for numbers.
        let last = shown.len().saturating_sub(1);
        for (i, pos) in shown.iter().enumerate().filter(|(i, _)| last < MOST_PINS || *i == 0 || *i == last) {
            all.push(Overlay::Pin {
                pos: *pos,
                text: if shown.len() > 1 { (i + 1).to_string() } else { String::new() },
            });
        }
        Layers::new(all)
    });
    let closed = places.read().len() > 2 && places.read().first() == places.read().last();
    let tap = move |tap: Tap| {
        if round {
            return places.set(vec![tap.pos]);
        }
        let mut all = places.write();
        // A second touch takes a place away again.
        if let Some(i) = all.iter().position(|p| p.distance(tap.pos) < tap.reach) {
            let gone = all[i];
            all.retain(|p| *p != gone);
        } else {
            let at = if closed { all.len() - 1 } else { all.len() };
            all.insert(at, tap.pos);
        }
    };
    let draw = move |drawn: Drawn| {
        let mut all = places.write();
        if closed {
            all.pop();
        }
        let before = all.len();
        // On the ways of the map a rough line is better: the way itself says the rest.
        let rough = drawn.pixel * if profile.peek().straight { 3.0 } else { 24.0 };
        all.extend(simplify(&drawn.line, rough).into_iter().map(|i| drawn.line[i]));
        strokes.write().push((before, all.len()));
    };
    let undo = move |_| {
        let mut all = places.write();
        // What was drawn in one go also goes in one go.
        let mut strokes = strokes.write();
        strokes.retain(|s| s.1 <= all.len());
        let now = all.len();
        match strokes.pop_if(|s| s.1 == now) {
            Some((before, _)) => all.truncate(before),
            None => {
                all.pop();
            }
        }
    };
    let plan = plans.read().get(*pick.read()).cloned();
    let is_new = old.is_none();
    let title = if round {
        "Suggest a loop"
    } else if is_new {
        "Plan a route"
    } else {
        "Change the route"
    };
    let suggested = plan.as_ref().map(|p| {
        let name = p.course.name.clone();
        if !name.is_empty() {
            name
        } else {
            let far = units.distance_named(p.course.meters());
            if closed {
                say!("{far} loop")
            } else {
                say!("{far} route")
            }
        }
    });
    let before = old.clone();
    let mode = MODES.iter().find(|m| m.1 == profile.read().mode).map_or("", |m| m.0);
    rsx! {
        MapPage { chart, title, sub: mode, label: "Map for planning. Enter adds a place in the middle.", layers: layers(), ontap: tap,
            ondraw: (*draws.read() && !round).then(|| EventHandler::new(draw)),
            tools: rsx! {
                if !round {
                    button { class: "map-one", "aria-label": "Draw with a finger", "aria-pressed": "{draws}", onclick: move |_| draws.toggle(), Glyph { icon: Icon::Edit, size: 22 } }
                }
            },
            actions: rsx! {
                button { class: "icon-button", "aria-label": "Options", onclick: move |_| options.set(true), Glyph { icon: Icon::Settings, size: 22 } }
            },
            if round {
                Stepper { label: "Distance", text: "{units.distance_named(*meters.read())}", onstep: move |d: i32| {
                    let step = units.long();
                    meters.with_mut(|m| *m = (*m + f64::from(d) * if *m >= step * 20.0 { step * 5.0 } else { step }).clamp(step, step * 100.0));
                } }
                if plans.read().len() > 1 {
                    div { class: "picks", role: "radiogroup", "aria-label": "Suggestions",
                        for (i, p) in plans.read().iter().enumerate() {
                            button { key: "{i}", role: "radio", "aria-checked": "{i == *pick.read()}", onclick: move |_| pick.set(i),
                                b { "{units.distance_named(p.course.meters())}" }
                                span { if let Some(h) = &p.profile { "{units.height(h.up)} up" } else { "{about(p.seconds)}" } }
                            }
                        }
                    }
                }
            }
            if let Some(p) = &plan {
                dl { class: if *busy.read() { "stats tight waiting" } else { "stats tight" },
                    Stat { name: "Distance", value: units.distance(p.course.meters()), unit: units.long_name() }
                    if let Some(h) = &p.profile { Stat { name: "Climb", value: units.height(h.up) } }
                    Stat { name: "About", value: about(p.seconds) }
                    if p.mix.unknown < p.mix.meters { Stat { name: "Paths", value: format!("{:.0} %", 100.0 * p.mix.paths / p.mix.meters.max(1.0)) } }
                }
                Hillside { values: heights(&p.course), units }
                if p.mix.unknown < p.mix.meters { Grounds { mix: p.mix } }
            } else if let Some(text) = error.read().as_ref() {
                p { class: "tone-bad", role: "status", "{text}" }
            } else if *busy.read() {
                p { class: "muted", role: "status", if round { "Looking for good loops" } else { "Looking for the way" } }
            } else {
                p { class: "muted", if round { "Touch the map where you want to start." } else if *draws.read() { "Draw the way with one finger. Two fingers move the map." } else { "Touch the map to add places. Touch one again to take it away." } }
            }
            if !round || plan.is_some() {
                div { class: "actions",
                    if !round {
                        button { class: "button second", disabled: places.read().is_empty(), onclick: undo, "Undo" }
                        button { class: "button second", disabled: places.read().len() < 2 || closed, onclick: move |_| { let first = places.peek()[0]; places.write().push(first); }, "aria-label": "Back to the start", "Loop" }
                    }
                    button { class: "button lamp", disabled: plan.is_none() || *busy.read(), onclick: move |_| naming.set(true), "Save" }
                }
            }
        }
        if *options.read() { Options { profile, round, onclose: move |()| options.set(false) } }
        if let (true, Some(p)) = (*naming.read(), plan.clone()) {
            NameSheet { title: "Save the route", name: before.as_ref().map_or(suggested.unwrap_or_default(), |r| r.course.name.clone()), onclose: move |()| naming.set(false),
                onsave: move |name: String| {
                    naming.set(false);
                    // A round trip becomes places again, so that it can be changed later.
                    let through = if round { through(&p.course) } else { places.peek().clone() };
                    let mut route = Saved::new(&name, &p, through, *profile.peek());
                    if let Some(old) = &before {
                        route = Saved { id: old.id.clone(), starred: old.starred, made_ms: old.made_ms, ..route };
                        route.take_places(&old.course);
                    }
                    let id = route.id.clone();
                    if atlas.book.keep(route) {
                        if is_new { app.replace(Screen::Map(Page::Route(id))) } else { app.back(); }
                    }
                } }
        }
    }
}

/// The effort with what the map says of the ground.
fn effort(route: &Saved, up: f64) -> Toil {
    let plain = Toil::of(route.course.meters(), up);
    route.mix.map_or(plain, |mix| plain.on(&mix))
}

/// The grades of `mtb:scale` in OpenStreetMap, in short.
fn rough_name(grade: u8) -> &'static str {
    match grade {
        0 => "firm and without obstacles",
        1 => "small roots and stones",
        2 => "large stones, loose ground",
        3 => "large steps and roots, slippery",
        4 => "very steep, with boulders",
        5 => "boulders and loose rock",
        _ => "bare rock or climbing",
    }
}

/// How much of the way is paved. What the map does not say stays unknown.
#[component]
pub fn Grounds(mix: Mix) -> Element {
    let whole = (mix.paved + mix.unpaved + mix.unknown).max(1.0);
    let part = |v: f64| (v / whole * 100.0).round();
    let parts =
        [("Paved", "paved", mix.paved), ("Unpaved", "unpaved", mix.unpaved), ("Not known", "unknown", mix.unknown)];
    let units = use_context::<App>().profile.read().units;
    if mix.unknown >= mix.meters {
        return rsx! {};
    }
    let rough = mix.roughest().filter(|r| r.0 > 0);
    rsx! {
        div { class: "grounds",
            // One colour alone says nothing.
            if parts.iter().filter(|p| part(p.2) > 0.0).count() > 1 {
                div { class: "grounds-bar", "aria-hidden": "true",
                    for (_, class, v) in parts { if part(v) > 0.0 { i { class, style: "flex:{part(v)}" } } }
                }
            }
            ul { for (name, class, v) in parts { if part(v) > 0.0 { li { i { class } "{name} " b { "{part(v)} %" } } } } }
            if let Some((grade, meters)) = rough { p { "Path grade " b { "{grade} of 6" } " on {units.distance_named(meters)}: {rough_name(grade)}" } }
        }
    }
}

/// A few places that lead over the same way.
fn through(course: &Course) -> Vec<Pos> {
    let long = course.meters();
    let n = (long / 1200.0).ceil().clamp(4.0, 12.0) as usize;
    let mut out: Vec<Pos> = (0..n)
        .filter_map(|i| {
            let at = long * i as f64 / n as f64;
            course.places.get(course.places.partition_point(|p| p.dist < at)).map(|p| p.pos)
        })
        .collect();
    out.extend(course.places.first().map(|p| p.pos));
    out
}

/// What kind of ways the user wants.
#[component]
fn Options(profile: Signal<Profile>, round: bool, onclose: EventHandler<()>) -> Element {
    let p = *profile.read();
    let grounds = [Ground::Any, Ground::Paved, Ground::Trail];
    let hills = [Hills::Any, Hills::Flat, Hills::Hilly];
    let care = [0.0f32, 1.0, 2.0];
    let nearest = |v: f32| care.iter().position(|c| (c - v).abs() < 0.5).unwrap_or(1);
    rsx! {
        Sheet { title: "What kind of way?", onclose,
            Segments { label: meant("Moving (on foot or wheels)"), options: MODES.iter().map(|m| m.0.to_string()).collect::<Vec<_>>(), chosen: MODES.iter().position(|m| m.1 == p.mode).unwrap_or(0),
                onchange: move |i: usize| profile.write().mode = MODES[i].1 }
            if !round {
                div { class: "rows flat",
                    Switch { title: "Straight lines", text: "Where the map has no ways", on: p.straight, onchange: move |on| profile.write().straight = on }
                }
            }
            if round || !p.straight {
            div { class: "field", span { "Ground" }
                Segments { label: "Ground", options: vec!["Any".into(), "Paved".into(), "Trail".into()], chosen: grounds.iter().position(|g| *g == p.ground).unwrap_or(0),
                    onchange: move |i: usize| profile.write().ground = grounds[i] }
            }
            div { class: "field", span { "Hills" }
                Segments { label: "Hills", options: vec!["Any".into(), "Flat".into(), "Hilly".into()], chosen: hills.iter().position(|g| *g == p.hills).unwrap_or(0),
                    onchange: move |i: usize| profile.write().hills = hills[i] }
            }
            div { class: "field", span { "Away from traffic" }
                Segments { label: "Away from traffic", options: vec!["Shortest".into(), "Usual".into(), "Quietest".into()], chosen: nearest(p.quiet),
                    onchange: move |i: usize| { let mut p = profile.write(); p.quiet = care[i]; p.green = care[i]; } }
            }
            div { class: "rows flat",
                Switch { title: "No steps", text: "For a pushchair or a wheelchair", on: p.no_steps, onchange: move |on| profile.write().no_steps = on }
            }
            }
            button { class: "button full", onclick: move |_| onclose.call(()), "Done" }
        }
    }
}

/// The route that the next recording follows, on the start screen.
#[component]
pub fn ChosenRoute() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let mut chosen = atlas.book.chosen;
    let mut asks = use_signal(|| false);
    let mut paced = atlas.book.paced;
    let goal = atlas.book.goal();
    let route = chosen.read().as_deref().and_then(|id| atlas.book.get(id));
    let has_turns = route.as_ref().is_some_and(|r| r.course.cues.iter().any(|c| c.turn.is_way()));
    let turns = if has_turns { ", with turns" } else { "" };
    rsx! {
        div { class: "rows",
            match &route {
                Some(r) => rsx! {
                    div { class: "row",
                        span { class: "route-thumb", "aria-hidden": "true", RouteShape { points: r.line(), small: true } }
                            span { class: "row-text", b { "{r.course.name}" } span { "{facts(r, units)}{turns}" }
                            if let Some(s) = goal { span { class: "tone-move", "Planned for {clock(s)}" } } }
                        button { class: "icon-button", "aria-label": "Without this route", onclick: move |_| { chosen.set(None); paced.set(None); }, Glyph { icon: Icon::Close, size: 22 } }
                        }
                },
                None => rsx! { Row { icon: Icon::Route, title: "Follow a route", text: "The coach tells you the turns", onclick: move |()| {
                    if atlas.book.routes.peek().is_empty() { app.open(Screen::Map(Page::Routes)) } else { asks.set(true) }
                } } },
            }
        }
        if *asks.read() {
            Sheet { title: "Follow a route", onclose: move |()| asks.set(false),
                div { class: "rows flat",
                    for r in atlas.book.routes.read().iter() {
                        {
                            let id = r.id.clone();
                            rsx! { Row { key: "{r.id}", icon: Icon::Route, title: r.course.name.clone(), text: facts(r, units), onclick: move |()| { chosen.set(Some(id.clone())); asks.set(false); } } }
                        }
                    }
                }
            }
        }
    }
}
