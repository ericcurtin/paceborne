// SPDX-License-Identifier: Apache-2.0
//! A workout from a sentence.

use super::{figure::Figure, line};
use crate::{
    model::App,
    screens::daily::{
        data::{now, Daily},
        open,
        parts::{use_settled, Area},
        Page,
    },
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head},
    },
};
use dioxus::prelude::*;
use paceborne_gym::{wish, Gear, CARE};
use paceborne_words::rsx;

const HURTS: &str =
    "Something hurts. This part of the body is left out, and there are no jumps. No app can tell what is wrong: \
    stop when it gets worse, and see a doctor or a physiotherapist when it stays.";

const EXAMPLES: [&str; 3] =
    ["20 minutes for legs and core, easy", "Ten minutes of stretching, quiet", "Half an hour for arms with dumbbells"];

#[component]
pub fn WishPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut text = use_signal(String::new);
    let settled = use_settled(text);
    let mut turn = use_signal(|| 0usize);
    let id = use_hook(|| paceborne_store::new_id(now().0));
    let mut have: Vec<Gear> = daily.settings.read().gear.iter().copied().collect();
    have.push(Gear::Chair);
    let said = !settled.read().trim().is_empty();
    let wish = wish::read(&settled.read(), &have);
    let made = said.then(|| wish.workout(&id, *turn.read())).flatten();
    rsx! {
        Head { title: "Workout from a sentence" }
        div { class: "columns",
            div {
                section { class: "card form",
                    Area { label: "What would you like?", value: text }
                    p { class: "fine", "Simple rules on this device look for the time, the parts of the body, the level and the gear." }
                    if !said {
                        div { class: "words", role: "group", "aria-label": "Examples",
                            for example in EXAMPLES { button { key: "{example}", class: "chip", onclick: move |_| text.set(example.into()), "{example}" } }
                        }
                    }
                    if said { p { role: "status", "{wish.text()}" } }
                }
                if said && wish.hurts { p { class: "care", role: "status", Glyph { icon: Icon::Info, size: 18 } "{HURTS}" } }
            }
            div {
                if let Some(w) = made {
                    section {
                        div { class: "section-head sub", h2 { "{w.name}" } span { class: "muted", "{line(&w)}" } }
                        div { class: "rows",
                            for (b, block) in w.blocks.iter().enumerate() {
                                for (i, step) in block.steps.iter().enumerate() {
                                    if let Some(e) = step.find() {
                                        div { key: "{b}{i}{e.key}", class: "row gym",
                                            button { class: "gym-open", onclick: move |_| open(app, Page::Exercise(e.key.into())),
                                                Figure { exercise: e.key, still: true, height: 52 }
                                                span { class: "row-text", b { "{e.name}" } span { "{step.text(super::weights(app))}" if block.rounds > 1 { ", {block.rounds} rounds" } } }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    button { class: "button lamp full", onclick: { let w = w.clone(); move |_| { let mut ready = daily.ready; ready.set(Some(w.clone())); open(app, Page::Play(w.id.clone())); } }, Glyph { icon: Icon::Go, size: 22 } "Start" }
                    div { class: "actions",
                        button { class: "button second", onclick: move |_| turn += 1, "Another one" }
                        button { class: "button second", onclick: move |_| if daily.keep(&w) { app.back(); open(app, Page::Workout(w.id.clone())); }, "Keep it" }
                    }
                } else if said {
                    section { class: "card", Empty { icon: Icon::Gym, title: "No exercise fits", text: "Take something out of the sentence, for example the level." } }
                }
                p { class: "fine", "{CARE}" }
            }
        }
    }
}
