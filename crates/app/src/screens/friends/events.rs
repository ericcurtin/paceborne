// SPDX-License-Identifier: Apache-2.0
//! Going out together: when, where, in which group and who comes.

use super::{open, seen_name, use_ask, view, Friends, LinkField, Page, PersonRow};
use crate::{
    atlas::Atlas,
    model::{local, midnight, today, App, Screen},
    screens::maps::Page as MapPage,
    ui::{
        icons::{sport, Glyph, Icon},
        map::{use_chart, Layers, MapView, Tap},
        parts::{Empty, Head, Row, Segments, Sheet},
    },
    ways::last_place,
};
use chrono::{Local, NaiveDate, NaiveTime, Offset as _, TimeZone as _, Timelike as _};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    Sport,
};
use paceborne_map::{frame::Tone, Overlay};
use paceborne_social::{Event, *};
use paceborne_words::{rsx, say, Dated};

fn when(e: &Event) -> String {
    local(e.at_ms, e.offset_min).said("%a %-d %B, %H:%M")
}

/// How many come, in words.
fn coming(e: &Event) -> String {
    let n = e.going.len();
    match e.places {
        Some(all) => say!("{n} of {all} places"),
        None if n == 0 => "Nobody yet".into(),
        None => say!("{n} coming"),
    }
}

#[component]
pub fn EventRow(event: Event) -> Element {
    let app = use_context::<App>();
    let id = event.id.clone();
    let place = if event.place.is_empty() { String::new() } else { format!(" \u{b7} {}", event.place) };
    rsx! {
        Row { icon: sport(event.sport), title: event.title.clone(), text: "{when(&event)}{place}", value: if event.me.is_some() { "You come".to_string() } else { coming(&event) },
            onclick: move |()| open(app, Page::Event(id.clone())) }
    }
}

/// The event that is being written, on the page `event:new`.
#[derive(Clone, Default, PartialEq)]
struct Draft {
    event: Event,
    club: Option<String>,
}

static DRAFT: GlobalSignal<Draft> = Signal::global(Draft::default);

/// For the next person on this device.
pub fn forget() {
    *DRAFT.write() = Draft::default();
}

/// Begins an event in a club.
pub fn new_for(app: App, club: String) {
    *DRAFT.write() = Draft { club: Some(club), event: Event { seen: Seen::Me, ..fresh(app) } };
    open(app, Page::Event("new".into()));
}

fn fresh(app: App) -> Event {
    Event { sport: app.profile.peek().last_sport, minutes: 60, seen: Seen::Followers, ..Event::default() }
}

#[component]
pub fn EventsPage() -> Element {
    let app = use_context::<App>();
    let here = use_hook(|| last_place(app));
    let mut near = use_signal(|| 0usize);
    let got = use_ask(move || Events { near: here.filter(|_| *near.read() == 1) });
    let start = move |_| {
        *DRAFT.write() = Draft { event: fresh(app), club: None };
        open(app, Page::Event("new".into()));
    };
    let list = match view(got) {
        Err(wait) => wait,
        Ok(all) if all.is_empty() => rsx! {
            Empty { icon: Icon::Clock, title: "No events", text: "Plan an outing and see who comes.", button { class: "button", onclick: start, "Plan an event" } }
        },
        Ok(all) => rsx! { div { class: "rows", for event in all { EventRow { key: "{event.id}", event } } } },
    };
    rsx! {
        Head { title: "Events", button { class: "icon-button", "aria-label": "Plan an event", onclick: start, Glyph { icon: Icon::Plus } } }
        if here.is_some() {
            Segments { label: "Where", options: vec!["All".into(), "Near me".into()], chosen: *near.read(), onchange: move |i| near.set(i) }
            if *near.read() == 1 { p { class: "fine", "Within 50 km of where your last activity began. The server gets this place to look, and does not keep it." } }
        }
        {list}
    }
}

#[component]
pub fn EventView(id: String) -> Element {
    if id == "new" {
        return rsx! { EditEvent {} };
    }
    rsx! { OneEvent { id } }
}

#[component]
fn OneEvent(id: String) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let got = use_ask(|| Events { near: None });
    let mut sure = use_signal(|| false);
    let e = match view(got) {
        Err(wait) => return rsx! { Head { title: "Event" } {wait} },
        Ok(all) => match all.into_iter().find(|e| e.id == id) {
            Some(e) => e,
            None => return rsx! { Head { title: "Event" } p { class: "muted", "This event is over, or not for you." } },
        },
    };
    let mine = e.by.me || e.club.as_ref().is_some_and(super::clubs::leads);
    let link = format!("{}/event/{}", friends.kept.read().address, e.id);
    let come = {
        let id = e.id.clone();
        move |group: Option<u8>| {
            friends.send(
                Come { id: id.clone(), group },
                if group.is_some() { "You are on the list." } else { "You are off the list." },
            )
        }
    };
    let (stay, join) = (come.clone(), come.clone());
    let full = e.me.is_none() && e.places.is_some_and(|n| e.going.len() >= n as usize);
    let change = e.clone();
    let way = e.way.clone();
    let end = e.id.clone();
    let sheet = e.id.clone();
    let title = e.title.clone();
    let repeat = match e.every_days {
        Some(1) => " \u{b7} every day".into(),
        Some(7) => " \u{b7} every week".into(),
        Some(d) => say!(" \u{b7} every {d} days"),
        None => String::new(),
    };
    rsx! {
        Head { title: e.title.clone(), sub: "{when(&e)}{repeat}" }
        div { class: "columns",
            div {
                if e.pos.is_some() || !e.way.is_empty() { Where { pos: e.pos, way: e.way.clone() } }
                section { class: "card",
                    if !e.place.is_empty() { p { b { "{e.place}" } } }
                    p { class: "muted",
                        "{e.sport.name()} \u{b7} about {paceborne_core::units::duration(f64::from(e.minutes) * 60.0)}"
                        if let Some(m) = e.meters { " \u{b7} {units.distance_named(m)}" }
                    }
                    if !e.text.is_empty() { p { class: "prose", "{e.text}" } }
                    p { class: "fine", "From {e.by.shown}" if let Some(c) = &e.club { ", {c.name}" } " \u{b7} {seen_name(e.seen)}" }
                }
                button { class: "button second full", onclick: move |_| open(app, Page::EventSheet(sheet.clone())), Glyph { icon: Icon::Share, size: 20 } "Print or send the sheet" }
                if way.len() > 1 {
                    button { class: "button second full", onclick: move |_| {
                        let course = paceborne_formats::course::Course::new(&title, e.sport, way.iter().map(|p| (*p, None)));
                        atlas.book.add(&[course]);
                        app.say("The way is among your routes.");
                        app.open(Screen::Map(MapPage::Routes));
                    }, Glyph { icon: Icon::Route, size: 20 } "Keep the way as a route" }
                }
            }
            div {
                section { class: "card form",
                    h2 { if e.me.is_some() { "You come" } else { "Do you come?" } }
                    if e.groups.len() > 1 {
                        div { class: "chips",
                            for (i, group) in e.groups.iter().enumerate() {
                                {
                                    let come = come.clone();
                                    rsx! { button { key: "{i}", class: "chip", "aria-pressed": "{e.me == Some(i as u8)}", disabled: full, onclick: move |_| come(Some(i as u8)), "{group}" } }
                                }
                            }
                        }
                    } else if e.me.is_none() {
                        if let Some(group) = e.groups.first() { p { "{group}" } }
                        button { class: "button full", disabled: full, onclick: move |_| join(Some(0)), if full { "All places are taken" } else { "I come" } }
                    }
                    if e.me.is_some() { button { class: "button second full", onclick: move |_| stay(None), "I cannot come" } }
                }
                div { class: "section-head", h2 { "Who comes" } span { "{coming(&e)}" } }
                div { class: "rows", for p in e.going.iter() { PersonRow { key: "{p.name}", person: p.clone() } } }
                if !e.came.is_empty() {
                    div { class: "section-head", h2 { "Who was there last" } }
                    p { class: "fine", "Those who said yes and shared an activity that passed the place at the time." }
                    div { class: "rows", for p in e.came.iter() { PersonRow { key: "{p.name}", person: p.clone() } } }
                }
                if e.seen == Seen::All { section { class: "card form", LinkField { label: "Anybody can open this link, and put the event in a calendar", link } } }
                if mine {
                    button { class: "button second full", onclick: move |_| {
                        *DRAFT.write() = Draft { club: change.club.as_ref().map(|c| c.id.clone()), event: change.clone() };
                        open(app, Page::Event("new".into()));
                    }, Glyph { icon: Icon::Edit, size: 20 } "Change the event" }
                    button { class: "text-button", onclick: move |_| sure.set(true), "Call it off" }
                }
            }
        }
        if *sure.read() {
            Sheet { title: "Call it off?", onclose: move |()| sure.set(false),
                p { "The event goes for everybody, with all its dates." }
                button { class: "button bad full", onclick: move |_| {
                    let id = end.clone();
                    spawn(async move { if friends.tell(EndEvent { id }).await.is_some() { app.back(); friends.again(); } });
                }, "Call it off" }
            }
        }
    }
}

#[component]
fn Where(pos: Option<Pos>, way: Vec<Pos>) -> Element {
    let chart = use_chart();
    let line = way.clone();
    let layers = use_memo(use_reactive!(|(pos, line)| {
        let mut all = Vec::new();
        if line.len() > 1 {
            all.push(Overlay::route(line.iter().copied(), Tone::Strong));
        }
        all.extend(pos.map(|pos| Overlay::Pin { pos, text: String::new() }));
        Layers::new(all)
    }));
    use_effect(use_reactive!(|(pos, way)| match pos {
        Some(pos) if way.len() < 2 => chart.go(pos, 15.0),
        _ => chart.fit(Bounds::of(way.into_iter().chain(pos))),
    }));
    rsx! { div { class: "map-card", MapView { chart, label: "Where it begins", layers: layers(), still: true } } }
}

/// A place on a map that a press chooses.
#[component]
pub fn PlacePick(pos: Option<Pos>, onpick: EventHandler<Pos>) -> Element {
    let app = use_context::<App>();
    let chart = use_chart();
    use_hook(|| {
        if let Some(p) = pos.or_else(|| last_place(app)) {
            chart.go(p, 14.0);
        } else {
            chart.go(Pos { lat: 48.0, lon: 11.0 }, 3.0);
        }
    });
    let layers = use_memo(use_reactive!(|pos| Layers::new(
        pos.map(|pos| Overlay::Pin { pos, text: String::new() }).into_iter().collect()
    )));
    rsx! {
        div { class: "map-card pick", MapView { chart, label: "Press where it begins", layers: layers(), ontap: move |t: Tap| onpick.call(t.pos) } }
    }
}

#[component]
fn EditEvent() -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let e = DRAFT.read().event.clone();
    let club = DRAFT.read().club.clone();
    let new = e.id.is_empty();
    let begin = use_hook(|| {
        if new {
            (today() + chrono::Days::new(1)).and_hms_opt(18, 0, 0).unwrap_or_default()
        } else {
            local(e.at_ms, e.offset_min).naive_local()
        }
    });
    let mut day = use_signal(|| begin.date().to_string());
    let mut time = use_signal(|| begin.format("%H:%M").to_string());
    let mut minutes = use_signal(|| e.minutes.to_string());
    let mut groups = use_signal(|| e.groups.join("\n"));
    let mut places = use_signal(|| e.places.map(|p| p.to_string()).unwrap_or_default());
    let mut wrong = use_signal(String::new);
    let set = move |change: &dyn Fn(&mut Event)| change(&mut DRAFT.write().event);
    let routes = atlas.book.routes.read().iter().map(|r| (r.id.clone(), r.course.name.clone())).collect::<Vec<_>>();
    let build = move || -> Result<Event, String> {
        let date: NaiveDate = day.peek().parse().map_err(|_| "Choose the day.")?;
        let clock = NaiveTime::parse_from_str(time.peek().get(..5).unwrap_or_default(), "%H:%M")
            .map_err(|_| "Choose the time it begins.")?;
        let at_ms = Local.from_local_datetime(&date.and_time(clock)).earliest().map_or_else(
            || midnight(date) + i64::from(clock.num_seconds_from_midnight()) * 1000,
            |t| t.timestamp_millis(),
        );
        let offset_min =
            Local.timestamp_millis_opt(at_ms).earliest().map_or(0, |t| t.offset().fix().local_minus_utc() / 60);
        let minutes = minutes
            .peek()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|m| (1..=10_080).contains(m))
            .ok_or("Write how many minutes it takes.")?;
        let places = match places.peek().trim() {
            "" => None,
            text => Some(text.parse::<u32>().ok().filter(|n| *n > 0).ok_or("The number of places is not a number.")?),
        };
        let groups: Vec<String> =
            groups.peek().lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
        if groups.len() > 20 {
            return Err("Twenty groups are the most.".into());
        }
        Ok(Event { at_ms, offset_min, minutes, places, groups, ..DRAFT.peek().event.clone() })
    };
    let save = move |_| match build() {
        Err(why) => wrong.set(why),
        Ok(event) => {
            let club = DRAFT.peek().club.clone();
            spawn(async move {
                match friends.ask(SetEvent { event, club }).await {
                    Ok(made) => {
                        app.back();
                        friends.again();
                        if new {
                            open(app, Page::Event(made.id));
                        }
                    }
                    Err(why) => wrong.set(why),
                }
            });
        }
    };
    let seen = usize::from(e.seen == Seen::All);
    let every = [None, Some(1), Some(7), Some(14)];
    rsx! {
        Head { title: if new { "Plan an event" } else { "Change the event" } }
        div { class: "columns",
            section { class: "card form",
                label { class: "field", span { "What" } input { maxlength: "100", placeholder: "Easy Tuesday", initial_value: "{e.title}", oninput: move |v| set(&|e| e.title = v.value()) } }
                label { class: "field", span { "Sport" }
                    select { onchange: move |v| if let Some(s) = Sport::from_key(&v.value()) { set(&|e| e.sport = s) },
                        for &s in Sport::ALL { option { key: "{s.key()}", value: "{s.key()}", selected: e.sport == s, "{s.name()}" } }
                    }
                }
                div { class: "pair",
                    label { class: "field", span { "Day" } input { r#type: "date", value: "{day}", oninput: move |v| day.set(v.value()) } }
                    label { class: "field", span { "Begins at" } input { r#type: "time", value: "{time}", oninput: move |v| time.set(v.value()) } }
                }
                div { class: "pair",
                    label { class: "field", span { "Minutes" } input { inputmode: "numeric", initial_value: "{minutes}", oninput: move |v| minutes.set(v.value()) } }
                    label { class: "field", span { "Places" } input { inputmode: "numeric", placeholder: "no limit", initial_value: "{places}", oninput: move |v| places.set(v.value()) } }
                }
                div { class: "field", span { "Again" }
                    Segments { label: "How often", options: ["Once", "Daily", "Weekly", "2 weeks"].map(String::from).to_vec(), chosen: every.iter().position(|d| *d == e.every_days).unwrap_or(0),
                        onchange: move |i: usize| set(&|e| e.every_days = every[i]) }
                }
                label { class: "field", span { "Groups, one in a line" } textarea { rows: "3", placeholder: "Easy, 6:30\nFast, 5:00", initial_value: "{groups}", oninput: move |v| groups.set(v.value()) } }
                label { class: "field", span { "More about it" } textarea { rows: "3", maxlength: "2000", initial_value: "{e.text}", oninput: move |v| set(&|e| e.text = v.value()) } }
            }
            section { class: "card form",
                label { class: "field", span { "Where you meet" } input { maxlength: "100", placeholder: "The gate of the park", initial_value: "{e.place}", oninput: move |v| set(&|e| e.place = v.value()) } }
                div { class: "field", span { "Press the place on the map" } PlacePick { pos: e.pos, onpick: move |p| set(&|e| e.pos = Some(p)) } }
                if e.pos.is_some() { button { class: "text-button", onclick: move |_| set(&|e| e.pos = None), "Without a place on the map" } }
                if !routes.is_empty() || !e.way.is_empty() {
                    label { class: "field", span { "Way" }
                        select { onchange: move |v| {
                                let id = v.value();
                                if id == "same" { return; }
                                let found = atlas.book.routes.peek().iter().find(|r| r.id == id).cloned();
                                set(&|e| {
                                    let places: Vec<Pos> = found.as_ref().map(|r| r.course.places.iter().map(|p| p.pos).collect()).unwrap_or_default();
                                    e.meters = found.as_ref().map(|r| r.course.meters());
                                    let step = places.len().div_ceil(5000).max(1);
                                    e.way = places.iter().step_by(step).copied().collect();
                                    if e.pos.is_none() { e.pos = places.first().copied(); }
                                });
                            },
                            option { value: "", selected: e.way.is_empty(), "None" }
                            if !e.way.is_empty() && !new { option { value: "same", selected: true, "As it is" } }
                            for (id, name) in routes { option { key: "{id}", value: "{id}", "{name}" } }
                        }
                    }
                    if let Some(m) = e.meters { p { class: "fine", "{units.distance_named(m)}" } }
                }
                if club.is_none() {
                    div { class: "field", span { "Who sees it" }
                        Segments { label: "Who sees it", options: vec!["Followers".into(), "Everybody".into()], chosen: seen, onchange: move |i: usize| set(&|e| e.seen = [Seen::Followers, Seen::All][i]) }
                    }
                } else {
                    crate::ui::parts::Switch { title: "Everybody sees it", text: "Otherwise only the club", on: seen == 1, onchange: move |on: bool| set(&|e| e.seen = if on { Seen::All } else { Seen::Me }) }
                }
                if !wrong.read().is_empty() { p { class: "failure", role: "alert", "{wrong}" } }
                button { class: "button full", disabled: e.title.trim().is_empty(), onclick: save, "Save" }
            }
        }
    }
}
