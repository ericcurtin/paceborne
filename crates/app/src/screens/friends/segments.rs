// SPDX-License-Identifier: Apache-2.0
//! Parts of ways with the times of everybody, and where many people go.

use super::{account::class_name, boards::Board, open, use_ask, view, Friends, Page};
use crate::{
    atlas::Atlas,
    model::{year, App, Screen},
    segments::Rival,
    ui::{
        icons::{sport, Glyph, Icon},
        map::{use_chart, Layers, MapView},
        parts::{Empty, Head, Row, Segments as Choice, Sheet},
    },
    ways::last_place,
};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    units::clock,
};
use paceborne_map::{frame::Tone, Overlay};
use paceborne_social::*;
use paceborne_words::{rsx, say};
use std::{collections::HashMap, sync::Arc};

/// Degrees to each side of the middle.
fn around(at: Pos, north: f64) -> Bounds {
    let east = (north / at.lat.to_radians().cos().max(0.2)).min(north * 2.0);
    Bounds { south: at.lat - north, north: at.lat + north, west: at.lon - east, east: at.lon + east }
}

#[component]
pub fn SegmentsPage() -> Element {
    let app = use_context::<App>();
    let here = use_hook(|| last_place(app));
    let mut part = use_signal(|| 0usize);
    let Some(here) = here else {
        return rsx! {
            Head { title: "Segments" }
            Empty { icon: Icon::Route, title: "No place yet", text: "Segments are looked for where your last activity began. Record one outside first." }
        };
    };
    rsx! {
        Head { title: "Segments" }
        Choice { label: "What to show", options: vec!["Segments".into(), "Where people go".into()], chosen: *part.read(), onchange: move |i| part.set(i) }
        if *part.read() == 0 { Near { here } } else { Busy { here } }
    }
}

#[component]
fn Near(here: Pos) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let got = use_ask(move || Segments { within: around(here, 0.25), sport: None });
    let all = match view(got) {
        Ok(all) => all,
        Err(wait) => return wait,
    };
    rsx! {
        if all.is_empty() { p { class: "muted", "Nobody made a segment within about 25 km of your last activity." } }
        div { class: "rows",
            for s in all {
                {
                    let id = s.id.clone();
                    let people = if s.people == 1 { "1 person".to_string() } else { say!("{} people", s.people) };
                    let up = s.up.filter(|u| *u >= 5.0).map(|u| say!(" \u{b7} {} up", units.height(u))).unwrap_or_default();
                    rsx! {
                        Row { key: "{s.id}", icon: if s.dangerous { Icon::Alert } else { sport(s.sport) }, title: s.name.clone(), text: "{units.distance_named(s.meters)}{up} \u{b7} {people}",
                            value: s.mine_s.map(clock).unwrap_or_default(), onclick: move |()| open(app, Page::Segment(id.clone())) }
                    }
                }
            }
        }
        p { class: "fine", "To make one, open an activity that you shared with everybody or your followers, and choose Make a segment. The server gets the area to look in, and does not keep it." }
    }
}

/// Cells of the shared map. Nobody can be found in it: a cell shows only when several people were there.
#[component]
fn Busy(here: Pos) -> Element {
    let mut days = use_signal(|| 0usize);
    let chart = use_chart();
    let got = use_ask(move || Heat {
        within: around(here, 0.1),
        sport: None,
        days: [None, Some(365), Some(30)][*days.read()],
    });
    let cells = view(got);
    let layers = use_memo(move || {
        let read = got.read();
        let Some(Ok(cells)) = &*read else { return Layers::default() };
        Layers::new(vec![Overlay::Heat(Arc::new(ways_of(cells)))])
    });
    use_hook(|| chart.fit(Some(around(here, 0.03))));
    rsx! {
        Choice { label: "Since when", options: ["Always", "One year", "30 days"].map(String::from).to_vec(), chosen: *days.read(), onchange: move |i| days.set(i) }
        match cells {
            Err(wait) => wait,
            Ok(cells) => rsx! {
                div { class: "map-card tall", MapView { chart, label: "Places where many people of this server go", layers: layers() } }
                if cells.is_empty() { p { class: "muted", "Not enough people allowed their ways to count here." } }
                p { class: "fine", "A place shows only when several people were there who allowed it. Private places never count." }
            },
        }
    }
}

/// Joins the places beside each other, so that streets show and not dots.
fn ways_of(cells: &[(i32, i32, u32)]) -> paceborne_map::Heat {
    let all: HashMap<(i32, i32), u32> = cells.iter().map(|c| ((c.0, c.1), c.2)).collect();
    let middle = |y: i32, x: i32| Pos { lat: (f64::from(y) + 0.5) * HEAT, lon: (f64::from(x) + 0.5) * HEAT };
    let mut ways = Vec::new();
    for (&(y, x), &n) in &all {
        for (up, east) in [(0, 1), (1, 0), (1, 1), (1, -1)] {
            let Some(&m) = all.get(&(y + up, x + east)) else { continue };
            // Around a corner there is a straight way already.
            if up != 0 && east != 0 && (all.contains_key(&(y + up, x)) || all.contains_key(&(y, x + east))) {
                continue;
            }
            for _ in 0..n.min(m).min(8) {
                ways.push([middle(y, x), middle(y + up, x + east)]);
            }
        }
    }
    paceborne_map::Heat::new(ways).strongest(8.0)
}

const SINCE: [&str; 3] = ["Always", "This year", "30 days"];

#[component]
pub fn SegmentView(id: String) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let (units, scales) = (app.profile.read().units, app.profile.read().scales(false));
    let mut among = use_signal(|| 0usize);
    let mut since = use_signal(|| 0usize);
    let mut group = use_signal(|| (None::<Sex>, None::<u8>, None::<u8>));
    let mut club = use_signal(|| None::<String>);
    let mut menu = use_signal(|| false);
    let mut races = use_signal(|| false);
    let atlas = use_context::<Atlas>();
    let key = id.clone();
    let clubs = use_ask(|| Clubs { all: false });
    let got = use_ask(move || {
        let now = paceborne_tracker::link::now_ms();
        let first = chrono::NaiveDate::from_ymd_opt(year(), 1, 1).map(crate::model::midnight);
        GetSegment {
            id: key.clone(),
            among: Among::ALL[*among.read()],
            club: club.read().clone(),
            sex: group.read().0,
            age: group.read().1,
            weight: group.read().2,
            since_ms: match *since.read() {
                1 => first,
                2 => Some(now / 3_600_000 * 3_600_000 - 30 * 86_400_000),
                _ => None,
            },
        }
    });
    let (s, places) = match view(got) {
        Ok(v) => v,
        Err(wait) => return rsx! { Head { title: "Segment" } {wait} },
    };
    let mine = clubs.read().as_ref().and_then(|c| c.as_ref().ok()).cloned().unwrap_or_default();
    let others: Vec<Rival> = places
        .iter()
        .filter(|p| !p.person.me)
        .map(|p| Rival { name: p.person.shown.clone(), seconds: p.value })
        .collect();
    let (warn, calm, end) = (id.clone(), id.clone(), id.clone());
    rsx! {
        Head { title: s.name.clone(), sub: "{s.sport.name()} \u{b7} {units.distance_named(s.meters)}",
            button { class: "icon-button", "aria-label": "More", onclick: move |_| menu.set(true), Glyph { icon: Icon::More } }
        }
        div { class: "columns",
            div {
                Way { line: s.line.clone() }
                if s.dangerous {
                    section { class: "card data bad", p { b { "Do not race here." } " Somebody marked this place as dangerous, so times are no longer kept." } }
                }
                section { class: "card",
                    dl { class: "stats",
                        crate::ui::parts::Stat { name: "Your best", value: s.mine_s.map_or_else(|| "none yet".into(), clock) }
                        crate::ui::parts::Stat { name: "Best of all", value: s.best_s.map_or_else(|| "none yet".into(), clock) }
                        if let Some(up) = s.up { crate::ui::parts::Stat { name: "Climbs", value: units.height(up) } }
                    }
                }
            }
            if !s.dangerous {
                div {
                    div { class: "form",
                        Choice { label: "Who", options: vec!["Everybody".into(), "Those I follow".into()], chosen: *among.read(), onchange: move |i| among.set(i) }
                        Choice { label: "Since when", options: SINCE.map(String::from).to_vec(), chosen: *since.read(), onchange: move |i| since.set(i) }
                        div { class: "pair",
                            label { class: "field", span { "Group" }
                                select { onchange: move |e| group.write().0 = match e.value().as_str() { "f" => Some(Sex::Female), "m" => Some(Sex::Male), "o" => Some(Sex::Other), _ => None },
                                    option { value: "", "All" } option { value: "f", "Women" } option { value: "m", "Men" } option { value: "o", "Other" }
                                }
                            }
                            label { class: "field", span { "Age" }
                                select { onchange: move |e| group.write().1 = e.value().parse().ok(),
                                    option { value: "", "All" }
                                    for from in (10u8..=80).step_by(10) { option { key: "{from}", value: "{from}", "{from} to {from + 9}" } }
                                }
                            }
                        }
                        label { class: "field", span { "Weight" }
                            select { onchange: move |e| group.write().2 = e.value().parse().ok(),
                                option { value: "", "All" }
                                for c in CLASSES { option { key: "{c}", value: "{c}", {class_name(c, scales)} } }
                            }
                        }
                        if !mine.is_empty() {
                            label { class: "field", span { "Club" }
                                select { onchange: move |e| club.set(Some(e.value()).filter(|v| !v.is_empty())),
                                    option { value: "", "All" }
                                    for c in mine { option { key: "{c.id}", value: "{c.id}", "{c.name}" } }
                                }
                            }
                        }
                        if *group.read() != (None, None, None) {
                            p { class: "fine", "Only people who gave this in their account are in the list of a group." }
                        }
                    }
                    if let Some(r) = s.regular.clone() {
                        h2 { "Here most often in 90 days" }
                        Board { places: vec![(r.clone(), say!("{:.0} times", r.value))] }
                        h2 { "The fastest" }
                    }
                    if !others.is_empty() {
                        button { class: "button small second", onclick: move |_| races.set(true), Glyph { icon: Icon::Flag, size: 20 } "Race one of them" }
                    }
                    Board { places: places.into_iter().map(|p| { let v = clock(p.value); (p, v) }).collect::<Vec<_>>() }
                    p { class: "fine", "Times that nobody could reach on their own strength are left out. A motor that helps a little is not noticed, so record rides with one as an e-bike ride." }
                }
            }
        }
        if *races.read() {
            Sheet { title: "Race one of them", onclose: move |()| races.set(false),
                p { class: "muted", "Choose somebody. The segment is kept with your own, and in your next recording there you see and hear how far you are ahead or behind." }
                div { class: "rows flat",
                    for r in others.clone() {
                        {
                            let own = format!("server-{}", s.id);
                            let made = paceborne_route::Segment::from_line(&own, &s.name, s.sport, &s.line).map(|m| paceborne_route::Segment { up: s.up, ..m });
                            rsx! {
                                Row { key: "{r.name}", icon: Icon::People, title: r.name.clone(), value: clock(r.seconds), onclick: move |()| {
                                    races.set(false);
                                    let Some(made) = made.clone() else { return app.warn("The way of this segment is too short.") };
                                    if (atlas.segments.get(&own).is_some() || atlas.segments.keep(made)) && atlas.segments.against(&own, Some(r.clone())) {
                                        app.open(Screen::Map(crate::screens::maps::Page::Segment(own.clone())));
                                    }
                                } }
                            }
                        }
                    }
                }
            }
        }
        if *menu.read() {
            Sheet { title: s.name.clone(), onclose: move |()| menu.set(false),
                div { class: "form",
                    if s.dangerous {
                        button { class: "button second", onclick: move |_| { menu.set(false); friends.send(SetDangerous { id: calm.clone(), on: false }, ""); }, "It is safe" }
                        p { class: "fine", "Only who made the segment or owns the server can take the warning back." }
                    } else {
                        p { "Traffic, a crossing or a narrow path? Then nobody should race here. All times are deleted, and no new ones are kept." }
                        button { class: "button second", onclick: move |_| { menu.set(false); friends.send(SetDangerous { id: warn.clone(), on: true }, "Thank you. No times are kept here now."); }, Glyph { icon: Icon::Alert, size: 20 } "Mark as dangerous" }
                    }
                    button { class: "button second", onclick: move |_| {
                        let id = end.clone();
                        menu.set(false);
                        spawn(async move { if friends.tell(EndSegment { id }).await.is_some() { app.back(); friends.again(); } });
                    }, Glyph { icon: Icon::Trash, size: 20 } "Delete, if you made it" }
                    super::boards::TellButton { about: About::Segment, target: id.clone() }
                }
            }
        }
    }
}

#[component]
fn Way(line: Vec<Pos>) -> Element {
    let chart = use_chart();
    let layers = use_memo(use_reactive!(|line| Layers::new(vec![
        Overlay::route(line.iter().copied(), Tone::Strong),
        Overlay::Arrows { way: line.into() }
    ])));
    use_effect(use_reactive!(|line| chart.fit(Bounds::of(line))));
    rsx! { div { class: "map-card", MapView { chart, label: "The way of the segment", layers: layers(), still: true } } }
}

/// The part of a track between two distances.
fn part(points: &[Spot], from: f64, to: f64) -> Vec<Pos> {
    points.iter().filter(|p| (from..=to).contains(&f64::from(p.d))).map(|p| Pos { lat: p.lat, lon: p.lon }).collect()
}

/// Metres up on a part, steps below 3 m left out.
fn climb(points: &[Spot], from: f64, to: f64) -> Option<f64> {
    let heights: Vec<f64> =
        points.iter().filter(|p| (from..=to).contains(&f64::from(p.d))).filter_map(|p| p.alt.map(f64::from)).collect();
    let mut low = *heights.first()?;
    let mut up = 0.0;
    for h in heights {
        if h > low + 3.0 {
            up += h - low;
            low = h;
        }
        low = low.min(h);
    }
    Some(up)
}

/// Makes a segment out of a part of a shared activity.
#[component]
pub fn CutSegment(id: String, sport: paceborne_core::Sport, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let units = app.profile.read().units;
    let got = use_ask(move || GetTrack { id: id.clone() });
    let mut ends = use_signal(|| (300u32, 600u32));
    let mut name = use_signal(String::new);
    let chart = use_chart();
    let reach = move |points: &[Spot]| {
        let all = points.last().map_or(0.0, |p| f64::from(p.d));
        let (a, b) = *ends.read();
        (all * f64::from(a) / 1000.0, all * f64::from(b) / 1000.0)
    };
    let layers = use_memo(move || {
        let read = got.read();
        let Some(Ok(track)) = &*read else { return Layers::default() };
        let (from, to) = reach(&track.points);
        Layers::new(vec![
            Overlay::route(part(&track.points, 0.0, f64::MAX), Tone::Quiet),
            Overlay::route(part(&track.points, from, to), Tone::Strong),
        ])
    });
    use_effect(move || {
        if let Some(Ok(track)) = &*got.read() {
            chart.fit(Bounds::of(part(&track.points, 0.0, f64::MAX)));
        }
    });
    let body = match view(got) {
        Err(wait) => wait,
        Ok(track) => {
            let (from, to) = reach(&track.points);
            let line = part(&track.points, from, to);
            let up = climb(&track.points, from, to);
            let short = to - from < 100.0 || line.len() < 2;
            rsx! {
                div { class: "map-card", MapView { chart, label: "The part of the way", layers: layers(), still: true } }
                label { class: "field", span { "Begins at {units.distance_named(from)}" }
                    input { r#type: "range", min: "0", max: "1000", value: "{ends.read().0}", oninput: move |e| if let Ok(v) = e.value().parse::<u32>() { let mut e = ends.write(); e.0 = v.min(e.1.saturating_sub(1)); } }
                }
                label { class: "field", span { "Ends at {units.distance_named(to)}" }
                    input { r#type: "range", min: "0", max: "1000", value: "{ends.read().1}", oninput: move |e| if let Ok(v) = e.value().parse::<u32>() { let mut e = ends.write(); e.1 = v.max(e.0 + 1); } }
                }
                p { class: "muted", if short { "A segment is at least 100 m long." } else { "{units.distance_named(to - from)} long" } }
                label { class: "field", span { "Name" } input { maxlength: "100", placeholder: "Up to the mill", initial_value: "{name}", oninput: move |e| name.set(e.value()) } }
                p { class: "fine", "Everybody on the server sees the segment. Choose no part where racing is dangerous, such as roads with traffic or crossings." }
                button { class: "button full", disabled: short || name.read().trim().is_empty(), onclick: move |_| {
                    let ask = AddSegment { name: name.peek().trim().into(), sport, line: line.clone(), up };
                    spawn(async move {
                        if let Some(made) = friends.tell(ask).await {
                            onclose.call(());
                            open(app, Page::Segment(made.id));
                        }
                    });
                }, "Make the segment" }
            }
        }
    };
    rsx! { Sheet { title: "Make a segment", onclose, div { class: "form", {body} } } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_a_part_and_its_climb() {
        let points: Vec<Spot> = (0..11)
            .map(|i| Spot { d: i as f32 * 100.0, alt: Some(i as f32 * 5.0), lat: f64::from(i), ..Spot::default() })
            .collect();
        assert_eq!(part(&points, 200.0, 500.0).len(), 4);
        assert_eq!(climb(&points, 200.0, 500.0), Some(15.0));
        assert_eq!(climb(&[], 0.0, 1.0), None);
    }

    #[test]
    fn joins_cells_to_ways() {
        assert!(ways_of(&[(5, 5, 9)]).is_empty());
        assert!(!ways_of(&[(5, 5, 9), (6, 6, 4)]).is_empty());
    }

    #[test]
    fn asks_for_no_more_than_the_server_answers() {
        for lat in [0.0, 53.0, 70.0] {
            let b = around(Pos { lat, lon: 1.0 }, 0.25);
            assert!(b.north - b.south <= 2.0 && b.east - b.west <= 2.0);
            let b = around(Pos { lat, lon: 1.0 }, 0.1);
            assert!(b.north - b.south <= 0.5 && b.east - b.west <= 0.5);
        }
    }
}
