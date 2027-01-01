// SPDX-License-Identifier: Apache-2.0
//! Finding people, who follows whom, and the page of a person.

use super::{open, use_ask, view, Face, FollowButton, Friends, ItemCard, Page, PersonRow, Tell};
use crate::{
    model::App,
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Sheet, Stat, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::units::{count, duration, Units};
use paceborne_social::*;
use paceborne_words::rsx;

#[component]
pub fn FindPeople() -> Element {
    let mut text = use_signal(String::new);
    // Waits until the typing stops.
    let mut asked = use_signal(String::new);
    let got = use_ask(move || Find { text: asked.read().clone() });
    let typed = move |e: FormEvent| {
        text.set(e.value());
        spawn(async move {
            let then = text.peek().clone();
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            if *text.peek() == then {
                asked.set(then.trim().to_string());
            }
        });
    };
    let list = match view(got) {
        Err(wait) => wait,
        Ok(all) if all.is_empty() => {
            rsx! { p { class: "muted", if asked.read().is_empty() { "Write at least two letters." } else { "Nobody with this name. Some people cannot be found: ask them for their name with the at sign." } } }
        }
        Ok(all) => {
            rsx! { div { class: "rows", for person in all { PersonRow { key: "{person.name}", person: person.clone(), FollowButton { person } } } } }
        }
    };
    rsx! {
        Head { title: "Find people" }
        label { class: "field", span { "Name" }
            input { r#type: "search", autocapitalize: "none", spellcheck: "false", initial_value: "{text}", oninput: typed }
        }
        {list}
    }
}

#[component]
pub fn FollowersPage() -> Element {
    let friends = use_context::<Friends>();
    let got = use_ask(|| Followers {});
    let body = match view(got) {
        Err(wait) => wait,
        Ok((them, mine)) => rsx! {
            div { class: "columns",
                div {
                    div { class: "section-head", h2 { "They follow you" } span { "{them.len()}" } }
                    if them.is_empty() { p { class: "muted", "Nobody yet." } }
                    div { class: "rows",
                        for person in them {
                            {
                                let name = person.name.clone();
                                rsx! {
                                    PersonRow { key: "{person.name}", person,
                                        button { class: "button small second", onclick: move |_| friends.send(DropFollower { name: name.clone() }, "They no longer follow you."), "Remove" }
                                    }
                                }
                            }
                        }
                    }
                }
                div {
                    div { class: "section-head", h2 { "You follow" } span { "{mine.len()}" } }
                    if mine.is_empty() { p { class: "muted", "Nobody yet." } }
                    div { class: "rows", for person in mine { PersonRow { key: "{person.name}", person: person.clone(), FollowButton { person } } } }
                }
            }
        },
    };
    rsx! { Head { title: "Followers" } {body} }
}

#[component]
fn Sums(title: String, sum: Sum, units: Units) -> Element {
    rsx! {
        section { class: "card",
            h2 { "{title}" }
            dl { class: "stats",
                Stat { name: "Activities", value: count(i64::from(sum.count)) }
                Stat { name: "Distance", value: units.distance_named(sum.meters) }
                Stat { name: "Time", value: duration(sum.moving_s) }
                Stat { name: "Climbed", value: units.height(sum.ascent) }
            }
        }
    }
}

#[component]
pub fn PersonPage(name: String) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let units = app.profile.read().units;
    let mut menu = use_signal(|| false);
    let mut telling = use_signal(|| false);
    let who = name.clone();
    let got = use_ask(move || GetProfile { name: who.clone() });
    let p = match view(got) {
        Ok(p) => p,
        Err(wait) => return rsx! { Head { title: "@{name}" } {wait} },
    };
    let person = p.person.clone();
    let write = name.clone();
    let (mute, block) = (name.clone(), name.clone());
    rsx! {
        Head { title: person.shown.clone(), sub: "@{person.name}",
            if !person.me { button { class: "icon-button", "aria-label": "More", onclick: move |_| menu.set(true), Glyph { icon: Icon::More } } }
        }
        div { class: "columns",
            div {
                section { class: "card profile-head",
                    Face { person: person.clone(), big: true }
                    div {
                        p { if p.followers == 1 { "1 follower" } else { "{p.followers} followers" } " \u{b7} follows {p.following}" }
                        if person.follows_me { p { class: "fine", "Follows you" } }
                        div { class: "chips",
                            FollowButton { person: person.clone() }
                            if person.me { button { class: "button small second", onclick: move |_| open(app, Page::Account), "Change your profile" } }
                            if !person.me && !person.blocked {
                                button { class: "button small second", onclick: move |_| super::threads::write_to(friends, write.clone()), Glyph { icon: Icon::Speech, size: 18 } "Message" }
                            }
                        }
                    }
                }
                if !person.text.is_empty() { section { class: "card", p { class: "prose", "{person.text}" } } }
                Sums { title: "Last four weeks", sum: p.weeks, units }
                Sums { title: "All in all", sum: p.ever, units }
                p { class: "fine", "Counted from what is shared with you." }
            }
            div {
                if person.blocked { p { class: "note", "You blocked this person. Neither of you sees the other." } }
                if p.items.is_empty() && !person.blocked { Empty { icon: Icon::People, title: "Nothing to see", text: "Nothing is shared with you here yet." } }
                for item in p.items { ItemCard { key: "{item.id}", item } }
            }
        }
        if *menu.read() {
            Sheet { title: person.shown.clone(), onclose: move |()| menu.set(false),
                div { class: "rows",
                    Switch { title: "Mute", text: "They stay out of your list and do not find out", on: person.muted,
                        onchange: move |on| friends.send(SetMute { name: mute.clone(), on }, "") }
                    Switch { title: "Block", text: "Neither of you sees or follows the other", on: person.blocked,
                        onchange: move |on| friends.send(SetBlock { name: block.clone(), on }, "") }
                }
                button { class: "button second full", onclick: move |_| { menu.set(false); telling.set(true); }, Glyph { icon: Icon::Alert, size: 20 } "Report" }
            }
        }
        if *telling.read() { Tell { about: About::Person, target: name.clone(), onclose: move |()| telling.set(false) } }
    }
}
