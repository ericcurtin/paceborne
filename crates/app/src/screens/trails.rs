// SPDX-License-Identifier: Apache-2.0
//! Marked trails around a place, read on this device from the map that is loaded anyway.

use super::maps::{MapPage, Page};
use crate::{
    atlas::Atlas,
    model::{App, Screen},
    ui::{
        icons::{Glyph, Icon},
        map::{use_chart, Layers, Tap},
        parts::{Empty, Head, Row, Segments, Stat},
    },
    ways::{self, Saved},
};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    units::Units,
    Sport,
};
use paceborne_formats::course::Course;
use paceborne_map::{
    trails::{self, Net, Reach, Trail},
    Maps, Missing, Overlay, Tone,
};
use paceborne_words::{rsx, say};
use std::sync::Arc;

/// Metres to each side. A wider look would load many megabytes of map.
const AROUND: f64 = 10_000.0;

/// More rows than this only come when they are asked for.
const FIRST: usize = 30;

#[derive(Clone, PartialEq)]
struct Found {
    middle: Pos,
    /// With the metres from the middle, the nearest first.
    trails: Vec<(Trail, f64)>,
    gaps: usize,
}

/// The last look, so that coming back from a trail does not search again.
static LAST: GlobalSignal<Option<Arc<Found>>> = Signal::global(|| None);

/// For the next person on this device.
pub fn forget() {
    *LAST.write() = None;
}

fn square(middle: Pos) -> Bounds {
    let corner = |side: f64| Pos::from_flat(middle, (side, side));
    let (low, high) = (corner(-AROUND), corner(AROUND));
    Bounds { south: low.lat, west: low.lon, north: high.lat, east: high.lon }
}

/// All that was found, and the place it was found from. Of a long trail only what was searched.
fn whole(found: &Found) -> Option<Bounds> {
    let all =
        Bounds::of(found.trails.iter().flat_map(|(t, _)| t.lines.iter().flatten().copied()).chain([found.middle]))?;
    let most = square(found.middle);
    Some(Bounds {
        south: all.south.max(most.south),
        west: all.west.max(most.west),
        north: all.north.min(most.north),
        east: all.east.min(most.east),
    })
}

fn look(maps: &Maps, middle: Pos) -> Result<Found, Missing> {
    let found = trails::find(maps, square(middle))?;
    let mut trails: Vec<_> = found.trails.into_iter().map(|t| (t.away(middle), t)).map(|(d, t)| (t, d)).collect();
    trails.sort_by(|a, b| a.1.total_cmp(&b.1));
    Ok(Found { middle, trails, gaps: found.gaps })
}

fn kind(net: Net) -> &'static str {
    match (net.reach, net.bike) {
        (Reach::World, false) => "International walking trail",
        (Reach::Nation, false) => "National walking trail",
        (Reach::Region, false) => "Regional walking trail",
        (Reach::Local, false) => "Local walking trail",
        (Reach::World, true) => "International cycle route",
        (Reach::Nation, true) => "National cycle route",
        (Reach::Region, true) => "Regional cycle route",
        (Reach::Local, true) => "Local cycle route",
    }
}

fn away(meters: f64, units: Units) -> String {
    if meters < 100.0 {
        "right here".into()
    } else if units == Units::Metric && meters < 995.0 {
        say!("{:.0} m away", (meters / 10.0).round() * 10.0)
    } else {
        say!("{} away", units.distance_named(meters))
    }
}

fn drawn(trail: &Trail, tone: Tone) -> Overlay {
    let way = trail.lines.iter().flat_map(|l| l.iter().map(|p| Some(*p)).chain([None])).collect();
    Overlay::Line { way, tone }
}

/// The trail under a touch.
fn touched(all: &[(Trail, f64)], tap: &Tap) -> Option<String> {
    let near = all.iter().map(|(t, _)| (t.away(tap.pos), t)).filter(|(far, _)| *far < tap.reach);
    near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, t)| t.name.clone())
}

#[component]
pub fn TrailsRow() -> Element {
    let app = use_context::<App>();
    rsx! { Row { icon: Icon::Hike, title: "Trails near you", text: "Marked walks and cycle routes", onclick: move |()| app.open(Screen::Map(Page::Trails)) } }
}

#[component]
pub fn TrailsPage() -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let around = format!("{:.0} {}", AROUND / units.long(), units.long_name());
    let chart = use_chart();
    let mut busy = use_signal(|| false);
    let mut trouble = use_signal(|| None::<Missing>);
    let mut only = use_signal(|| 0usize);
    let mut all = use_signal(|| false);
    let mut number = use_hook(|| CopyValue::new(0u32));
    let mut search = move |middle: Pos| {
        let mine = *number.peek() + 1;
        number.set(mine);
        busy.set(true);
        trouble.set(None);
        all.set(false);
        let shelf = atlas.shelf();
        spawn(async move {
            let done = tokio::task::spawn_blocking(move || look(&shelf.maps(), middle)).await;
            if *number.peek() != mine {
                return;
            }
            busy.set(false);
            match done {
                Ok(Ok(found)) => {
                    only.set(0);
                    chart.fit(if found.trails.is_empty() { Some(square(middle)) } else { whole(&found) });
                    *LAST.write() = Some(Arc::new(found));
                }
                Ok(Err(why)) => trouble.set(Some(why)),
                Err(_) => trouble.set(Some(Missing::GaveUp)),
            }
        });
    };
    let place = use_hook(|| {
        let known = LAST.peek().as_ref().map(|f| f.middle);
        let place = known.or_else(|| ways::last_place(app));
        let found = LAST.peek().clone().filter(|f| !f.trails.is_empty());
        match place {
            Some(_) if found.is_some() => chart.fit(found.and_then(|f| whole(&f))),
            Some(p) => chart.fit(Some(square(p))),
            None => chart.go(Pos::new(48.0, 9.0), 4.2),
        }
        place
    });
    // Maps that were just switched on, or came back, are worth another try.
    use_effect(move || {
        let _ = atlas.turn.read();
        if let Some(place) = place.filter(|_| LAST.peek().is_none()) {
            search(place);
        }
    });
    let found = LAST.read().clone();
    let shown = use_memo(move || {
        let found = LAST.read().clone();
        let bike = *only.read() == 2;
        let wanted = |t: &Trail| *only.peek() == 0 || t.net.bike == bike;
        found.map_or(vec![], |f| f.trails.iter().filter(|(t, _)| wanted(t)).cloned().collect::<Vec<_>>())
    });
    let layers = use_memo(move || {
        let list = shown.read();
        Layers::new(list.iter().map(|(t, _)| drawn(t, if t.net.bike { Tone::Quiet } else { Tone::Strong })).collect())
    });
    let open = move |name: String| app.open(Screen::Map(Page::Trail(name)));
    let both = found.as_ref().is_some_and(|f| f.trails.iter().any(|t| t.0.net.bike != f.trails[0].0.net.bike));
    let list = shown.read();
    let most = if *all.read() { list.len() } else { FIRST };
    rsx! {
        MapPage { chart, title: "Trails near you", label: "Map of the trails", layers: layers(),
            ontap: move |tap: Tap| if let Some(name) = touched(&shown.peek(), &tap) { open(name) },
            div { class: "actions",
                button { class: "button second", disabled: *busy.read(), onclick: move |_| {
                    let middle = chart.open_area().map(|a| Pos::new((a.south + a.north) / 2.0, (a.west + a.east) / 2.0));
                    if let Some(middle) = middle { search(middle); }
                }, Glyph { icon: Icon::Here, size: 20 } "Look here" }
            }
            if *busy.read() {
                p { class: "muted", role: "status", "Looking for trails on the map\u{2026}" }
            } else if let Some(why) = trouble.read().clone() {
                p { class: "muted", role: "status", if why == Missing::Off { "Trails are read from the map, and loading maps is switched off." } else { "The map of this place could not be loaded." } }
                if why == Missing::Off {
                    Row { icon: Icon::Map, title: "Maps", text: "Network, heights and storage", onclick: move |()| app.open(Screen::Map(Page::Settings)) }
                }
            } else if let Some(found) = &found {
                if list.is_empty() {
                    p { class: "muted", role: "status", "The map knows no marked trails within {around}. Move it and look again." }
                }
                if found.gaps > 0 { p { class: "muted", "A part of the map could not be loaded, so some may be missing." } }
            } else {
                p { class: "muted", "Move the map to where you want to go, then look for trails there." }
            }
            if both {
                Segments { label: "Kind of trail", options: ["All", "Walking", "Cycling"].map(String::from).to_vec(), chosen: *only.read(), onchange: move |i| only.set(i) }
            }
            if !list.is_empty() && trouble.read().is_none() {
                div { class: "rows",
                    for (t, far) in list.iter().take(most) {
                        button { key: "{t.name}", class: "row", onclick: { let name = t.name.clone(); move |_| open(name.clone()) },
                            span { class: "row-text", b { "{t.name}" } span { "{kind(t.net)}, {away(*far, units)}" } }
                            span { class: "row-value", "{units.distance_named(t.meters)}" }
                            Glyph { icon: Icon::Next, size: 18 }
                        }
                    }
                }
                if list.len() > most {
                    button { class: "text-button", onclick: move |_| all.set(true), "Show all {list.len()}" }
                }
                p { class: "fine", "Lengths count only what lies within about {around}. Volunteers mark these trails in OpenStreetMap; signs and closures on the way come first." }
            }
        }
    }
}

/// The longest piece as a route, with the heights of the map where they are known.
fn route(maps: &Maps, trail: &Trail, sport: Sport) -> Saved {
    let line = &trail.lines[0];
    let profile = maps.profile(line).ok();
    let mut course = Course::new(&trail.name, sport, line.iter().map(|p| (*p, None)));
    if let Some(profile) = profile {
        for p in &mut course.places {
            p.alt = profile.at(p.dist).map(|h| h as f32);
        }
    }
    Saved::from_course(course, 0)
}

#[component]
pub fn TrailPage(name: String) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let chart = use_chart();
    let mut busy = use_signal(|| false);
    let found = use_hook(|| LAST.peek().as_ref().and_then(|f| f.trails.iter().find(|t| t.0.name == name).cloned()));
    let layers = use_hook(|| {
        let Some((t, _)) = &found else { return Layers::default() };
        chart.fit(Bounds::of(t.lines.iter().flatten().copied()));
        let mut all = vec![drawn(t, Tone::Quiet)];
        all.extend(t.lines.first().map(|l| Overlay::route(l.iter().copied(), Tone::Strong)));
        Layers::new(all)
    });
    let Some((trail, far)) = found else {
        return rsx! {
            Head { title: "Trail" }
            Empty { icon: Icon::Hike, title: "Look for it again", text: "Trails are found on the map each time." }
        };
    };
    let longest = trails::length(&trail.lines[0]);
    let pieces = trail.lines.len();
    let round = trail.is_round();
    let title = trail.name.clone();
    let sub = if trail.number == trail.name { String::new() } else { trail.number.clone() };
    let what = kind(trail.net);
    let meters = trail.meters;
    let keep = move |_| {
        let known = |r: &Saved| r.course.name == trail.name && (r.course.meters() - longest).abs() < 20.0;
        let id = atlas.book.routes.peek().iter().find(|r| known(r)).map(|r| r.id.clone());
        if let Some(id) = id {
            return app.open(Screen::Map(Page::Route(id)));
        }
        let last = app.profile.peek().last_sport;
        let sport = match (trail.net.bike, last.is_run()) {
            (true, _) => Sport::Ride,
            (false, true) => last,
            _ => Sport::Hike,
        };
        let (shelf, trail) = (atlas.shelf(), trail.clone());
        busy.set(true);
        spawn(async move {
            let made = tokio::task::spawn_blocking(move || route(&shelf.maps(), &trail, sport)).await;
            busy.set(false);
            if let Ok(made) = made {
                let id = made.id.clone();
                if atlas.book.keep(made) {
                    app.open(Screen::Map(Page::Route(id)));
                    app.say("The trail is one of your routes now.");
                }
            }
        });
    };
    rsx! {
        MapPage { chart, title, sub, label: "Map of the trail", layers,
            dl { class: "stats tight",
                Stat { name: "Around here", value: units.distance(meters), unit: units.long_name() }
                Stat { name: "Nearest point", value: units.distance(far), unit: units.long_name() }
            }
            p { class: "muted",
                "{what}."
                if round { " It goes in a circle." }
                if pieces > 1 { " The map has it in {pieces} pieces here. The longest is {units.distance_named(longest)}." }
            }
            div { class: "actions",
                button { class: "button lamp", disabled: *busy.read(), onclick: keep, Glyph { icon: Icon::Route, size: 20 }
                    if pieces > 1 { "Keep the longest piece as a route" } else { "Keep as a route" }
                }
            }
            p { class: "fine", "A long trail goes on beyond the map that was looked at. Look for it from another place to get more of it." }
        }
    }
}
