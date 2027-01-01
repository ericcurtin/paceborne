// SPDX-License-Identifier: Apache-2.0
//! Who is on the way now, and showing others where I am.

use super::{open, use_ask, view, Face, Friends, LinkField, Page};
use crate::{
    model::{ago, local, App},
    sending::{self, Allowed, Sending},
    system,
    ui::{
        icons::{Glyph, Icon},
        map::{use_chart, Layers, MapView},
        parts::{Empty, Head, Row, Sheet, Stat, Stepper, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    units::clock,
};
use paceborne_map::{frame::Tone, Overlay};
use paceborne_social::*;
use paceborne_words::{rsx, say};
use std::time::Duration;

/// Without a sign of life for this long, it is said.
const QUIET_MS: i64 = 3 * 60_000;

fn use_lives() -> super::Got<Vec<Live>> {
    let mut got = use_ask(|| Lives {});
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_secs(20)).await;
            got.restart();
        }
    });
    got
}

#[component]
pub fn LivesPage() -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let got = use_lives();
    let mut begin = use_signal(|| false);
    let mut watch = use_signal(|| sending::allowed(app));
    let all = match view(got) {
        Ok(all) => all,
        Err(wait) => return rsx! { Head { title: "On the way now" } {wait} },
    };
    let mine = all.iter().find(|l| l.person.me).cloned();
    let ends = mine.is_some() && sending::current(app).is_some_and(|s| s.with_activity);
    let others: Vec<Live> = all.into_iter().filter(|l| !l.person.me).collect();
    let until =
        mine.as_ref().map(|l| local(l.until_ms, system::offset_min()).format("%H:%M").to_string()).unwrap_or_default();
    rsx! {
        Head { title: "On the way now" }
        section { class: "card form",
            if let Some(live) = mine {
                p { b { "Your position is shown." } if ends { " It ends with your activity, at {until} at the latest." } else { " It ends by itself at {until}." } }
                p { class: "muted", if live.spots.is_empty() { "Nothing was sent yet. It begins when you record outside." } else { "Last sent {ago(live.heard_ms)}." } }
                LinkField { label: "Whoever has this link sees you", link: format!("{}/live/{}", friends.kept.read().address, live.token) }
                button { class: "button second", onclick: move |_| open(app, Page::Live(live.person.name.clone())), "See what they see" }
                button { class: "button bad full", onclick: {
                    let token = live.token.clone();
                    move |_| {
                        // First here, so that nothing more goes out even when the server cannot be reached.
                        sending::set(app, None);
                        friends.send(EndLive { token: token.clone() }, "Your position is no longer shown.");
                    }
                }, "Stop showing it" }
            } else {
                p { "Let others see where you are while you are out. It ends with your activity, and then the server deletes the way." }
                button { class: "button full", onclick: move |_| begin.set(true), Glyph { icon: Icon::Signal, size: 20 } "Show where I am" }
            }
        }
        section { class: "card form",
            Switch { title: "Begin it on my watch", text: "The app on the watch gets a button for it during a recording", on: watch.read().is_some(), onchange: move |on: bool| {
                let kept = friends.kept.peek();
                let new = on.then(|| Allowed { address: kept.address.clone(), pass: kept.token.clone().unwrap_or_default(), hours: 3, followers: true });
                if sending::allow(app, new.clone()) { watch.set(new); }
            } }
            if let Some(now) = watch.read().clone() {
                Stepper { label: "Ends after", text: if now.hours == 1 { "1 hour".to_string() } else { say!("{} hours", now.hours) }, onstep: {
                    let now = now.clone();
                    move |by: i32| {
                        let new = Some(Allowed { hours: (i32::from(now.hours) + by).clamp(1, 24) as u8, ..now.clone() });
                        if sending::allow(app, new.clone()) { watch.set(new); }
                    }
                } }
                Switch { title: "My followers see it", text: "Off: only those to whom you give the link", on: now.followers, onchange: move |on| {
                    let new = Some(Allowed { followers: on, ..now.clone() });
                    if sending::allow(app, new.clone()) { watch.set(new); }
                } }
            }
        }
        if others.is_empty() {
            Empty { icon: Icon::Signal, title: "Nobody is out", text: "People you follow stand here while they show you their position." }
        } else {
            div { class: "rows",
                for live in others {
                    {
                        let name = live.person.name.clone();
                        rsx! {
                            button { key: "{live.person.name}", class: "row", onclick: move |_| open(app, Page::Live(name.clone())),
                                Face { person: live.person.clone() }
                                span { class: "row-text", b { "{live.person.shown}" } span { if live.title.is_empty() { "Heard {ago(live.heard_ms)}" } else { "{live.title} \u{b7} heard {ago(live.heard_ms)}" } } }
                                Glyph { icon: Icon::Next, size: 20 }
                            }
                        }
                    }
                }
            }
        }
        if *begin.read() { Begin { onclose: move |()| begin.set(false) } }
    }
}

#[component]
fn Begin(onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let mut title = use_signal(String::new);
    let mut hours = use_signal(|| 3u8);
    let mut followers = use_signal(|| true);
    let mut with_activity = use_signal(|| true);
    let mut busy = use_signal(|| false);
    let zones = crate::screens::private::zones(app).unwrap_or_default().len();
    rsx! {
        Sheet { title: "Show where I am", onclose,
            div { class: "form",
                label { class: "field", span { "What are you up to? You may leave it empty." }
                    input { maxlength: "100", placeholder: "Long run by the river", initial_value: "{title}", oninput: move |e| title.set(e.value()) }
                }
                Stepper { label: "Ends after", text: if *hours.read() == 1 { "1 hour".to_string() } else { say!("{} hours", hours.read()) }, onstep: move |by: i32| { let h = (i32::from(*hours.peek()) + by).clamp(1, 24); hours.set(h as u8); } }
                Switch { title: "End it with the activity", text: "Off: it goes on until the time above", on: *with_activity.read(), onchange: move |on| with_activity.set(on) }
                Switch { title: "My followers see it", text: "Off: only those to whom you give the link", on: *followers.read(), onchange: move |on| followers.set(on) }
                p { class: "fine", "While you record outside, your position, height and distance go to {friends.kept.read().title} about every 20 seconds. Your heart rate does not. It takes a little more of the battery." }
                div { class: "rows",
                    Row { icon: Icon::Lock, title: "Private places", text: if zones == 0 { "None. Your home would be seen." } else { "Not sent while you are in one" }, value: if zones == 0 { String::new() } else { zones.to_string() }, onclick: move |()| super::private_places(app) }
                }
                button { class: "button full", disabled: *busy.read(), onclick: move |_| {
                    busy.set(true);
                    let ask = StartLive { title: title.peek().trim().into(), hours: *hours.peek(), followers: *followers.peek() };
                    spawn(async move {
                        if let Some(live) = friends.tell(ask).await {
                            let kept = friends.kept.peek();
                            sending::set(app, Some(Sending {
                                address: kept.address.clone(),
                                pass: kept.token.clone().unwrap_or_default(),
                                live: live.token,
                                from_ms: paceborne_tracker::link::now_ms(),
                                until_ms: live.until_ms,
                                with_activity: *with_activity.peek(),
                            }));
                            drop(kept);
                            friends.again();
                            onclose.call(());
                        }
                        busy.set(false);
                    });
                }, "Show it now" }
            }
        }
    }
}

/// Somebody on the map, with what is known.
#[component]
pub fn LiveView(name: String) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let got = use_lives();
    let chart = use_chart();
    let mut seen = use_signal(|| 0usize);
    let who = name.clone();
    let live = use_memo(move || {
        let read = got.read();
        let all = read.as_ref()?.as_ref().ok()?;
        all.iter().find(|l| l.person.name == who).cloned()
    });
    let layers = use_memo(move || {
        let read = live.read();
        let Some(live) = &*read else { return Layers::default() };
        let way: Vec<Pos> = live.spots.iter().map(|s| Pos { lat: s.lat, lon: s.lon }).collect();
        let Some(&last) = way.last() else { return Layers::default() };
        Layers::new(vec![Overlay::route(way, Tone::Strong), Overlay::Here { pos: last, accuracy: None, heading: None }])
    });
    use_effect(move || {
        let read = live.read();
        let Some(live) = &*read else { return };
        let Some(last) = live.spots.last() else { return };
        let last = Pos { lat: last.lat, lon: last.lon };
        // The whole way at first, then the map goes along.
        if *seen.peek() == 0 {
            chart.fit(Bounds::of(live.spots.iter().map(|s| Pos { lat: s.lat, lon: s.lon })));
        } else if *seen.peek() != live.spots.len() {
            chart.follow(last);
        }
        seen.set(live.spots.len());
    });
    if let Err(wait) = view(got) {
        return rsx! { Head { title: "On the way now" } {wait} };
    }
    let Some(live) = live.read().clone() else {
        return rsx! {
            Head { title: "On the way now" }
            Empty { icon: Icon::Signal, title: "This is over", text: "The position is no longer shown, and the server has deleted the way." }
        };
    };
    let last = live.spots.last().cloned();
    let quiet = paceborne_tracker::link::now_ms() - live.heard_ms > QUIET_MS;
    let shown = if live.person.me { "You".to_string() } else { live.person.shown.clone() };
    rsx! {
        Head { title: shown, sub: live.title.clone() }
        if let Some(last) = last {
            div { class: "map-card tall", MapView { chart, label: "Where {live.person.shown} is", layers: layers() } }
            section { class: "card",
                if quiet { p { class: "failure", role: "status", "Nothing was heard since {ago(live.heard_ms)}. There may be no network there, or the recording has ended." } }
                dl { class: "stats",
                    Stat { name: "Distance", value: units.distance(f64::from(last.d)), unit: units.long_name() }
                    Stat { name: "Out for", value: clock((paceborne_tracker::link::now_ms() - live.started_ms).max(0) as f64 / 1000.0) }
                    if let Some(alt) = last.alt { Stat { name: "Height", value: units.height(f64::from(alt)) } }
                    Stat { name: "Heard", value: ago(live.heard_ms) }
                }
            }
        } else {
            Empty { icon: Icon::Signal, title: "No position yet", text: "It comes when the recording has begun and the way is outside of private places." }
        }
    }
}
