// SPDX-License-Identifier: Apache-2.0
//! Which numbers are on the screen during a recording, and in what order.

use crate::{
    model::App,
    ui::{
        icons::{Glyph, Icon},
        parts::Head,
    },
};
use dioxus::prelude::*;
use paceborne_core::field::{Field, MOST, USUAL};
use paceborne_words::rsx;

#[component]
pub fn Values() -> Element {
    let app = use_context::<App>();
    let profile = app.profile.read();
    let sport = profile.last_sport;
    let chosen = profile.fields.clone();
    let count = chosen.len();
    rsx! {
        Head { title: "Values during a run" }
        p { class: "muted", "The distance is always the large number at the top. These are below it, up to {MOST}." }
        section { class: "rows", "aria-label": "Shown",
            for (i, f) in chosen.iter().copied().enumerate() {
                div { key: "{f:?}", class: "row",
                    span { class: "row-text", b { "{f.name(sport)}" } }
                    button { class: "icon-button up", disabled: i == 0, "aria-label": "Move {f.name(sport)} up",
                        onclick: move |_| app.set(|p| p.fields.swap(i - 1, i)), Glyph { icon: Icon::Back, size: 20 } }
                    button { class: "icon-button", disabled: count == 1, "aria-label": "Take {f.name(sport)} away",
                        onclick: move |_| app.set(|p| p.fields.retain(|x| *x != f)), Glyph { icon: Icon::Close } }
                }
            }
        }
        if count < MOST {
            h2 { "Add" }
            div { class: "chips wrap", role: "group", "aria-label": "Add",
                for f in Field::ALL.into_iter().filter(|f| !chosen.contains(f)) {
                    button { key: "{f:?}", class: "chip", onclick: move |_| app.set(|p| p.fields.push(f)), Glyph { icon: Icon::Plus, size: 18 } "{f.name(sport)}" }
                }
            }
        } else {
            p { class: "fine", "Take one away to add another." }
        }
        if chosen != USUAL { button { class: "text-button", onclick: move |_| app.set(|p| p.fields = USUAL.to_vec()), "Back to the usual ones" } }
    }
}
