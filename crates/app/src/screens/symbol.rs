// SPDX-License-Identifier: Apache-2.0
//! The symbol of the app on the home screen, in the colours that a person likes.

use crate::system;
use dioxus::prelude::*;
use paceborne_words::rsx;
use serde_json::json;

/// Name, title, sky at the top and the bottom, path and light: as in `xtask/src/icon.rs`.
const LOOKS: [(&str, &str, [&str; 4]); 5] = [
    ("night", "Night", ["#223a54", "#101826", "#f0f4f8", "#ffb03a"]),
    ("dawn", "Dawn", ["#f08a5c", "#5c2c54", "#fff6ec", "#ffe08a"]),
    ("day", "Day", ["#fcfcfa", "#d8e4ee", "#1c3048", "#ee8410"]),
    ("forest", "Forest", ["#266250", "#0a2220", "#ecf8f0", "#ffd058"]),
    ("plain", "Plain", ["#2c2c2e", "#0c0c0e", "#ffffff", "#ffffff"]),
];

fn chosen(answer: &serde_json::Value) -> Option<String> {
    answer["name"].as_str().map(str::to_string)
}

/// Nothing where the system has one fixed symbol.
#[component]
pub fn Setting() -> Element {
    let mut now = use_signal(|| chosen(&system::ask(json!({ "do": "symbol" }))));
    let Some(name) = now() else { return rsx! {} };
    rsx! {
        div { class: "field",
            span { "Symbol on the home screen" }
            div { class: "symbols", role: "group", "aria-label": "Symbol on the home screen",
                for (id, title, colours) in LOOKS {
                    button { key: "{id}", "aria-pressed": "{name == id}",
                        onclick: move |_| {
                            system::ask(json!({ "do": "symbol", "name": id }));
                            now.set(Some(id.to_string()));
                        },
                        Drawing { id, colours }
                        span { "{title}" }
                    }
                }
            }
        }
    }
}

#[component]
fn Drawing(id: &'static str, colours: [&'static str; 4]) -> Element {
    let [top, bottom, path, lamp] = colours;
    rsx! {
        svg { view_box: "0 0 100 100", "aria-hidden": "true",
            defs {
                linearGradient { id: "sky-{id}", x1: "0", y1: "0", x2: "0.15", y2: "1",
                    stop { offset: "0", "stop-color": top }
                    stop { offset: "1", "stop-color": bottom }
                }
                linearGradient { id: "beam-{id}", x1: "1", y1: "0", x2: "0", y2: "0",
                    stop { offset: "0", "stop-color": lamp, "stop-opacity": "0.24" }
                    stop { offset: "1", "stop-color": lamp, "stop-opacity": "0" }
                }
            }
            rect { width: "100", height: "100", rx: "23", fill: "url(#sky-{id})" }
            path { d: "M70 28.5 0 5V38Z", fill: "url(#beam-{id})" }
            path { d: "M70 28.5 0 13V30Z", fill: "url(#beam-{id})" }
            path { d: "M27 76C29.9 73.1 32.7 68.8 35.6 66.1S41.3 62.4 44.2 61.2 49.9 58.3 52.8 54.3 58.5 43.9 61.4 38.4 67.1 28.5 70 28.5", fill: "none", stroke: path, "stroke-width": "8.2", "stroke-linecap": "round" }
            circle { cx: "70", cy: "28.5", r: "10.8", fill: bottom }
            circle { cx: "70", cy: "28.5", r: "7.9", fill: lamp }
        }
    }
}
