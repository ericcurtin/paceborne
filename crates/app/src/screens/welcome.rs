// SPDX-License-Identifier: Apache-2.0
use super::settings::BodyFields;
use crate::{app::Mark, model::App};
use dioxus::prelude::*;
use paceborne_words::rsx;

#[component]
pub fn Welcome() -> Element {
    let app = use_context::<App>();
    let mut second = use_signal(|| false);
    if *second.read() {
        return rsx! {
            div { class: "screen",
                div {
                    h1 { "About you" }
                    p { class: "muted", "Better estimates of distance from steps and of energy. Leave out what you like; it can be changed later in Settings." }
                }
                BodyFields {}
                button { class: "button full push", onclick: move |_| app.set(|p| p.welcomed = true), "Done" }
            }
        };
    }
    rsx! {
        div { class: "screen",
            Mark { size: 64 }
            h1 { "Run, walk, sleep, and carry the lamp oil" }
            p { class: "muted", "Paceborne records your activities, keeps your health data in one place, and plays an adventure in your headphones while you move." }
            ul { class: "steps",
                li { div { b { "It is yours. " } "Everything stays on this device. There is no account, no advertising and nothing to buy." } }
                li { div { b { "It asks when it needs something. " } "You choose what it may use, at the moment it is useful." } }
                li { div { b { "It is not a doctor. " } "Paceborne is no medical device. If something about your health worries you, see a doctor." } }
            }
            button { class: "button full push", onclick: move |_| { second.set(true); crate::model::scroll_up(); }, "Go on" }
            button { class: "text-button", onclick: move |_| app.set(|p| p.welcomed = true), "Skip" }
        }
    }
}
