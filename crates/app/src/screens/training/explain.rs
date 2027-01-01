// SPDX-License-Identifier: Apache-2.0
use super::Page;
use crate::{
    model::{App, Screen},
    ui::parts::{Head, Row},
};
use dioxus::prelude::*;
use paceborne_train::explain::{topic as find, TOPICS};
use paceborne_words::rsx;

#[component]
pub fn Explain(topic: Option<String>) -> Element {
    let app = use_context::<App>();
    let Some(t) = topic.as_deref().and_then(find) else {
        return rsx! {
            Head { title: "How things are worked out" }
            p { class: "muted", "Every number that Paceborne works out follows a published method. Here is which one, and what it cannot tell." }
            div { class: "rows",
                for t in TOPICS {
                    Row { key: "{t.key}", title: t.title, text: t.meaning, onclick: move |()| app.open(Screen::Training(Page::Explain(Some(t.key.into())))) }
                }
            }
        };
    };
    rsx! {
        Head { title: t.title }
        section { class: "card prose",
            p { "{t.meaning}" }
            h3 { "How it is made" }
            p { "{t.method}" }
            if !t.formula.is_empty() { p { class: "formula", "{crate::ui::formula(t.formula)}" } }
            h3 { "What it cannot tell" }
            p { "{t.limits}" }
            h3 { "Source" }
            p { class: "muted", "{t.source}" }
        }
        p { class: "fine", "Paceborne is not a medical device." }
    }
}
