// SPDX-License-Identifier: Apache-2.0
//! The symbol of the app that somebody has chosen: on the home screen of a phone, or on the window.

use crate::{model::App, system};
use base64::{engine::general_purpose::STANDARD, Engine};
use dioxus::prelude::*;

struct Look {
    key: &'static str,
    name: &'static str,
    #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
    pixels: &'static [u8],
    picture: &'static [u8],
}

const LOOKS: &[Look] = &include!(concat!(env!("OUT_DIR"), "/looks.rs"));

/// An unknown key is the first symbol, the one of a new install.
fn chosen(key: &str) -> &'static Look {
    LOOKS.iter().find(|l| l.key == key).unwrap_or(&LOOKS[0])
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn window_icon(key: &str) -> Option<dioxus::desktop::tao::window::Icon> {
    dioxus::desktop::tao::window::Icon::from_rgba(chosen(key).pixels.to_vec(), 128, 128).ok()
}

/// Puts the chosen symbol on the window. A phone keeps it by itself, so there it is told only once.
pub fn follow(app: App) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let key = use_memo(move || app.profile.read().symbol.clone());
        use_effect(move || dioxus::desktop::window().set_window_icon(window_icon(&key.read())));
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = app;
}

fn choose(app: App, look: &Look) {
    app.set(|p| p.symbol = look.key.to_string());
    if system::IS_ANDROID {
        let all: Vec<&str> = LOOKS.iter().map(|l| l.key).collect();
        system::ask(serde_json::json!({ "do": "symbol", "all": all, "chosen": look.key }));
    }
}

#[component]
pub fn Symbols() -> Element {
    let app = use_context::<App>();
    let now = chosen(&app.profile.read().symbol).key;
    if cfg!(target_os = "ios") {
        return rsx! {};
    }
    rsx! {
        div { class: "field",
            span { "Symbol of the app" }
            div { class: "symbols", role: "group", "aria-label": "Symbol of the app",
                for look in LOOKS {
                    button { key: "{look.key}", "aria-label": "{look.name}", "aria-pressed": "{look.key == now}", onclick: move |_| choose(app, look),
                        img { alt: "", src: "data:image/png;base64,{STANDARD.encode(look.picture)}" }
                        "{look.name}"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_symbol_is_the_first_one() {
        assert_eq!(chosen("").key, LOOKS[0].key);
        assert_eq!(chosen("ink").name, "Black and white");
        assert!(LOOKS.iter().all(|l| l.pixels.len() == 128 * 128 * 4));
    }
}
