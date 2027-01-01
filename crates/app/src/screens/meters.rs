// SPDX-License-Identifier: Apache-2.0
//! Results straight from a scale, a cuff, a glucose meter, an oximeter or a thermometer.

use crate::{
    model::{day_name, App},
    screens::daily::{
        data::Daily,
        diary::{glucose_text, weight_text},
        known::Known,
    },
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Row},
    },
};
use chrono::{Local, NaiveDateTime, TimeZone as _};
use dioxus::prelude::*;
use paceborne_device::{Measure, Measured, Reading};
use paceborne_diary::{
    body::Weighing,
    glucose::{self, Glucose},
    pressure::{self, Pressure},
    record::Vital,
    Item,
};
use paceborne_health::Kind;
use paceborne_store::profile::Sensor;
use paceborne_words::{rsx, say};
use serde_json::json;

/// `Today 08:15`.
fn moment(at: NaiveDateTime) -> String {
    say!("{} {}", day_name(at.date()), at.format("%H:%M"))
}

/// Something came from a device.
pub fn take(app: App, sent: &system::Sent) {
    let device = app.profile.peek().meters.iter().find(|m| m.address == sent.address).map(|m| m.name.clone());
    let Some(device) = device else { return };
    let mut measured = app.measured;
    for reading in paceborne_device::Sensor::default().value(sent.number, &sent.bytes) {
        if let Reading::Measured(m) = reading {
            measured.write().add(&device, m, Local::now().naive_local());
        }
    }
}

fn item(value: Measure) -> Option<Item> {
    Some(match value {
        Measure::Weight { kg, fat } => Item::Weight(Weighing {
            kg: (kg * 100.0).round() / 100.0,
            fat: fat.filter(|f| Kind::BodyFat.is_possible(*f)),
        }),
        Measure::Fat(_) => return None,
        Measure::Pressure { upper, lower, pulse } => {
            Item::Pressure(Pressure { upper, lower, pulse: pulse.map(|p| p.clamp(0.0, 400.0).round() as u16) })
        }
        Measure::Glucose(mmol) => {
            Item::Glucose(Glucose { mmol: (mmol * 100.0).round() / 100.0, moment: glucose::Moment::default() })
        }
        Measure::Oxygen { share, .. } => Item::Vital(Vital { vital: Kind::Oxygen, value: share }),
        Measure::Temperature(c) => {
            Item::Vital(Vital { vital: Kind::BodyTemperature, value: (c * 10.0).round() / 10.0 })
        }
    })
}

fn care(value: Measure) -> Option<&'static str> {
    match item(value)? {
        Item::Pressure(p) => pressure::urgent(&p),
        Item::Glucose(g) => glucose::urgent(g.mmol),
        _ => None,
    }
}

/// A weight this far from the last one of the user may be that of somebody else on the same scale.
fn is_far(kg: f64, own: f64) -> bool {
    (kg - own).abs() > (own * 0.05).max(4.0)
}

fn millis(at: NaiveDateTime) -> i64 {
    Local.from_local_datetime(&at).earliest().map_or_else(|| at.and_utc().timestamp_millis(), |t| t.timestamp_millis())
}

fn is_meter(services: &[u16]) -> bool {
    services.iter().any(|s| paceborne_device::METERS.iter().any(|m| m.0 == *s))
}

pub fn listen(devices: &[Sensor]) {
    system::ask(json!({ "do": "meters", "devices": devices }));
}

fn own_weight(k: &Known) -> Option<f64> {
    k.numbers(Kind::Weight).last_key_value().map(|w| *w.1)
}

#[component]
pub fn MetersPage() -> Element {
    let mut app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut searching = use_signal(|| false);
    let phone = app.phone.read().clone();
    let mine = app.profile.read().meters.clone();
    let scales = app.profile.read().scales(daily.settings.read().mg);
    let new = |f: &&system::Found| is_meter(&f.services) && !mine.iter().any(|m| m.address == f.address);
    let found: Vec<_> = app.found.read().iter().filter(new).cloned().collect();
    // Android up to 11 finds Bluetooth devices only for apps that may know the position.
    let needed: &'static [&'static str] =
        if phone.android >= 31 { &[system::SCAN, system::CONNECT] } else { &[system::LOCATION] };
    let may = needed.iter().all(|p| system::has(p));
    let mut search = move || {
        app.found.set(Vec::new());
        searching.set(true);
        system::ask(json!({ "do": "scan", "on": true }));
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            system::ask(json!({ "do": "scan", "on": false }));
            searching.set(false);
        });
    };
    use_effect(move || {
        // The search begins as soon as the system has said yes.
        if app.asked.read().granted.iter().any(|g| needed.contains(&g.as_str())) {
            app.asked.set(system::Asked::default());
            listen(&app.profile.peek().meters);
            search();
        }
    });
    // After the page before this one is gone, for it may have listened too.
    use_effect(move || {
        app.linked.set(Vec::new());
        listen(&app.profile.peek().meters);
    });
    use_drop(move || {
        system::ask(json!({ "do": "scan", "on": false }));
        listen(&[]);
        app.measured.set(paceborne_device::Results::default());
    });
    // The scale of the made-up person has just weighed two people.
    use_effect(move || {
        if !*app.sample.read() || !app.measured.peek().rows.is_empty() {
            return;
        }
        let Some(own) = daily.known.read().as_ref().and_then(|k| own_weight(k)) else { return };
        let now = Local::now().naive_local();
        for (kg, minutes) in [(own - 13.6, 3), (own + 0.3, 1)] {
            let value = Measure::Weight { kg, fat: None };
            let at = Some(now - chrono::TimeDelta::minutes(minutes));
            app.measured.write().add("the made-up scale", Measured { value, at, live: false }, now);
        }
    });
    let own = daily.known.read().as_ref().and_then(|k| own_weight(k));
    let mut others = use_signal(Vec::<i64>::new);
    let is_other = |item: &Item| matches!((item, own), (Item::Weight(w), Some(own)) if is_far(w.kg, own));
    let results = app.measured.read().rows.clone();
    let rows: Vec<_> = results
        .into_iter()
        .filter_map(|r| {
            let item = item(r.value)?;
            let ms = millis(r.at);
            let saved = daily.diary.read().entries.iter().any(|e| (e.at_ms - ms).abs() < 1000 && e.item == item);
            Some((r, item, ms, saved))
        })
        .filter(|r| !others.read().contains(&r.2))
        .collect();
    let open: Vec<_> = rows
        .iter()
        .filter(|r| !r.3 && !r.0.live && !is_other(&r.1))
        .map(|r| (r.0.device.clone(), r.1.clone(), r.2))
        .collect();
    let save = move |list: &[(String, Item, i64)]| {
        for (device, item, ms) in list {
            if !daily.add(item.clone(), *ms, &say!("From {device}")) {
                return;
            }
        }
    };
    let alarm = rows.iter().filter(|r| !r.0.live).find_map(|r| care(r.0.value));
    rsx! {
        Head { title: "Measure with a device" }
        if let Some(text) = alarm { p { class: "care", role: "alert", Glyph { icon: Icon::Alert, size: 20 } "{text}" } }
        if !mine.is_empty() {
            div { class: "rows",
                for m in mine {
                    div { key: "{m.address}", class: "row",
                        span { class: "badge heart", Glyph { icon: Icon::Bluetooth, size: 22 } }
                        span { class: "row-text", b { "{m.name}" }
                            span { role: "status", if app.linked.read().contains(&m.address) { "Connected" } else { "Waiting for it. Take the measurement now." } }
                        }
                        button { class: "text-button", "aria-label": "Remove {m.name}",
                            onclick: { let address = m.address.clone(); move |_| {
                                app.set(|p| p.meters.retain(|x| x.address != address));
                                listen(&app.profile.peek().meters);
                            } },
                            "Remove"
                        }
                    }
                }
            }
        }
        if !rows.is_empty() {
            section { class: "card",
                h2 { "What it sent" }
                p { class: "muted", "Nothing is kept until you save it. A scale may also send the result of somebody else." }
                div { class: "rows",
                    for (i, (r, item, ms, saved)) in rows.into_iter().enumerate() {
                        div { key: "{i}-{ms}", class: "row",
                            span { class: "row-text",
                                b { "{text(r.value, scales)}" }
                                span {
                                    if r.live { "Now, from {r.device}" }
                                    else if r.on_arrival { "{moment(r.at)}, when it arrived: the clock of {r.device} is not set" }
                                    else { "{moment(r.at)}, from {r.device}" }
                                }
                                if let (true, false, Some(own)) = (is_other(&item), saved, own) {
                                    span { "You weighed {weight_text(own, scales)} last. Was it you?" }
                                }
                            }
                            if saved { span { class: "muted", "Saved" } }
                            else {
                                if matches!(item, Item::Weight(_)) && !r.live { button { class: "chip plain", onclick: move |_| others.write().push(ms), "Not me" } }
                                button { class: "chip plain", onclick: move |_| save(&[(r.device.clone(), item.clone(), ms)]), "Save" }
                            }
                        }
                    }
                }
                if open.len() > 1 {
                    button { class: "button full", onclick: move |_| save(&open), "Save all {open.len()}" }
                }
            }
        }
        section { class: "card",
            h2 { "Add one" }
            p { class: "muted", "Scales, blood-pressure cuffs, glucose meters, oximeters and thermometers that use the standard Bluetooth services. Many show up only for a moment after a measurement, so measure while the search runs." }
            if !phone.bluetooth {
                p { "This device has no Bluetooth." }
            } else if !phone.bluetooth_on {
                button { class: "button full", onclick: |_| system::act("bluetooth-settings"), "Switch Bluetooth on" }
            } else {
                button { class: "button full", disabled: *searching.read(), onclick: move |_| if may { search() } else { system::request(needed) },
                    if *searching.read() { "Searching" } else { "Search" }
                }
            }
            p { class: "fine", "Devices with a way of talking of their own do not show up here. If their app shares with the health data of your phone, the results come from there." }
        }
        if !found.is_empty() {
            div { class: "rows",
                for f in found {
                    Row { key: "{f.address}", icon: Icon::Bluetooth, title: if f.name.is_empty() { "Device without a name".to_string() } else { f.name.clone() }, text: super::sensors::services(&f.services), value: "Add",
                        onclick: move |()| {
                            let name = if f.name.is_empty() { "the device".to_string() } else { f.name.clone() };
                            let meter = Sensor { address: f.address.clone(), name, services: f.services.clone() };
                            app.set(|p| p.meters.push(meter));
                            listen(&app.profile.peek().meters);
                        }
                    }
                }
            }
        } else if *searching.read() {
            p { class: "muted", role: "status", if app.profile.read().meters.is_empty() { "Nothing found yet. Step on the scale, or take the measurement." } else { "Nothing else found yet." } }
        }
    }
}

fn text(value: Measure, scales: paceborne_core::units::Scales) -> String {
    let with = |name: &str, pulse: Option<f64>| match pulse {
        Some(p) => say!("{name}, pulse {p:.0}"),
        None => name.to_string(),
    };
    match value {
        Measure::Weight { kg, fat: Some(fat) } => say!("{}, {fat:.1} % body fat", weight_text(kg, scales)),
        Measure::Weight { kg, fat: None } => weight_text(kg, scales),
        Measure::Fat(fat) => say!("{fat:.1} % body fat"),
        Measure::Pressure { upper, lower, pulse } => with(&format!("{upper:.0}/{lower:.0} mmHg"), pulse),
        Measure::Glucose(mmol) => glucose_text(mmol, scales.mg),
        Measure::Oxygen { share, pulse } => with(&say!("{share:.0} % oxygen"), pulse),
        Measure::Temperature(c) => format!("{:.1} {}", scales.warmth(c), scales.warmth_unit()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_become_entries_that_pass_the_check() {
        let all = [
            Measure::Weight { kg: 70.503, fat: Some(0.5) },
            Measure::Pressure { upper: 128.0, lower: 82.0, pulse: Some(61.0) },
            Measure::Glucose(5.6),
            Measure::Oxygen { share: 97.0, pulse: None },
            Measure::Temperature(36.7),
        ];
        for value in all {
            let entry = paceborne_diary::Entry {
                id: "x".into(),
                at_ms: 1_770_000_000_000,
                offset_min: 0,
                note: String::new(),
                item: item(value).unwrap(),
            };
            assert_eq!(entry.check(), Ok(()), "{value:?}");
        }
        // A share of fat that cannot be is left out, the weight stays.
        assert_eq!(item(all[0]), Some(Item::Weight(Weighing { kg: 70.5, fat: None })));
        assert!(!is_far(72.5, 70.0) && is_far(75.0, 70.0) && is_far(56.0, 70.0) && !is_far(105.0, 110.0));
        assert!(is_meter(&[0x180F, 0x181D]) && !is_meter(&[0x180D]));
    }
}
