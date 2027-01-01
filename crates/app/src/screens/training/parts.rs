// SPDX-License-Identifier: Apache-2.0
use super::{Page, Training};
use crate::{
    model::{App, Screen},
    ui::icons::{Glyph, Icon},
};
use dioxus::prelude::*;
use paceborne_words::rsx;

/// Opens how a number is worked out.
#[component]
pub fn Why(topic: String, #[props(default = "How this is worked out".to_string())] text: String) -> Element {
    let app = use_context::<App>();
    rsx! {
        button { class: "why-link", onclick: move |_| app.open(Screen::Training(Page::Explain(Some(topic.clone())))),
            Glyph { icon: Icon::Info, size: 18 } "{text}"
        }
    }
}

/// Says that numbers are still being worked out.
#[component]
pub fn Working() -> Element {
    let left = *use_context::<Training>().left.read();
    if left == 0 {
        return rsx! {};
    }
    rsx! {
        p { class: "working", role: "status",
            if left == 1 { "Looking at one more activity." } else { "Looking at {left} more activities. The numbers may still change." }
        }
    }
}

/// For what there is nothing of. While activities are still being looked at, nobody can say that.
#[component]
pub fn Nothing(children: Element) -> Element {
    let left = *use_context::<Training>().left.read();
    if left > 0 {
        return rsx! { div { class: "card wait", "aria-hidden": "true", i {} i {} i {} } };
    }
    children
}
