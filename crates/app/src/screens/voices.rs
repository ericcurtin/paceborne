// SPDX-License-Identifier: Apache-2.0
//! Recorded voices that do not come with the app.

use super::maps::bytes;
use crate::{
    model::{App, Screen},
    ui::{
        icons::{Glyph, Icon},
        parts::Head,
    },
    voices::{get, get_all, is_in_use, remove, stop, Fetching},
};
use dioxus::prelude::*;
use paceborne_audio::shelf::{offer_for, offers, Offer, State};
use paceborne_words::{rsx, say};

#[component]
pub fn VoicesPage() -> Element {
    let app = use_context::<App>();
    let fetching = use_context::<Fetching>();
    let _ = fetching.turn.read();
    let offers = offers();
    let data = app.dir();
    let wanted: Vec<Offer> = offers.iter().filter(|o| o.state(&data) != State::Here).cloned().collect();
    let size = bytes(wanted.iter().map(|o| o.size).sum());
    let device = if cfg!(any(target_os = "android", target_os = "ios")) { "phone" } else { "computer" };
    rsx! {
        Head { title: "Voices" }
        p { class: "muted", "The coach and the first three missions have their voices already. Voices for more of the story can be loaded here. Without them the {device}'s own voice reads the lines, or you read them on the screen." }
        if offers.is_empty() {
            p { "There are no more voices yet." }
        } else {
            if wanted.len() > 1 && fetching.now.read().is_none() {
                button { class: "button full", disabled: is_in_use(app), onclick: move |_| get_all(app, fetching, wanted.clone()), "Get them all, {size}" }
            }
            div { class: "rows",
                for offer in offers { Pack { key: "{offer.name}", offer } }
            }
        }
        if is_in_use(app) { p { class: "muted", role: "status", "A run is not finished yet. Voices can be changed after it." } }
        p { class: "fine", "The files come from this project's releases on GitHub, and only when you ask for them. GitHub sees the address of your connection, as every website does. Nothing about you, your runs or your health is sent. The voices are made by a computer. They are not recordings of actors." }
    }
}

#[component]
fn Pack(offer: Offer) -> Element {
    let app = use_context::<App>();
    let fetching = use_context::<Fetching>();
    let _ = fetching.turn.read();
    let state = offer.state(&app.dir());
    let now = fetching.now.read().clone();
    let (busy, used) = (now.is_some(), is_in_use(app));
    let mine = now.filter(|l| l.name == offer.name);
    let size = bytes(offer.size);
    let text = match (&mine, state) {
        (Some(l), _) => say!("{} of {size}", bytes(l.bytes)),
        _ if fetching.queue.read().iter().any(|o| o.name == offer.name) => say!("Waits for its turn, {size}"),
        (_, State::Here) => say!("On this device, {size}"),
        (_, State::Other) => say!("A new version is there, {size}"),
        (_, State::Missing) => size,
    };
    let part = mine.as_ref().map(|l| l.bytes as f64 / offer.size.max(1) as f64 * 100.0);
    let (wanted, unwanted) = (offer.clone(), offer.clone());
    rsx! {
        div { class: "row voice-pack",
            span { class: "row-text", b { "{offer.what}" } span { "{text}" }
                if let Some(part) = part {
                    div { class: "save-bar", role: "progressbar", "aria-label": "Loaded so far", "aria-valuenow": "{part:.0}", "aria-valuemin": "0", "aria-valuemax": "100", i { style: "width:{part:.1}%" } }
                }
            }
            if mine.is_some() {
                button { class: "button small second", "aria-label": "Stop loading {offer.what}", onclick: move |_| stop(fetching), "Stop" }
            } else {
                if state != State::Missing {
                    button { class: "button small second", disabled: used || busy, "aria-label": "Remove {offer.what}", onclick: move |_| remove(app, fetching, &unwanted), "Remove" }
                }
                if state != State::Here {
                    button { class: "button small second", disabled: used || busy, "aria-label": "Get {offer.what}", onclick: move |_| get(app, fetching, wanted.clone()), "Get" }
                }
            }
        }
    }
}

/// One line on the page of a mission whose voices are not on this device.
#[component]
pub fn Unvoiced(mission: String) -> Element {
    let app = use_context::<App>();
    let fetching = use_context::<Fetching>();
    let _ = fetching.turn.read();
    let offer = offer_for(&mission).filter(|o| o.state(&app.dir()) == State::Missing);
    let Some(offer) = offer else { return rsx! {} };
    rsx! {
        section { class: "card saving",
            p { class: "muted", "The voices of this mission are not on this device. They are {bytes(offer.size)} to load." }
            button { class: "button small second", onclick: move |_| app.open(Screen::Voices), Glyph { icon: Icon::Voice, size: 18 } "Voices" }
        }
    }
}
