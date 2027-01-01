// SPDX-License-Identifier: Apache-2.0
//! The list of ready routes.

use super::maps::{bytes, Page};
use crate::{
    atlas::Atlas,
    model::{App, Screen},
    ready::{get, look, Fault, List, Ready, Shown},
    ui::{
        icons::Icon,
        parts::{Empty, Head, Row},
    },
};
use dioxus::prelude::*;
use paceborne_words::{rsx, say};

#[component]
pub fn ReadyRow() -> Element {
    let app = use_context::<App>();
    rsx! { Row { icon: Icon::Star, title: "Ready routes", text: "Load one and follow it", onclick: move |()| app.open(Screen::Map(Page::Ready)) } }
}

#[component]
pub fn ReadyPage() -> Element {
    let shown = use_context::<Shown>();
    use_hook(move || look(shown));
    let list = shown.list.read().clone();
    rsx! {
        Head { title: "Ready routes" }
        match list {
            List::Loading => rsx! { p { class: "muted", role: "status", "Loading the list" } },
            List::Failed(fault) => rsx! {
                Empty { icon: Icon::Route, title: "The list did not come",
                    text: if fault == Fault::Network { "Ready routes need the internet to load. Your own routes work without it." } else { "The list is damaged. Try it again later." },
                    button { class: "button second", onclick: move |_| look(shown), "Try again" }
                }
            },
            List::Here(all) if all.is_empty() => rsx! {
                Empty { icon: Icon::Route, title: "Nothing there yet", text: "Ready routes show up here as soon as there are some. The app needs no update for that." }
            },
            List::Here(all) => rsx! {
                div { class: "rows",
                    for ready in all { ReadyOne { key: "{ready.file}", ready } }
                }
            },
        }
        p { class: "fine", "The list and the routes come from this project's releases on GitHub, and only when you ask for them. GitHub sees the address of your connection, as every website does. A route that you load is kept with your own, and works without a connection." }
    }
}

#[component]
fn ReadyOne(ready: Ready) -> Element {
    let app = use_context::<App>();
    let book = use_context::<Atlas>().book;
    let shown = use_context::<Shown>();
    let units = app.profile.read().units;
    let id = ready.id();
    let here = book.get(&id).is_some();
    let now = shown.now.read().clone();
    let mine = now.as_ref() == Some(&ready.file);
    let fault = shown.failed.read().as_ref().filter(|f| f.0 == ready.file).map(|f| f.1);
    let facts = say!("{}  \u{b7}  {} up", units.distance_named(ready.km * 1000.0), units.height(ready.climb));
    let state = match fault {
        _ if mine => "Loading".into(),
        _ if here => "Kept with your routes.".into(),
        Some(Fault::Network) => "It could not be loaded. Check the connection.".into(),
        Some(Fault::Damaged) => "The download was damaged. Try it again.".into(),
        None => bytes(ready.size),
    };
    let wanted = ready.clone();
    rsx! {
        div { class: "row",
            span { class: "row-text", b { "{ready.name}" } span { "{facts}" } span { "{ready.area}" } span { role: "status", "{state}" } }
            if here {
                button { class: "button small second", "aria-label": "Open {ready.name}", onclick: move |_| app.open(Screen::Map(Page::Route(id.clone()))), "Open" }
            } else {
                button { class: "button small second", disabled: now.is_some(), "aria-label": "Get {ready.name}", onclick: move |_| get(app, book, shown, wanted.clone()), "Get" }
            }
        }
    }
}
