// SPDX-License-Identifier: Apache-2.0
//! How every value is worked out, with its source.

use super::{open, Page};
use crate::{
    model::App,
    ui::{
        icons::Icon,
        parts::{Empty, Head, Row},
    },
};
use dioxus::prelude::*;
use paceborne_health::explain::{topic, AREAS};
use paceborne_words::rsx;

#[component]
pub fn ExplainPage(topic: String) -> Element {
    let app = use_context::<App>();
    let Some(t) = self::topic(&topic) else {
        return rsx! {
            Head { title: "How it is worked out" }
            Empty { icon: Icon::Book, title: "There is no page about this", text: "The list has every value that Paceborne works out.",
                button { class: "button", onclick: move |_| open(app, Page::Explanations), "Open the list" }
            }
        };
    };
    rsx! {
        Head { title: t.title }
        article { class: "card prose explain",
            p { class: "lead", "{t.meaning}" }
            h2 { "How it is made" }
            p { "{t.method}" }
            h2 { "Formula" }
            p { class: "formula", "{crate::ui::formula(t.formula)}" }
            h2 { "Published in" }
            p { "{t.source}" }
            h2 { "What it cannot tell" }
            p { "{t.limits}" }
        }
        p { class: "fine", "Paceborne is not a medical device. If something worries you, see a doctor." }
        button { class: "text-button why", onclick: move |_| open(app, Page::Explanations), "All explanations" }
    }
}

#[component]
pub fn Explanations() -> Element {
    let app = use_context::<App>();
    rsx! {
        Head { title: "How everything is worked out" }
        p { class: "muted", "Every value that Paceborne works out itself, with the method and where it was published." }
        for area in AREAS {
            section { key: "{area.title}",
                div { class: "section-head sub", h2 { "{area.title}" } }
                div { class: "rows",
                    for t in area.topics {
                        Row { key: "{t.key}", icon: None, title: t.title, text: t.meaning, onclick: move |()| open(app, Page::Explain(t.key.into())) }
                    }
                }
            }
        }
    }
}
