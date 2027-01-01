// SPDX-License-Identifier: Apache-2.0
use crate::{
    app::Turn,
    model::{App, Screen},
    run, system,
    ui::{
        icons::Icon,
        parts::{Head, Row, Segments, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::Units;
use paceborne_session::{Coach, Every};
use paceborne_store::profile::{OtherSound, Sex, Theme};
use paceborne_story::chase::HowMany;
use paceborne_words::{meant, rsx, say, Lang};

/// The voices for the cues. The deeper and the brighter one are made from the recording.
const COACHES: [(Coach, &str); 4] = [
    (Coach::Recorded, "As recorded"),
    (Coach::Deeper, "Deeper"),
    (Coach::Brighter, "Brighter"),
    (Coach::Phone, "The phone's own"),
];

/// Birth year, height, weight and sex. Every one can stay empty.
#[component]
pub fn BodyFields() -> Element {
    let app = use_context::<App>();
    let p = app.profile.read();
    let scales = p.scales(false);
    let imperial = scales.weight == Units::Imperial;
    let height =
        p.height_cm.map_or(String::new(), |h| if imperial { format!("{:.1}", h / 2.54) } else { format!("{h}") });
    let weight =
        p.weight_kg.map_or(String::new(), |w| if imperial { format!("{:.0}", w * 2.204_623) } else { format!("{w}") });
    let number = |text: String, from: f32, to: f32| {
        text.trim().replace(',', ".").parse::<f32>().ok().filter(|v| (from..=to).contains(v))
    };
    rsx! {
        div { class: "form",
            Segments { label: "Distance", options: vec!["Kilometres".into(), "Miles".into()], chosen: usize::from(p.units == Units::Imperial),
                onchange: move |i| app.set(|p| p.units = [Units::Metric, Units::Imperial][i]) }
            div { class: "pair",
                Segments { label: "Weight and body measures", options: vec!["kg, cm".into(), "lb, in".into()], chosen: usize::from(imperial),
                    onchange: move |i| app.set(|p| p.weight_units = Some([Units::Metric, Units::Imperial][i])) }
                Segments { label: "Temperature", options: vec!["°C".into(), "°F".into()], chosen: usize::from(scales.warmth == Units::Imperial),
                    onchange: move |i| app.set(|p| p.warmth_units = Some([Units::Metric, Units::Imperial][i])) }
            }
            label { class: "field", span { "Name" }
                input { value: "{p.name}", maxlength: "40", autocomplete: "off", onchange: move |e| app.set(|p| p.name = e.value().trim().into()) }
            }
            div { class: "pair",
                label { class: "field", span { "Year of birth" }
                    input { r#type: "text", inputmode: "numeric", value: p.birth_year.map_or(String::new(), |y| y.to_string()),
                        onchange: move |e| app.set(|p| p.birth_year = e.value().trim().parse().ok().filter(|y| (1900..=crate::model::year() - 5).contains(y))) }
                }
                label { class: "field", span { if imperial { "Height in inches" } else { "Height in cm" } }
                    input { r#type: "text", inputmode: "decimal", value: "{height}",
                        onchange: move |e| app.set(|p| p.height_cm = if imperial { number(e.value(), 40.0, 90.0).map(|v| v * 2.54) } else { number(e.value(), 100.0, 230.0) }) }
                }
                label { class: "field", span { if imperial { "Weight in lb" } else { "Weight in kg" } }
                    input { r#type: "text", inputmode: "decimal", value: "{weight}",
                        onchange: move |e| app.set(|p| p.weight_kg = if imperial { number(e.value(), 60.0, 600.0).map(|v| v / 2.204_623) } else { number(e.value(), 25.0, 300.0) }) }
                }
            }
            div { class: "field", span { "Sex, for the energy estimate" }
                Segments { label: "Sex", options: vec!["Woman".into(), "Man".into(), "Not said".into()],
                    chosen: match p.sex { Sex::Woman => 0, Sex::Man => 1, Sex::Unsaid => 2 },
                    onchange: move |i| app.set(|p| p.sex = [Sex::Woman, Sex::Man, Sex::Unsaid][i]) }
            }
        }
    }
}

const PACES: [(&str, Every); 5] = [
    ("Never", Every::Never),
    ("Every half", Every::Long(0.5)),
    ("Every one", Every::Long(1.0)),
    ("5 min", Every::Minutes(5.0)),
    ("10 min", Every::Minutes(10.0)),
];

const DRINKS: [(&str, Option<u16>); 5] =
    [("Never", None), ("15 min", Some(15)), ("20 min", Some(20)), ("30 min", Some(30)), ("45 min", Some(45))];

/// Changing it opens the data anew, so it waits for the end of a recording.
#[component]
fn Language() -> Element {
    let app = use_context::<App>();
    let turn = use_context::<Turn>();
    let data = use_context::<super::data::Data>();
    if Lang::READY.len() < 2 {
        return rsx! {};
    }
    let now = app.profile.read().language.clone();
    let running = run::is_on(&app.live.read()) || run::is_waiting(app);
    let device = if system::IS_PHONE { "As the phone" } else { "As the computer" };
    rsx! {
        div { class: "field", span { "Language" }
            div { class: "chips wrap",
                for (code, name) in std::iter::once(("", device)).chain(Lang::READY.iter().map(|l| (l.code(), l.name()))) {
                    button { key: "{code}", class: "chip", style: "padding-left:1rem", lang: if code.is_empty() { None } else { Some(code) },
                        "aria-pressed": "{now == code}", disabled: running || data.is_busy(),
                        onclick: move |_| turn.speak(app, code), "{name}" }
                }
            }
            if running {
                p { class: "fine", "It can be changed after the recording." }
            }
        }
    }
}

#[component]
pub fn SettingsPage() -> Element {
    let app = use_context::<App>();
    let p = app.profile.read();
    let cues = p.cues.clone();
    rsx! {
        Head { title: "Settings" }
        div { class: "columns",
            div {
                section { class: "card", h2 { "You" } BodyFields {} }
                section { class: "card",
                    h2 { "Look" }
                    Segments { label: "Theme", options: vec!["System".into(), meant("Light (colours)").into(), "Dark".into()],
                        chosen: match p.theme { Theme::System => 0, Theme::Light => 1, Theme::Dark => 2 },
                        onchange: move |i| app.set(|p| p.theme = [Theme::System, Theme::Light, Theme::Dark][i]) }
                    Language {}
                    super::symbol::Setting {}
                }
                div { class: "rows", super::maps::SettingsRow {} super::weather::Setting {} super::weather::DaySetting {} }
                div { class: "rows",
                    Row { icon: Icon::People, title: "Friends and clubs", text: "Over a server that you choose, off until then", onclick: move |()| app.open(Screen::Friends(super::friends::Page::Home)) }
                    super::people::SettingsRow {}
                    Row { icon: Icon::Share, title: "Your data", text: "Files in and out, backups, deleting", onclick: move |()| app.open(Screen::Data) }
                }
                div { class: "rows",
                    Row { icon: Icon::Lock, title: "Permissions and internet", text: "What is allowed, and why", onclick: move |()| app.open(Screen::Allowed) }
                    crate::lock::Setting {}
                    if system::IS_PHONE {
                        Switch { title: "Plain notifications", text: "Without values, names or what they are about", on: p.plain_notices, onchange: move |on| app.set(|p| p.plain_notices = on) }
                    }
                }
                div { class: "rows",
                    if system::IS_PHONE {
                        Row { icon: Icon::Pulse, tone: "heart", title: if system::IS_IPHONE { "Trackers and Apple Health" } else { "Trackers and Health Connect" }, text: "Watches, bands, rings and scales", onclick: move |()| app.open(Screen::Connect) }
                    }
                    Row { icon: Icon::Bluetooth, title: "Sensors", text: "Heart-rate straps and more, during a run", onclick: move |()| app.open(Screen::Sensors) }
                    Row { icon: Icon::Scale, title: "Scales, cuffs and meters", text: "Take a result from the device", onclick: move |()| app.open(Screen::Meters) }
                    Row { icon: Icon::Lap, title: "Values during a run", text: "Which numbers you see, and their order", onclick: move |()| app.open(Screen::Values) }
                    if system::IS_ANDROID {
                        Row { icon: Icon::Battery, tone: "lamp", title: "Keep recording", text: "Battery settings of this phone", onclick: move |()| app.open(Screen::KeepAlive) }
                    }
                }
            }
            div {
                section { class: "card",
                    h2 { "The coach's voice" }
                    div { class: "field", span { if p.units == Units::Metric { "How often it speaks: kilometres or minutes" } else { "How often it speaks: miles or minutes" } }
                        div { class: "chips wrap",
                            for (name, every) in PACES {
                                button { key: "{name}", class: "chip", style: "padding-left:1rem", "aria-pressed": "{cues.every == every}", onclick: move |_| app.set(|p| p.cues.every = every), "{name}" }
                            }
                        }
                    }
                    div { class: "field", span { "Remind you to drink" }
                        div { class: "chips wrap",
                            for (name, drink) in DRINKS {
                                button { key: "{name}", class: "chip", style: "padding-left:1rem", "aria-pressed": "{cues.drink == drink}", onclick: move |_| app.set(|p| p.cues.drink = drink), "{name}" }
                            }
                        }
                    }
                    div { class: "field", span { "Which voice" }
                        div { class: "chips wrap",
                            for (coach, name) in COACHES.into_iter().filter(|c| c.0 != Coach::Phone || system::IS_ANDROID) {
                                button { key: "{name}", class: "chip", style: "padding-left:1rem", "aria-pressed": "{cues.coach == coach}",
                                    onclick: move |_| {
                                        app.set(|p| p.cues.coach = coach);
                                        super::listen::coach(app, coach);
                                    },
                                    "{name}"
                                }
                            }
                        }
                    }
                }
                div { class: "rows",
                    Switch { title: "Distance", on: cues.distance, onchange: move |on| app.set(|p| p.cues.distance = on) }
                    Switch { title: "Time", on: cues.time, onchange: move |on| app.set(|p| p.cues.time = on) }
                    Switch { title: "Average pace", on: cues.pace, onchange: move |on| app.set(|p| p.cues.pace = on) }
                    Switch { title: "Pace of the last part", on: cues.split, onchange: move |on| app.set(|p| p.cues.split = on) }
                    Switch { title: "Heart rate", on: cues.heart, onchange: move |on| app.set(|p| p.cues.heart = on) }
                    Switch { title: "Start, pause and signals", on: cues.events, onchange: move |on| app.set(|p| p.cues.events = on) }
                }
                section { class: "card",
                    h2 { "Story" }
                    div { class: "field", span { "Your music player, while somebody speaks" }
                        Segments { label: "Music", options: vec!["Quieter".into(), "Pauses".into(), "Unchanged".into()],
                            chosen: match p.other_sound { OtherSound::Lower => 0, OtherSound::Pause => 1, OtherSound::Mix => 2 },
                            onchange: move |i| app.set(|p| p.other_sound = [OtherSound::Lower, OtherSound::Pause, OtherSound::Mix][i]) }
                    }
                    Loudness { name: "Voices of the story", value: cues.loud.story, onchange: move |v| app.set(|p| p.cues.loud.story = v) }
                    Loudness { name: "The coach", value: cues.loud.cues, onchange: move |v| app.set(|p| p.cues.loud.cues = v) }
                    Loudness { name: "Effects and music of the story", value: cues.loud.effects, onchange: move |v| app.set(|p| p.cues.loud.effects = v) }
                    p { class: "fine", "For the next recording. The buttons of the phone change everything together." }
                    div { class: "field", span { "Chases" }
                        Segments { label: "Chases", options: vec!["Off".into(), "Few".into(), "Normal".into(), "Many".into()],
                            chosen: match (p.chase.on, p.chase.many) { (false, _) => 0, (_, HowMany::Few) => 1, (_, HowMany::Normal) => 2, (_, HowMany::Many) => 3 },
                            onchange: move |i: usize| app.set(|p| {
                                p.chase.on = i > 0;
                                p.chase.many = [p.chase.many, HowMany::Few, HowMany::Normal, HowMany::Many][i];
                            }) }
                    }
                    div { class: "field", span { "In a chase, faster than before by" }
                        Segments { label: "Chase", options: vec!["5 %".into(), "10 %".into(), "15 %".into(), "25 %".into()],
                            chosen: [0.05, 0.10, 0.15, 0.25].iter().position(|t| (t - p.chase.threshold).abs() < 0.01).unwrap_or(2),
                            onchange: move |i: usize| app.set(|p| p.chase.threshold = [0.05, 0.10, 0.15, 0.25][i]) }
                    }
                }
                div { class: "rows",
                    Row { icon: Icon::Song, title: "Music for the whole run", text: "A beat at your steps, or your own files", value: super::music::name(cues.music), onclick: move |()| app.open(Screen::Music) }
                    Row { icon: Icon::Voice, title: "Voices", text: "Load the voices of more missions", onclick: move |()| app.open(Screen::Voices) }
                }
                div { class: "rows",
                    Switch { title: "A higher pulse counts too", text: "In a chase, with a heart-rate sensor", on: p.chase.heart, onchange: move |on| app.set(|p| p.chase.heart = on) }
                    Switch { title: "Quicker steps count too", text: "In a chase, for a treadmill or a room", on: p.chase.steps, onchange: move |on| app.set(|p| p.chase.steps = on) }
                    Row { icon: Icon::Alert, title: "Crossings", text: "No chase begins near them", onclick: move |()| app.open(Screen::Map(super::maps::Page::Crossings)) }
                    Switch { title: "Words on the screen", text: "Read along with what is said", on: p.captions, onchange: move |on| app.set(|p| p.captions = on) }
                }
                div { class: "rows",
                    Row { icon: Icon::Pause, title: "Pauses, laps and the screen", text: "What happens by itself while you record", onclick: move |()| app.open(Screen::Recording) }
                }
                div { class: "rows",
                    Row { icon: Icon::Info, title: "About Paceborne", value: crate::version(), onclick: move |()| app.open(Screen::About) }
                }
            }
        }
    }
}

#[component]
pub fn Loudness(name: String, value: u8, onchange: EventHandler<u8>) -> Element {
    rsx! {
        label { class: "field",
            span { "{name} " b { "{value} %" } }
            input { r#type: "range", min: "0", max: "100", step: "10", value: "{value}", "aria-label": "{name}", "aria-valuetext": "{value} %", style: "--part:{value}%",
                oninput: move |e| if let Ok(v) = e.value().parse() { onchange.call(v) } }
        }
    }
}

#[component]
pub fn About() -> Element {
    let app = use_context::<App>();
    rsx! {
        Head { title: "About", sub: say!("Version {}", crate::version()) }
        section { class: "card prose",
            p { "Paceborne is free software under the Apache licence, version 2.0. Its source is at github.com/ericcurtin/paceborne." }
            p { "It is not a medical device and gives no diagnosis. If something about your health worries you, see a doctor." }
            p { "All data stays in the app's own folder on this device. Nothing leaves it by itself. Some parts use the internet after you switch them on: maps, the weather, more voices, the search for packaged food, an assistant that you connect, and a server for friends. Each one says what it sends." }
            p { "The people, places and events of the story are invented. The voices are made by a computer. The music and effects are made by the app's own code." }
        }
        section { class: "card prose",
            h2 { "Made with" }
            p { "Dioxus, wry and tao (MIT or Apache-2.0), SQLite (public domain), rusqlite (MIT), chrono, serde and tokio (MIT or Apache-2.0), opus-decoder (MIT or Apache-2.0), Symphonia (MPL-2.0), and the smaller libraries they use." }
            button { class: "button second", onclick: move |_| app.open(Screen::Licences), "Their licences" }
        }
    }
}

/// Names and texts, gathered when the package was built.
static LICENCES: &str = include_str!(concat!(env!("OUT_DIR"), "/licences.txt"));

#[component]
pub fn Licences() -> Element {
    let mut open = use_signal(|| None::<usize>);
    let parts = LICENCES.split('\u{1e}').filter_map(|p| p.split_once('\n'));
    rsx! {
        Head { title: "Licences", sub: "Of the libraries inside Paceborne" }
        section { class: "card prose",
            if LICENCES.is_empty() {
                p { "This is a build for development. The packages for download list every library with its licence here." }
            } else {
                p { "Libraries with a choice of licences are used under the text shown here. Paceborne itself has the Apache licence 2.0." }
            }
        }
        if !LICENCES.is_empty() {
            section { class: "card licences",
                for (i, (names, text)) in parts.enumerate() {
                    div { key: "{i}", class: "licence",
                        button { class: "licence-names", aria_expanded: open() == Some(i), onclick: move |_| open.set(if open() == Some(i) { None } else { Some(i) }), "{names}" }
                        if open() == Some(i) { pre { "{text}" } }
                    }
                }
            }
        }
    }
}

/// The settings that let a recording live while the screen is off.
#[component]
pub fn KeepAlive() -> Element {
    let app = use_context::<App>();
    let phone = app.phone.read();
    let maker = phone.maker.to_lowercase();
    let strict = ["xiaomi", "redmi", "poco", "huawei", "honor", "oppo", "realme", "vivo", "oneplus", "samsung"]
        .iter()
        .any(|m| maker.contains(m));
    let xiaomi = ["xiaomi", "redmi", "poco"].iter().any(|m| maker.contains(m));
    let open = |which: &'static str| {
        move |_| {
            system::ask(serde_json::json!({ "do": "battery", "which": which }));
        }
    };
    use_effect(move || {
        if !app.profile.peek().battery_seen {
            app.set(|p| p.battery_seen = true);
        }
    });
    rsx! {
        Head { title: "Keep recording" }
        p { class: "muted", if strict { "Phones from {phone.maker} close apps in the background to save power, recordings included. Set these once and it stops." } else { "One setting lets Android keep a recording alive for hours with the screen off." } }
        section { class: "card",
            ol { class: "steps",
                li { div {
                    b { if phone.battery_free { "Battery saving is off for Paceborne. Good." } else { "Allow it to use the battery in the background" } }
                    if !phone.battery_free {
                        p { class: "muted", "Android asks once. Paceborne uses this only while you record." }
                        button { class: "button small", style: "margin-top:.5rem", onclick: open("free"), "Allow" }
                    }
                } }
                if strict {
                    li { div {
                        b { if xiaomi { "Switch on \u{201c}Autostart\u{201d} for Paceborne" } else { "Let Paceborne start by itself" } }
                        p { class: "muted", "Then the phone can bring a recording back if it ever stops it." }
                        button { class: "button small second", style: "margin-top:.5rem", onclick: open("autostart"), "Open the list" }
                    } }
                }
                if xiaomi {
                    li { div {
                        b { "Set the battery saver to \u{201c}No restrictions\u{201d}" }
                        button { class: "button small second", style: "margin-top:.5rem", onclick: open("saver"), "Open" }
                    } }
                    li { div {
                        b { "Lock Paceborne in the list of open apps" }
                        p { class: "muted", "Open the recent apps, hold a finger on Paceborne and touch the lock." }
                    } }
                }
            }
        }
        p { class: "fine", "Even if the phone stops a recording, nothing is lost: everything is written down each second, and Paceborne offers to go on." }
    }
}
