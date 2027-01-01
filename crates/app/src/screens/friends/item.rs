// SPDX-License-Identifier: Apache-2.0
//! One shared thing with its track and what others say about it.

use super::{
    facts, open, seen_name, use_ask, view, when, Face, Friends, ItemPicture, LinkField, Page, PersonRow, Tell,
};
use crate::{
    atlas::Atlas,
    model::{ago, App, Screen},
    screens::maps::Page as MapPage,
    ui::{
        charts::{Line, RouteShape},
        icons::{Glyph, Icon},
        parts::{Head, Segments, Sheet, Stat},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    Sport,
};
use paceborne_social::*;
use paceborne_words::{rsx, say, value};

fn thin(points: &[Spot], value: impl Fn(&Spot) -> Option<f64>) -> Vec<Option<f64>> {
    let size = points.len().div_ceil(120).max(1);
    points
        .chunks(size)
        .map(|part| {
            let known: Vec<f64> = part.iter().filter_map(&value).collect();
            (!known.is_empty()).then(|| known.iter().sum::<f64>() / known.len() as f64)
        })
        .collect()
}

#[component]
pub fn ItemPage(id: String) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let key = id.clone();
    let got = use_ask(move || GetItem { id: key.clone() });
    let mut menu = use_signal(|| false);
    let mut copying = use_signal(|| false);
    let mut text = use_signal(String::new);
    let mut telling = use_signal(|| None::<(About, String)>);
    let mut cheering = use_signal(|| false);
    let (item, comments) = match view(got) {
        Ok(v) => v,
        Err(wait) => return rsx! { Head { title: "Shared" } {wait} },
    };
    let title = item.activity.as_ref().map_or_else(|| say!("{} wrote", item.by.shown), |a| a.name.clone());
    let sub = item.activity.as_ref().map_or_else(|| ago(item.at_ms), when);
    let (say, cheer, on, by) = (item.id.clone(), item.id.clone(), !item.cheered, item.by.name.clone());
    let together = !item.with.is_empty();
    let mut cutting = use_signal(|| false);
    let cut = item
        .activity
        .as_ref()
        .filter(|a| item.by.me && item.line.len() > 1 && a.sport.is_outdoor())
        .map(|a| (item.id.clone(), a.sport));
    rsx! {
        Head { title, sub,
            button { class: "icon-button", "aria-label": "More", onclick: move |_| menu.set(true), Glyph { icon: Icon::More } }
        }
        div { class: "columns",
            div {
                button { class: "card press person-open", onclick: move |_| open(app, Page::Person(by.clone())),
                    Face { person: item.by.clone() }
                    span { class: "row-text", b { "{item.by.shown}" } span { "@{item.by.name}" if let Some(c) = &item.club { " \u{b7} {c.name}" } } }
                }
                if !item.text.is_empty() || item.picture {
                    section { class: "card",
                        if !item.text.is_empty() { p { class: "prose", "{item.text}" } }
                        if item.picture { ItemPicture { id: item.id.clone() } }
                    }
                }
                if let Some(a) = &item.activity {
                    section { class: "card",
                        dl { class: "stats", for (name, value) in facts(app, a) { Stat { key: "{name}", name, value } } }
                        if !a.note.is_empty() { p { class: "prose", "{a.note}" } }
                        if let Some(gear) = &a.gear { p { class: "fine", "With {gear}" } }
                        if a.race { p { class: "fine", "A race" } }
                        for title in super::season::titles(&a.missions) { p { key: "{title}", class: "fine", "With the mission \u{201c}{title}\u{201d}" } }
                    }
                    if item.line.len() > 1 { Tracks { id: item.id.clone(), way: item.activity.as_ref().filter(|a| a.sport.is_outdoor()).map(|a| (a.name.clone(), a.sport)) } }
                    if together { Together { item: item.clone() } }
                    if cut.is_some() { button { class: "button second full", onclick: move |_| cutting.set(true), Glyph { icon: Icon::Route, size: 20 } "Make a segment" } }
                }
            }
            div {
                section { class: "card",
                    div { class: "post-foot",
                        button { class: "chip", "aria-pressed": "{item.cheered}", disabled: item.by.me, onclick: move |_| friends.send(Cheer { id: cheer.clone(), on }, ""),
                            Glyph { icon: Icon::Heart, size: 18 } if item.cheered { "You cheered" } else { "Cheer" }
                        }
                        if item.cheers > 0 { button { class: "text-button", onclick: move |_| cheering.set(true), if item.cheers == 1 { "1 cheer" } else { "{item.cheers} cheers" } } }
                    }
                }
                section { class: "card",
                    h2 { "Comments" }
                    ul { class: "comments",
                        for c in comments { SaidRow { key: "{c.id}", comment: c, ontell: move |id| telling.set(Some((About::Comment, id))) } }
                    }
                    form { class: "say", onsubmit: move |e| {
                            e.prevent_default();
                            let words = text.peek().trim().to_string();
                            if !words.is_empty() {
                                friends.send(Say { id: say.clone(), text: words }, "");
                                text.set(String::new());
                                crate::ui::put("comment", "");
                            }
                        },
                        input { id: "comment", "aria-label": "Your comment", placeholder: "Write a comment", maxlength: "2000", initial_value: "{text}", oninput: move |e| text.set(e.value()) }
                        button { class: "button small", r#type: "submit", disabled: text.read().trim().is_empty(), "Send" }
                    }
                }
            }
        }
        if let Some((id, sport)) = cut.filter(|_| *cutting.read()) { super::segments::CutSegment { id, sport, onclose: move |()| cutting.set(false) } }
        if *cheering.read() { Cheering { id: item.id.clone(), onclose: move |()| cheering.set(false) } }
        if *menu.read() { Menu { item: item.clone(), onclose: move |()| menu.set(false), ontell: move |()| telling.set(Some((About::Item, id.clone()))), oncopy: move |()| copying.set(true) } }
        if *copying.read() { super::copy::CopySheet { item: item.clone(), onclose: move |()| copying.set(false) } }
        if let Some((about, target)) = telling.read().clone() { Tell { about, target, onclose: move |()| telling.set(None) } }
    }
}

#[component]
fn SaidRow(comment: Comment, ontell: EventHandler<String>) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let (id, by) = (comment.id.clone(), comment.by.name.clone());
    rsx! {
        li {
            Face { person: comment.by.clone() }
            div {
                button { class: "text-button", onclick: move |_| open(app, Page::Person(by.clone())), "{comment.by.shown}" }
                span { class: "fine", " {ago(comment.at_ms)}" }
                p { "{comment.text}" }
            }
            if comment.can_delete {
                button { class: "icon-button", "aria-label": "Delete this comment", onclick: move |_| friends.send(Unsay { id: id.clone() }, ""), Glyph { icon: Icon::Trash, size: 18 } }
            } else {
                button { class: "icon-button", "aria-label": "Report this comment", onclick: move |_| ontell.call(id.clone()), Glyph { icon: Icon::Alert, size: 18 } }
            }
        }
    }
}

#[component]
fn Cheering(id: String, onclose: EventHandler<()>) -> Element {
    let got = use_ask(move || Cheers { id: id.clone() });
    let list = match view(got) {
        Ok(people) => {
            rsx! { div { class: "rows", for person in people { PersonRow { key: "{person.name}", person } } } }
        }
        Err(wait) => wait,
    };
    rsx! { Sheet { title: "Cheers", onclose, {list} } }
}

/// The way of an activity with its curves. `way` is the name and sport to keep it under as a route.
#[component]
fn Tracks(id: String, way: Option<(String, Sport)>) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let got = use_ask(move || GetTrack { id: id.clone() });
    let track = match view(got) {
        Ok(track) => track,
        Err(wait) => return wait,
    };
    let points: Vec<Pos> = track.points.iter().map(|p| Pos { lat: p.lat, lon: p.lon }).collect();
    let height = thin(&track.points, |p| p.alt.map(f64::from));
    let heart = thin(&track.points, |p| p.heart.map(f64::from));
    let has = |v: &[Option<f64>]| v.iter().flatten().count() > 3;
    rsx! {
        RouteShape { points }
        if let Some((name, sport)) = way.filter(|_| track.points.len() > 1) {
            button { class: "button second full", onclick: move |_| {
                let places = track.points.iter().map(|p| (Pos { lat: p.lat, lon: p.lon }, p.alt));
                atlas.book.add(&[paceborne_formats::course::Course::new(&name, sport, places)]);
                app.say("The way is among your routes.");
                app.open(Screen::Map(MapPage::Routes));
            }, Glyph { icon: Icon::Route, size: 20 } "Keep the way as a route" }
        }
        if has(&height) { section { class: "card", h2 { "Height" } Line { values: height, label: "Height", tone: "move", covers: 20.0 } } }
        if has(&heart) { section { class: "card", h2 { "Heart rate" } Line { values: heart, label: "Heart rate", tone: "heart", covers: 20.0 } } }
    }
}

/// Where somebody was at a time, between two points.
pub fn place_at(track: &Track, ms: i64) -> Option<(f64, f64, f64)> {
    let t = (ms - track.start_ms) as f64 / 1000.0;
    let p = &track.points;
    let i = p.partition_point(|s| f64::from(s.t) <= t);
    let (a, b) = (p.get(i.checked_sub(1)?)?, p.get(i));
    // After the end they stay where they stopped.
    let Some(b) = b else { return Some((a.lat, a.lon, f64::from(a.d))) };
    let part = (t - f64::from(a.t)) / f64::from(b.t - a.t).max(0.001);
    let mid = |x: f64, y: f64| x + (y - x) * part;
    Some((mid(a.lat, b.lat), mid(a.lon, b.lon), mid(f64::from(a.d), f64::from(b.d))))
}

/// Everybody who was there, moving over the same minutes.
#[component]
fn Together(item: Item) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let units = app.profile.read().units;
    let mut minute = use_signal(|| 0u32);
    let mut playing = use_signal(|| false);
    let id = item.id.clone();
    let got = use_ask(move || GetTogether { id: id.clone() });
    let tracks = match view(got) {
        Ok(tracks) => tracks,
        Err(wait) => return wait,
    };
    // A hidden start is not part of it.
    let begin = |t: &Track| Some(t.start_ms + (f64::from(t.points.first()?.t) * 1000.0).ceil() as i64);
    let from = tracks.iter().filter_map(begin).min().unwrap_or(0);
    let to = tracks.iter().filter_map(|t| Some(t.start_ms + (t.points.last()?.t * 1000.0) as i64)).max().unwrap_or(0);
    // Steps of ten seconds.
    let steps = ((to - from) / 10_000).clamp(1, 20_000) as u32;
    let all = || tracks.iter().flat_map(|t| t.points.iter().map(|p| Pos { lat: p.lat, lon: p.lon }));
    let Some(bounds) = Bounds::of(all()) else { return rsx! {} };
    let center = bounds.center();
    let (half_x, half_y) = Pos { lat: bounds.north, lon: bounds.east }.flat(center);
    let scale = (300.0 / half_x.max(30.0)).min(180.0 / half_y.max(30.0));
    let place = move |p: Pos| {
        let (x, y) = p.flat(center);
        (320.0 + x * scale, 200.0 - y * scale)
    };
    let now = (*minute.read()).min(steps);
    let at = from + i64::from(now) * 10_000;
    let name = |who: &str| {
        item.with.iter().chain([&item.by]).find(|p| p.name == who).map_or_else(|| who.to_string(), |p| p.shown.clone())
    };
    let line = |t: &Track| {
        let step = t.points.len().div_ceil(400).max(1);
        t.points
            .iter()
            .step_by(step)
            .map(|p| {
                let (x, y) = place(Pos { lat: p.lat, lon: p.lon });
                format!("{x:.1},{y:.1}")
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mine = item.by.me;
    let leave = item.id.clone();
    let play = move |_| {
        let on = !*playing.peek();
        playing.set(on);
        if on {
            if *minute.peek() >= steps {
                minute.set(0);
            }
            spawn(async move {
                while *playing.peek() && *minute.peek() < steps {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    let next = *minute.peek() + (steps / 200).max(1);
                    minute.set(next.min(steps));
                }
                playing.set(false);
            });
        }
    };
    rsx! {
        section { class: "card together",
            h2 { "Together" }
            svg { class: "route", view_box: "0 0 640 400", role: "img", "aria-label": "The ways of everybody who was there",
                for (i, t) in tracks.iter().enumerate() { polyline { key: "{t.id}", class: "way w{i % 5}", points: line(t) } }
                for (i, t) in tracks.iter().enumerate() {
                    if let Some((lat, lon, _)) = place_at(t, at) {
                        {
                            let (x, y) = place(Pos { lat, lon });
                            rsx! { circle { key: "{t.id}-at", class: "way-at w{i % 5}", cx: "{x:.1}", cy: "{y:.1}", r: "9" } }
                        }
                    }
                }
            }
            div { class: "together-time",
                button { class: "icon-button", "aria-label": if *playing.read() { "Pause" } else { "Play" }, onclick: play, Glyph { icon: if *playing.read() { Icon::Pause } else { Icon::Go } } }
                input { r#type: "range", min: "0", max: "{steps}", value: "{now}", "aria-label": "Time", "aria-valuetext": paceborne_core::units::clock(f64::from(now) * 10.0),
                    oninput: move |e| if let Ok(v) = e.value().parse() { playing.set(false); minute.set(v); } }
                span { {paceborne_core::units::clock(f64::from(now) * 10.0)} }
            }
            ul { class: "together-list",
                for (i, t) in tracks.iter().enumerate() {
                    li { key: "{t.id}-name", i { class: "way-dot w{i % 5}" } b { {name(&t.person)} }
                        span { {value(&place_at(t, at).map_or_else(|| "not there yet".into(), |(_, _, d)| units.distance_named(d))).into_owned()} }
                    }
                }
            }
            if mine { button { class: "text-button", onclick: move |_| friends.send(LeaveTogether { id: leave.clone() }, ""), "I was not with them" } }
        }
    }
}

#[component]
fn Menu(item: Item, onclose: EventHandler<()>, ontell: EventHandler<()>, oncopy: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let mut sure = use_signal(|| false);
    let (id, seen_id, gone, mute) = (item.id.clone(), item.id.clone(), item.id.clone(), !item.muted);
    let link = format!("{}/a/{}", friends.kept.read().address, item.id);
    let frame = format!(
        r#"<iframe src="{}/embed/{}" title="Activity" width="100%" height="620" style="border:0"></iframe>"#,
        friends.kept.read().address,
        item.id
    );
    let chosen = Seen::ALL.iter().position(|s| *s == item.seen).unwrap_or(0);
    rsx! {
        Sheet { title: "This one", onclose,
            div { class: "form",
                if item.by.me {
                    if item.club.is_none() {
                        div { class: "field", span { "Who sees it" }
                            Segments { label: "Who sees it", options: Seen::ALL.iter().map(|s| seen_name(*s).to_string()).collect::<Vec<_>>(), chosen,
                                onchange: move |i: usize| { friends.send(SetSeen { id: seen_id.clone(), seen: Seen::ALL[i] }, ""); onclose.call(()); } }
                        }
                    }
                    if item.seen == Seen::All { LinkField { label: "Whoever has this link sees it, also without an account", link } }
                    if item.seen == Seen::All && item.activity.is_some() { LinkField { label: "For a web page of your own: put this where it should be seen", link: frame } }
                    if *sure.read() {
                        button { class: "button bad", onclick: move |_| { friends.send(Unshare { id: gone.clone() }, "Taken back."); onclose.call(()); app.back(); }, "Yes, take it from the server" }
                    } else {
                        button { class: "button second", onclick: move |_| sure.set(true), Glyph { icon: Icon::Trash, size: 20 } "Take it back" }
                    }
                    p { class: "fine", "Your own activity on this device stays as it is." }
                } else {
                    if super::copy::can(&item) {
                        button { class: "button second", onclick: move |_| { onclose.call(()); oncopy.call(()); }, Glyph { icon: Icon::Plus, size: 20 } "I was there too" }
                        p { class: "fine", "For when your own device did not record: you get a copy of it among your activities." }
                    }
                    button { class: "button second", onclick: move |_| { onclose.call(()); ontell.call(()); }, Glyph { icon: Icon::Alert, size: 20 } "Report" }
                }
                button { class: "button second", onclick: move |_| { friends.send(MuteItem { id: id.clone(), on: mute }, if mute { "You get no more news about it." } else { "You get news about it again." }); onclose.call(()); },
                    if mute { "No more news about this" } else { "News about this again" } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_where_somebody_was() {
        let spot = |t: f32, lat: f64| Spot { t, lat, lon: 2.0, d: t * 3.0, ..Spot::default() };
        let track = Track { start_ms: 10_000, points: vec![spot(0.0, 1.0), spot(10.0, 1.001)], ..Track::default() };
        assert_eq!(place_at(&track, 9000), None);
        let (lat, _, d) = place_at(&track, 15_000).unwrap();
        assert!((lat - 1.0005).abs() < 1e-9 && (d - 15.0).abs() < 1e-6);
        assert_eq!(place_at(&track, 99_000).map(|p| p.2), Some(30.0));
    }
}
