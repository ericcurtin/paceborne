// SPDX-License-Identifier: Apache-2.0
use crate::{
    model::{App, Screen},
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Row},
    },
};
use dioxus::prelude::*;
use paceborne_store::profile::Sensor;
use paceborne_words::rsx;
use serde_json::json;

pub fn services(all: &[u16]) -> String {
    let names: Vec<&str> = all.iter().filter_map(|s| paceborne_device::service_name(*s)).collect();
    if names.is_empty() {
        "Bluetooth sensor".into()
    } else {
        names.join(", ")
    }
}

#[component]
pub fn SensorsPage() -> Element {
    let mut app = use_context::<App>();
    let mut searching = use_signal(|| false);
    let phone = app.phone.read().clone();
    let mine = app.profile.read().sensors.clone();
    let found: Vec<_> = app
        .found
        .read()
        .iter()
        .filter(|f| {
            f.services.iter().any(|s| paceborne_device::SERVICES.iter().any(|k| k.0 == *s))
                && !mine.iter().any(|m| m.address == f.address)
        })
        .cloned()
        .collect();
    let allowed = phone.android < 31 || (system::has(system::SCAN) && system::has(system::CONNECT));
    let mut search = move || {
        app.found.set(Vec::new());
        searching.set(true);
        system::ask(json!({ "do": "scan", "on": true }));
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            system::ask(json!({ "do": "scan", "on": false }));
            searching.set(false);
        });
    };
    use_effect(move || {
        // The search begins as soon as Android has said yes.
        if app.asked.read().granted.iter().any(|g| g == system::SCAN) {
            app.asked.set(system::Asked::default());
            search();
        }
    });
    use_drop(move || {
        system::ask(json!({ "do": "scan", "on": false }));
    });
    // Android up to 11 finds Bluetooth devices only for apps that may know the position.
    let needed: &'static [&'static str] =
        if phone.android >= 31 { &[system::SCAN, system::CONNECT] } else { &[system::LOCATION] };
    let may = if phone.android >= 31 { allowed } else { system::has(system::LOCATION) };
    rsx! {
        Head { title: "Sensors" }
        if !mine.is_empty() {
            div { class: "rows",
                for s in mine {
                    div { key: "{s.address}", class: "row",
                        span { class: "badge heart", Glyph { icon: Icon::Bluetooth, size: 22 } }
                        span { class: "row-text", b { "{s.name}" } span { "{services(&s.services)}. Connects when you start." } }
                        button { class: "text-button", onclick: { let address = s.address.clone(); move |_| app.set(|p| p.sensors.retain(|x| x.address != address)) }, "Remove" }
                    }
                }
            }
        }
        section { class: "card",
            h2 { "Add one" }
            p { class: "muted", "Heart-rate straps and arm bands, foot pods, bike sensors, power meters, treadmills and trainers that use the standard Bluetooth services." }
            if !phone.bluetooth {
                p { "This phone has no Bluetooth." }
            } else if !phone.bluetooth_on {
                button { class: "button full", onclick: |_| system::act("bluetooth-settings"), "Switch Bluetooth on" }
            } else {
                button { class: "button full", disabled: *searching.read(), onclick: move |_| if may { search() } else { system::request(needed) },
                    if *searching.read() { "Searching" } else { "Search" }
                }
            }
        }
        if !found.is_empty() {
            div { class: "rows",
                for f in found {
                    Row { key: "{f.address}", icon: Icon::Bluetooth, title: if f.name.is_empty() { "Sensor without a name".to_string() } else { f.name.clone() }, text: services(&f.services), value: "Add",
                        onclick: move |()| {
                            let name = if f.name.is_empty() { "Sensor".to_string() } else { f.name.clone() };
                            let sensor = Sensor { address: f.address.clone(), name, services: f.services.clone() };
                            app.set(|p| p.sensors.push(sensor));
                        }
                    }
                }
            }
        } else if *searching.read() {
            p { class: "muted", role: "status",
                if app.profile.read().sensors.is_empty() { "Nothing found yet. Put the strap on, or start the broadcast on your watch." } else { "Nothing else found yet." }
            }
        }
        Broadcast {}
    }
}

/// How a wrist tracker becomes a heart-rate sensor.
#[component]
pub fn Broadcast(#[props(default)] elsewhere: bool) -> Element {
    let app = use_context::<App>();
    rsx! {
        section { class: "card",
            h2 { "Wrist trackers and watches" }
            p { class: "muted", "Many watches and bands can send your pulse like a chest strap. The words differ a little between makers:" }
            ol { class: "steps",
                li { div { "On the tracker, look in the quick settings or among the exercises for the " b { "heart-rate broadcast" } " and switch it on." } }
                li { div { if elsewhere { "Open the page Sensors, touch " } else { "Here, touch " } b { "Search" } " and add the tracker." } }
                li { div { "When the tracker asks, allow it to share, and start." } }
                li { div { "Some then say \"Go on with the equipment\" or \"Continue on the other device\". That is right: leave this page of the tracker open. Paceborne is the equipment, so go on here with " b { "Search" } "." } }
            }
            p { class: "fine", "Many trackers connect to one app at a time. If it does not show up here, close other apps that may hold it. Broadcasting uses more of its battery." }
            if elsewhere { button { class: "button second full", onclick: move |_| app.open(Screen::Sensors), "Sensors" } }
        }
    }
}
