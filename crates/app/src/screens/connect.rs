// SPDX-License-Identifier: Apache-2.0
//! Health Connect: the store on the phone that trackers write to.

use super::{
    fresh::{look, Shared},
    sensors::Broadcast,
};
use crate::{
    model::{App, Screen},
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Row, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_words::{rsx, say};
use serde_json::json;

const PREFIX: &str = "android.permission.health.";

const READ: [&str; 28] = [
    "READ_STEPS",
    "READ_DISTANCE",
    "READ_FLOORS_CLIMBED",
    "READ_ELEVATION_GAINED",
    "READ_TOTAL_CALORIES_BURNED",
    "READ_ACTIVE_CALORIES_BURNED",
    "READ_EXERCISE",
    "READ_EXERCISE_ROUTES",
    "READ_VO2_MAX",
    "READ_HEART_RATE",
    "READ_RESTING_HEART_RATE",
    "READ_HEART_RATE_VARIABILITY",
    "READ_RESPIRATORY_RATE",
    "READ_OXYGEN_SATURATION",
    "READ_SKIN_TEMPERATURE",
    "READ_BODY_TEMPERATURE",
    "READ_SLEEP",
    "READ_WEIGHT",
    "READ_BODY_FAT",
    "READ_BLOOD_PRESSURE",
    "READ_BLOOD_GLUCOSE",
    "READ_HYDRATION",
    "READ_NUTRITION",
    "READ_MINDFULNESS",
    "READ_MENSTRUATION",
    "READ_INTERMENSTRUAL_BLEEDING",
    "READ_CERVICAL_MUCUS",
    "READ_OVULATION_TEST",
];
const MORE: [&str; 2] = ["READ_HEALTH_DATA_HISTORY", "READ_HEALTH_DATA_IN_BACKGROUND"];
const WRITE: [&str; 4] = ["WRITE_EXERCISE", "WRITE_EXERCISE_ROUTE", "WRITE_DISTANCE", "WRITE_WEIGHT"];
const GIVEN: &str = "Recordings with time, distance and route, and your weight, from now on and for your other apps. What you delete here stays there.";

const RECORDS: [&str; 7] = [
    "READ_MEDICAL_DATA_ALLERGIES_INTOLERANCES",
    "READ_MEDICAL_DATA_CONDITIONS",
    "READ_MEDICAL_DATA_LABORATORY_RESULTS",
    "READ_MEDICAL_DATA_MEDICATIONS",
    "READ_MEDICAL_DATA_PROCEDURES",
    "READ_MEDICAL_DATA_VACCINES",
    "READ_MEDICAL_DATA_VISITS",
];

/// When HealthKit was read last, in the store.
pub const LAST: &str = "healthkit-read";

fn full(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| format!("{PREFIX}{n}")).collect()
}

fn granted(names: &[&str]) -> usize {
    let answer = system::ask(json!({ "do": "permissions", "names": full(names) }));
    answer.as_object().map_or(0, |all| all.values().filter(|v| v.as_bool() == Some(true)).count())
}

fn ask_for(names: &[&str]) {
    system::ask(json!({ "do": "request", "names": full(names) }));
}

/// How much of the health data may be read, in words. An iPhone does not tell.
pub fn kinds_allowed() -> String {
    if !system::IS_ANDROID {
        return String::new();
    }
    match granted(&READ) {
        0 => "Off".into(),
        some => say!("{some} of {}", READ.len()),
    }
}

/// Whether the health store may be asked at all.
pub fn may_read(app: App) -> bool {
    (system::IS_IPHONE && last(app).is_some()) || (system::IS_ANDROID && granted(&READ) > 0)
}

/// At a start and when somebody comes back.
pub fn refresh(app: App) {
    look(app, false);
    plan(app);
}

/// Before version 10 Android did not ask.
fn may_count(app: App) -> bool {
    app.phone.peek().android < 29 || system::has(system::STEPS)
}

/// Whether the step sensor of the phone is read all day.
fn counts(app: App) -> bool {
    app.phone.peek().steps && app.profile.peek().count_steps && may_count(app)
}

/// Takes in the step counter of the phone.
pub fn count(app: App) {
    if system::IS_ANDROID && !*app.sample.peek() {
        system::ask(json!({ "do": "steps", "on": counts(app) }));
    }
}

/// What is read while the app is closed.
fn plan(app: App) {
    if system::IS_ANDROID && !*app.sample.peek() {
        count(app);
        system::ask(json!({ "do": "background", "health": app.profile.peek().health_daily, "steps": counts(app) }));
    }
}

/// The steps of the whole day, without a tracker.
#[component]
fn OwnSteps() -> Element {
    let app = use_context::<App>();
    if !app.phone.read().steps {
        return rsx! {};
    }
    let on = use_memo(move || {
        let _ = (app.asked.read(), app.awake.read(), app.profile.read(), app.phone.read());
        counts(app)
    });
    rsx! {
        div { class: "rows",
            Switch { title: "Count steps with this phone", text: "All day, with its step sensor and hardly any battery. A tracker that saw the same walk goes first.", on: on(), onchange: move |on: bool| {
                app.set(|p| p.count_steps = on);
                if on && !may_count(app) { system::request(&[system::STEPS]) } else { plan(app) }
            } }
        }
    }
}

fn last(app: App) -> Option<i64> {
    app.store().borrow().get::<i64>(LAST).ok().filter(|ms| *ms > 0)
}

/// An iPhone keeps the choice to itself, so the page tells what was read and not what may be read.
#[component]
fn OnIPhone() -> Element {
    let mut app = use_context::<App>();
    let ready = use_hook(|| system::ask(json!({ "do": "health-state" }))["state"] == "ready");
    let reading = *app.reading.read();
    let last = last(app).map(crate::model::ago);
    rsx! {
        Head { title: "Trackers and watches" }
        section { class: "card",
            div { class: "hero",
                span { class: "badge heart", Glyph { icon: Icon::Pulse, size: 22 } }
                div { h2 { "Health data of the iPhone" }
                    p { class: "muted", if reading { "Reading" } else if let Some(ago) = last.as_ref() { "Read {ago}" } else { "Not connected" } }
                }
            }
            if ready {
                p { class: "muted", "The iPhone keeps the values of your watch, tracker, ring or scale in one place. Paceborne copies them from there: steps, heart rate, sleep, workouts and more. Nothing leaves the phone." }
                button { class: "button lamp full", disabled: reading, onclick: move |_| { app.reading.set(true); system::act("health-ask"); },
                    if reading { "Reading" } else if last.is_some() { "Read now" } else { "Choose what Paceborne may read" }
                }
                p { class: "fine", "The iPhone does not tell Paceborne what you allowed. When a value is missing here, look in its settings under Privacy, Health. It gives the variability of the heart rate by another formula (SDNN) than most trackers (RMSSD), so compare it only with itself. Routes of workouts are not read." }
            } else {
                p { class: "muted", "This device has no store for health data. You can write values down by hand, or bring files in." }
            }
        }
        if ready {
            div { class: "rows",
                Switch { title: "Write my recordings to Health", text: GIVEN, on: app.profile.read().health_write, onchange: move |on: bool| {
                    if on {
                        crate::given::begin(app);
                        system::act("health-ask-write");
                    }
                    app.set(|p| p.health_write = on);
                } }
            }
        }
        Broadcast { elsewhere: true }
    }
}

/// Whether Health Connect of this phone can hold the records of a clinic.
pub fn has_records() -> bool {
    system::IS_ANDROID && system::ask(json!({ "do": "health-state" }))["records"] == true
}

/// Records that the app of a clinic wrote to Health Connect. They come like a chosen file.
#[component]
pub fn FromClinics() -> Element {
    let app = use_context::<App>();
    let there = use_hook(has_records);
    let mut waits = use_signal(|| false);
    use_effect(move || {
        let _ = app.asked.read();
        if *waits.peek() {
            waits.set(false);
            if granted(&RECORDS) > 0 {
                system::act("health-records");
            } else {
                app.warn("Health Connect did not allow reading the records.");
            }
        }
    });
    if !there {
        return rsx! {};
    }
    let read = move |()| {
        if granted(&RECORDS) > 0 {
            system::act("health-records");
        } else {
            waits.set(true);
            ask_for(&RECORDS);
        }
    };
    rsx! {
        div { class: "rows", Row { icon: Icon::Download, title: "From Health Connect", text: "Records that the app of your clinic put there. You see them before anything is kept", onclick: read } }
    }
}

#[component]
pub fn Connect() -> Element {
    if system::IS_IPHONE {
        return rsx! { OnIPhone {} };
    }
    rsx! { OnAndroid {} }
}

#[component]
fn OnAndroid() -> Element {
    let app = use_context::<App>();
    let ready = use_hook(|| system::ask(json!({ "do": "health-state" }))["state"] == "ready");
    let mut may = use_signal(|| granted(&READ));
    let mut more = use_signal(|| MORE.map(|m| granted(&[m]) == 1));
    let mut writes = use_signal(|| granted(&WRITE) > 0);
    use_effect(move || {
        let _ = app.asked.read();
        let before = *may.peek();
        may.set(granted(&READ));
        more.set(MORE.map(|m| granted(&[m]) == 1));
        writes.set(granted(&WRITE) > 0);
        if *may.peek() > before {
            refresh(app);
        }
        plan(app);
    });
    let reading = *app.reading.read();
    let daily = app.profile.read().health_daily && more.read()[1];
    let write_on = app.profile.read().health_write && *writes.read();
    if !system::IS_PHONE {
        return rsx! {
            Head { title: "Trackers and watches" }
            section { class: "card",
                h2 { "From a file" }
                p { class: "muted", "A computer has no health store to read from. Bring in a file from your watch, your tracker or another app instead." }
                button { class: "button lamp full", onclick: move |_| app.open(Screen::Data), "Bring files in" }
            }
            Broadcast { elsewhere: true }
        };
    }
    if !ready {
        return rsx! {
            Head { title: "Trackers and watches" }
            section { class: "card",
                h2 { "This phone has no Health Connect" }
                p { class: "muted", "Paceborne reads trackers through Health Connect, which is part of Android from version 14 on. Heart-rate sensors work here all the same." }
            }
            OwnSteps {}
            Broadcast { elsewhere: true }
        };
    }
    rsx! {
        Head { title: "Trackers and watches" }
        section { class: "card",
            div { class: "hero",
                span { class: "badge heart", Glyph { icon: Icon::Pulse, size: 22 } }
                div { h2 { "Health Connect" }
                    p { class: "muted", if *may.read() == 0 { "Not connected" } else if reading { "Reading" } else { "Connected: {may} of {READ.len()} kinds of data" } }
                }
            }
            p { class: "muted", "Android keeps the values of your tracker, watch, ring or scale in one place on the phone. Paceborne copies them from there. Nothing leaves the phone." }
            if *may.read() == 0 {
                button { class: "button lamp full", onclick: |_| ask_for(&READ), "Choose what Paceborne may read" }
                p { class: "fine", "If nothing happens when you touch it, Android has stopped asking. " button { class: "text-button", style: "min-height:0;padding:0", onclick: |_| system::act("health-settings"), "Open its settings" } }
            } else {
                div { class: "actions",
                    button { class: "button small", disabled: reading, onclick: move |_| look(app, true), if reading { "Reading" } else { "Read now" } }
                    button { class: "button small second", onclick: |_| system::act("health-settings"), "Permissions" }
                }
            }
        }
        if *may.read() > 0 {
            div { class: "rows",
                Switch { title: "Keep up in the background", text: "Every quarter of an hour, also when the app is closed", on: daily, onchange: move |on: bool| {
                    if on && !more.peek()[1] { ask_for(&MORE[1..]); }
                    app.set(|p| p.health_daily = on);
                    plan(app);
                } }
                if !more.read()[0] {
                    Row { icon: Icon::Clock, title: "Read older data too", text: "Without this, Android gives only the last 30 days.", onclick: |()| ask_for(&MORE[..1]) }
                }
                Switch { title: "Write my recordings to Health Connect", text: GIVEN, on: write_on, onchange: move |on: bool| {
                    if on {
                        crate::given::begin(app);
                        if granted(&WRITE) < WRITE.len() { ask_for(&WRITE); }
                    }
                    app.set(|p| p.health_write = on);
                } }
            }
        }
        OwnSteps {}
        MakerApp {}
        Broadcast { elsewhere: true }
    }
}

/// The steps for a tracker, watch, ring or scale, whose own app has to pass the data on.
#[component]
fn MakerApp() -> Element {
    let app = use_context::<App>();
    let apps = use_memo(move || {
        // Looked up again when somebody comes back from another app.
        let _ = app.awake.read();
        system::health_apps()
    });
    rsx! {
        Shared { others: !apps.read().is_empty() }
        section { class: "card",
            h2 { "The app of your tracker" }
            p { class: "muted", "The app of the maker stays installed: it sets the tracker up, updates it and fetches its data. It passes them on when you allow it once:" }
            ol { class: "steps",
                li { div { "Open the app of the maker and look in its settings or its profile for " b { "Health Connect" } ", connections or partner apps." } }
                li { div { "Switch the connection on for this phone." } }
                li { div { "Allow all, and also the access in the background." } }
                li { div { "Come back here and choose what Paceborne may read." } }
            }
            p { class: "fine", "New values often take a quarter of an hour. To have them sooner, open the app of the maker and let it fetch them. Many of these apps do not pass on blood oxygen, zone minutes, ECG and stress, so these can be missing here. Not every tracker counts floors." }
        }
        if !apps.read().is_empty() {
            div { class: "rows",
                for a in apps.read().iter().cloned() {
                    Row { key: "{a.package}", icon: Icon::Link, title: "Open {a.name}", text: "May write to Health Connect",
                        onclick: move |()| { system::ask(json!({ "do": "open-app", "package": a.package.clone() })); }
                    }
                }
            }
        } else {
            p { class: "fine", "No other app on this phone can write to Health Connect yet. Install the app of your tracker first." }
        }
    }
}

/// Shown when Android's own health settings ask what the data is for.
#[component]
pub fn Privacy() -> Element {
    rsx! {
        Head { title: "Your health data" }
        section { class: "card prose",
            p { b { "What Paceborne reads. " } "Only the kinds of data that you allow: for example steps, sleep and heart rate." }
            p { b { "What it does with them. " } "It shows them to you, joins several sources without counting twice, and compares them with your own earlier values." }
            p { b { "Where they are. " } "In the app's own folder on this phone. They are not sent anywhere. There is no account, no advertising and no statistics about you." }
            p { b { "How to stop it. " } "Take the permission away in Android's Health Connect settings. When you uninstall Paceborne, its copy is deleted." }
        }
    }
}
