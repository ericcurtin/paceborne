// SPDX-License-Identifier: Apache-2.0
//! Shares one activity, and shows before what exactly goes out.

use super::{facts, open, use_ask, when, Friends, Page};
use crate::{
    model::{App, Screen},
    screens::{private, training::state::Training},
    ui::{
        charts::RouteShape,
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Stat, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::geo::Pos;
use paceborne_diary::gear::Gear;
use paceborne_social::{
    outgoing::{shared, Hide},
    Clubs, Seen, Share, SharedKeys, Unshare,
};
use paceborne_words::rsx;

/// What can be left away, with what it is.
#[allow(clippy::type_complexity)]
const PARTS: [(&str, fn(&mut Hide) -> &mut bool); 7] = [
    ("The way on the map", |h| &mut h.way),
    ("Heart rate", |h| &mut h.heart),
    ("Power", |h| &mut h.power),
    ("Energy", |h| &mut h.energy),
    ("The time of day", |h| &mut h.hour),
    ("Gear", |h| &mut h.gear),
    ("My note", |h| &mut h.note),
];

/// What leaves this device for this activity.
fn made(app: App, id: &str, hide: Hide) -> Option<(paceborne_social::Shared, Vec<paceborne_social::Spot>)> {
    let mut a = app.activity(id)?;
    let points = app.store().borrow().points(id).ok()?;
    let things: Vec<Gear> = app.store().borrow().kept().unwrap_or_default();
    // Others see the name of the thing. One that is gone has none.
    a.gear = a.gear.and_then(|g| things.iter().find(|t| t.is(&g)).map(|t| t.name.clone()));
    let effort = try_consume_context::<Training>()
        .and_then(|t| t.all.peek().iter().find(|i| i.id == id).and_then(|i| i.effort.as_ref().map(|e| e.score)));
    Some(shared(&a, &points, &private::zones(app)?, hide, effort))
}

#[component]
pub fn SharePage(id: String) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let first = friends.kept.peek().clone();
    let mut hide = use_signal(|| first.hide);
    let mut seen = use_signal(|| if first.seen == Seen::Me { Seen::Followers } else { first.seen });
    let mut heat = use_signal(|| first.heat);
    let mut club = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let clubs = use_ask(|| Clubs { all: false });
    let keys = use_ask(|| SharedKeys {});
    let key = id.clone();
    // Made again when somebody comes back from the private places.
    let out = use_memo(move || {
        app.path.read();
        made(app, &key, *hide.read())
    });
    let Some((activity, points)) = out.read().clone() else {
        return rsx! {
            Head { title: "Share" }
            Empty { icon: Icon::Info, title: "Nothing to share", text: "This activity was deleted, or your private places could not be read." }
        };
    };
    let there = keys
        .read()
        .as_ref()
        .and_then(|k| k.as_ref().ok())
        .and_then(|k| k.iter().find(|k| k.0 == id))
        .map(|k| k.1.clone());
    let mine: Vec<_> = clubs.read().as_ref().and_then(|c| c.as_ref().ok()).cloned().unwrap_or_default();
    let zones = private::zones(app).unwrap_or_default().len();
    let line: Vec<Pos> = points.iter().map(|p| Pos { lat: p.lat, lon: p.lon }).collect();
    let track = app.activity(&id).is_some_and(|a| a.summary.meters > 10.0);
    let send = {
        let (activity, points) = (activity.clone(), points.clone());
        move |_| {
            busy.set(true);
            friends.set(|k| {
                k.hide = *hide.peek();
                k.seen = *seen.peek();
                k.heat = *heat.peek();
            });
            let ask = Share {
                activity: activity.clone(),
                points: points.clone(),
                seen: *seen.peek(),
                club: club.peek().clone(),
                heat: *heat.peek() && !hide.peek().way,
            };
            spawn(async move {
                match friends.ask_for(ask, 120).await {
                    Ok(item) => {
                        friends.again();
                        app.say("Shared.");
                        app.replace(Screen::Friends(Page::Item(item.id)));
                    }
                    Err(why) => app.warn(why),
                }
                busy.set(false);
            });
        }
    };
    rsx! {
        Head { title: "Share", sub: activity.name.clone() }
        div { class: "columns",
            div {
                section { class: "card",
                    h2 { "This goes to {friends.kept.read().title}" }
                    p { class: "muted", "{activity.name} \u{b7} {when(&activity)}" }
                    if line.len() > 1 { RouteShape { points: line, height: 200 } }
                    else if track && !hide.read().way { p { class: "fine", "No way goes along: there is none, or all of it lies in your private places." } }
                    dl { class: "stats", for (name, value) in facts(app, &activity) { Stat { key: "{name}", name, value } } }
                    if let Some(gear) = &activity.gear { p { class: "fine", "With {gear}" } }
                    if !activity.note.is_empty() { p { class: "prose", "{activity.note}" } }
                }
                div { class: "rows",
                    Row { icon: Icon::Lock, title: "Private places", text: if zones == 0 { "None. Others see where the way begins and ends." } else { "Cut out here, before anything is sent" }, value: if zones == 0 { String::new() } else { zones.to_string() }, onclick: move |()| super::private_places(app) }
                }
            }
            div {
                section { class: "card form",
                    if !mine.is_empty() {
                        label { class: "field", span { "Where" }
                            select { onchange: move |e| club.set(Some(e.value()).filter(|v| !v.is_empty())),
                                option { value: "", "With my followers or everybody" }
                                for c in mine { option { key: "{c.id}", value: "{c.id}", "In the club {c.name}" } }
                            }
                        }
                    }
                    if club.read().is_none() {
                        div { class: "field", span { "Who sees it" }
                            Segments { label: "Who sees it", options: vec!["Followers".into(), "Everybody".into()], chosen: usize::from(*seen.read() == Seen::All), onchange: move |i: usize| seen.set([Seen::Followers, Seen::All][i]) }
                        }
                        if *seen.read() == Seen::All { p { class: "fine", "Everybody is the whole server, and whoever gets the link." } }
                    }
                }
                div { class: "rows",
                    for (name, part) in PARTS {
                        {
                            let mut now = *hide.read();
                            let on = !*part(&mut now);
                            rsx! { Switch { key: "{name}", title: name, on, onchange: move |on: bool| *part(&mut hide.write()) = !on } }
                        }
                    }
                }
                if !hide.read().way {
                    div { class: "rows",
                        Switch { title: "Count on the map of all", text: "Helps to show where many people go. Nobody can be told from it.", on: *heat.read(), onchange: move |on| heat.set(on) }
                    }
                }
                button { class: "button full", disabled: *busy.read(), onclick: send,
                    Glyph { icon: Icon::Share, size: 20 }
                    if *busy.read() { "Sharing\u{2026}" } else if there.is_some() { "Share it anew" } else { "Share it" }
                }
                if let Some(item) = there {
                    {
                        let (see, gone) = (item.clone(), item);
                        rsx! {
                            p { class: "fine", "It is shared already. Sharing it anew replaces what is there; cheers and comments stay." }
                            button { class: "button second full", onclick: move |_| open(app, Page::Item(see.clone())), "See it there" }
                            button { class: "button bad full", onclick: move |_| friends.send(Unshare { id: gone.clone() }, "It is no longer shared."), "Share it no longer" }
                        }
                    }
                }
            }
        }
    }
}
