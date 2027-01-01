// SPDX-License-Identifier: Apache-2.0
//! What the phone lets Paceborne do and what may use the internet, each with its reason, on one page.

use super::{connect, daily, friends, maps, weather};
use crate::{
    atlas::Atlas,
    model::{App, Screen},
    system::{self, Phone},
    ui::{
        icons::Icon,
        parts::{Head, Row, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_food::lookup;
use paceborne_words::{rsx, say};

struct Permission {
    icon: Icon,
    name: &'static str,
    why: &'static str,
    asks: Vec<&'static str>,
}

/// What this phone has a permission for. What the phone does not have or does not ask is left out.
fn of_phone(phone: &Phone) -> Vec<Permission> {
    let mut out = Vec::new();
    let mut add = |icon, name, why, asks: &[&'static str]| out.push(Permission { icon, name, why, asks: asks.into() });
    if phone.gps {
        add(
            Icon::Here,
            "Position",
            "Distance, pace and your route. Read only while you record.",
            &[system::LOCATION, system::COARSE],
        );
    }
    if phone.steps && (system::IS_IPHONE || phone.android >= 29) {
        add(
            Icon::Steps,
            "Physical activity",
            if system::IS_ANDROID {
                "Counts your steps: all day, and in tunnels and on a treadmill while you record."
            } else {
                "Counts steps while you record: in tunnels, under trees and on a treadmill."
            },
            &[system::STEPS],
        );
    }
    if system::IS_IPHONE || phone.android >= 33 {
        add(
            Icon::Bell,
            "Notifications",
            "The running recording with its pause button, and the reminders you switch on.",
            &[system::NOTIFY],
        );
    }
    if phone.bluetooth && phone.android >= 31 {
        add(
            Icon::Bluetooth,
            "Devices nearby",
            "Finds and reads your heart-rate strap, scale and other sensors. Not used for your position.",
            &[system::SCAN, system::CONNECT],
        );
    }
    if phone.camera || phone.front_camera {
        add(
            Icon::Camera,
            "Camera",
            "Barcodes, pulse from a fingertip and breathing from the chest, only while that page is open. No picture is kept.",
            &[system::CAMERA],
        );
    }
    if phone.microphone && phone.movement {
        add(
            Icon::Moon,
            "Microphone",
            "Snoring and noise at night, only when you switch it on for the night. No sound is kept.",
            &[system::MICROPHONE],
        );
    }
    out
}

fn is_given(permission: &Permission) -> bool {
    // An approximate position is not enough for a recording, so the exact one counts.
    permission.asks.iter().filter(|p| **p != system::COARSE).all(|p| system::has(p))
}

#[component]
pub fn Allowed() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<daily::Daily>();
    let friends = use_context::<friends::Friends>();
    let atlas = use_context::<Atlas>();
    let list = use_memo(move || {
        // Looked up again after an answer, and when somebody comes back from the settings of the phone.
        let _ = (app.asked.read(), app.awake.read());
        let all = of_phone(&app.phone.read());
        all.into_iter().map(|p| (is_given(&p), p.icon, p.name, p.why, p.asks)).collect::<Vec<_>>()
    });
    let health = use_memo(move || {
        let _ = (app.asked.read(), app.awake.read());
        connect::kinds_allowed()
    });
    let (lookup_on, chat, open) = {
        let s = daily.settings.read();
        (s.lookup.on, if s.chat.on { s.chat.address.clone() } else { String::new() }, s.open.on)
    };
    rsx! {
        Head { title: "Permissions and internet" }
        section { class: "card",
            h2 { "Nothing is collected" }
            p { class: "muted", "Paceborne has no account, no advertising and no statistics about you. Your activities are not used for studies, for maps or to train anything, so there is no such choice to make. Everything below can stay off." }
        }
        div { class: if system::IS_PHONE { "columns" },
            if system::IS_PHONE {
                div {
                    div { class: "section-head sub", h2 { "What the phone allows" } }
                    div { class: "rows",
                        for (given, icon, name, why, asks) in list.read().iter().cloned() {
                            Row { key: "{name}", icon, title: name, text: why, value: if given { "Allowed" } else { "Off" },
                                onclick: move |()| if given { system::act("app-settings") } else { system::request(&asks) } }
                        }
                        Row { icon: Icon::Pulse, tone: "heart", title: "Health data", text: "Steps, sleep, heart rate and more from your tracker. You choose each kind.", value: health.read().clone(), onclick: move |()| app.open(Screen::Connect) }
                    }
                    p { class: "fine", "Touch one that is off and the phone asks you. To take one back, touch it and switch it off in the settings of the phone. If the phone no longer asks, they are there too. "
                        button { class: "text-button", style: "min-height:0;padding:0", onclick: |_| system::act("app-settings"), "Open them" } }
                }
            }
            div {
                div { class: "section-head sub", h2 { "What may use the internet" } }
                div { class: "rows",
                    Row { icon: Icon::Map, title: "Maps", text: "The server of the maps sees which area you look at.", value: if atlas.online() { "On" } else { "Off" }, onclick: move |()| app.open(Screen::Map(maps::Page::Settings)) }
                    weather::Setting {}
                    weather::DaySetting {}
                    Switch { title: "Look up barcodes", text: lookup::WHAT_IS_SENT, on: lookup_on, onchange: move |on| daily.set(|s| s.lookup.on = on) }
                    Row { icon: Icon::Speech, title: "Ask a language model", text: if chat.is_empty() { "At an address that you enter. You see what is sent.".to_string() } else { say!("At {chat}") }, value: if chat.is_empty() { "Off" } else { "On" }, onclick: move |()| app.open(Screen::Daily(daily::Page::Chat)) }
                    Row { icon: Icon::Link, title: "Other assistants", text: "A program on this device can ask for values that you tick.", value: if open { "Open" } else { "Closed" }, onclick: move |()| app.open(Screen::Daily(daily::Page::Open)) }
                    Row { icon: Icon::People, title: "Friends and clubs", text: "A server that you choose gets only what you share.", value: if friends.is_in() { "On" } else { "Off" }, onclick: move |()| app.open(Screen::Friends(friends::Page::Home)) }
                    Row { icon: Icon::Voice, title: "Voices", text: "Loaded once when you ask for them. Nothing about you is sent.", onclick: move |()| app.open(Screen::Voices) }
                }
                if !system::IS_PHONE {
                    p { class: "fine", "A computer has no position and no steps to ask for. Bluetooth is used only while you look for a sensor or record with one." }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(phone: &Phone) -> Vec<&'static str> {
        of_phone(phone).iter().map(|p| p.name).collect()
    }

    #[test]
    fn only_what_the_phone_has_and_asks_for() {
        let mut phone = Phone { android: 34, gps: true, steps: true, bluetooth: true, ..Phone::default() };
        assert_eq!(names(&phone), ["Position", "Physical activity", "Notifications", "Devices nearby"]);
        phone.steps = false;
        phone.android = 30;
        assert_eq!(names(&phone), ["Position"]);
        assert!(names(&Phone::default()).is_empty());
        assert_eq!(names(&Phone { movement: true, microphone: true, ..Phone::default() }), ["Microphone"]);
    }
}
