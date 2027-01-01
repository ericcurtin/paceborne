// SPDX-License-Identifier: Apache-2.0
//! The phone beside the bed: the evening with its alarm, the running night, and what it found.

use super::{
    data::{now, Daily},
    parts::{DayPick, Why},
    scores::hours_text,
    settings::Settings,
    sleep::{minute_of, time_field},
};
use crate::{
    model::{local, App, Screen},
    night,
    system::{self, IS_ANDROID},
    ui::{
        charts::{Bar, Bars, Line},
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Stat, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_health::sleep::{
    alarm::Why as Because,
    session::{Record, Room, DARK, QUIET, QUIET_PEAK},
    snore,
};
use paceborne_words::{rsx, say, Dated};
use std::time::Duration;

pub const NAME: &str = "Phone beside the bed";

/// The microphone of a phone hears nothing below this, in decibels.
const SILENT: f32 = 20.0;

/// So long the night that ended stays at the top of the page.
const MORNING_MS: i64 = 6 * 3_600_000;

const WINDOWS: [u32; 4] = [0, 15, 30, 45];

fn time(ms: i64, offset_min: i32) -> String {
    local(ms, offset_min).format("%H:%M").to_string()
}

fn because(why: Because) -> &'static str {
    match why {
        Because::Time => "at the time that you set",
        Because::Light => "because you moved as in light sleep",
        Because::Awake => "because you were up already",
    }
}

fn begin(app: App, s: &Settings, sound: bool) -> bool {
    let b = &s.bedside;
    night::begin(app, b.alarm.map(|at| (at, b.window_min)), sound)
}

#[component]
pub fn BedsidePage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut running = use_signal(|| night::read(&app.dir()));
    let mut look = move || {
        if night::take_in(app) {
            app.reload();
            daily.reload();
        }
        let record = night::read(&app.dir());
        if *running.peek() != record {
            running.set(record);
        }
    };
    use_future(move || async move {
        loop {
            look();
            tokio::time::sleep(Duration::from_secs(2)).await;
            while !*app.awake.peek() {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    });
    let phone = app.phone.read();
    let able = *app.sample.read() || (IS_ANDROID && phone.movement);
    let day = *daily.day.read();
    let diary = daily.diary.read();
    let room = diary.rooms.iter().rev().find(|r| local(r.end_ms, r.offset_min).date_naive() == day).cloned();
    let snored: Vec<Bar> = diary
        .rooms
        .iter()
        .rev()
        .take(14)
        .rev()
        .filter_map(|r| {
            let minutes = r.snoring.as_ref()?.snoring_min;
            let end = local(r.end_ms, r.offset_min);
            Some(Bar {
                value: minutes,
                label: end.format("%-d").to_string(),
                text: say!("{}: {}", end.said("%-d %B"), hours_text(minutes)),
                strong: end.date_naive() == day,
            })
        })
        .collect();
    let now_running = running.read().clone();
    // In the morning the night that just ended comes before the plan for the next one.
    let morning = now_running.is_none() && room.as_ref().is_some_and(|r| now().0 - r.end_ms < MORNING_MS);
    rsx! {
        Head { title: NAME }
        if let Some(record) = now_running {
            Running { record, changed: move |()| look() }
        } else if able {
            if !morning { Evening { changed: move |()| look() } }
        } else {
            section { class: "card",
                p { "An Android phone with a movement sensor can guess your sleep, listen for snoring and wake you in light sleep. This device cannot." }
            }
        }
        DayPick { day: daily.day }
        if let Some(room) = room {
            Found { key: "{room.id}", room }
        } else {
            section { class: "card",
                Empty { icon: Icon::Moon, title: "No night with the phone", text: "What it finds in a night is here in the morning." }
            }
        }
        if snored.len() > 2 {
            section { class: "card",
                h3 { "Snoring in the last nights" }
                Bars { bars: snored, tone: "sleep" }
            }
        }
        if able && morning { Evening { changed: move |()| look() } }
    }
}

#[component]
fn Evening(changed: EventHandler<()>) -> Element {
    let mut app = use_context::<App>();
    let daily = use_context::<Daily>();
    let s = daily.settings.read();
    let b = s.bedside;
    let mut asked = use_signal(|| false);
    let start = move |sound: bool| {
        if *app.sample.peek() {
            return app.toast("The sample measures nothing. Its last nights are on this page.".into(), false, None);
        }
        if begin(app, &daily.settings.peek(), sound) {
            changed.call(());
        }
    };
    // The answer to the question of the phone.
    use_effect(move || {
        let _ = app.asked.read();
        if !*asked.peek() {
            return;
        }
        asked.set(false);
        let mut start = start;
        let wanted = daily.settings.peek().bedside.sound;
        let may = system::has(system::MICROPHONE);
        if wanted && !may {
            app.warn("The phone did not allow the microphone, so this night has no sound.");
        }
        start(wanted && may);
    });
    let press = move |_| {
        let mut start = start;
        let sound = daily.settings.peek().bedside.sound;
        let mut missing = Vec::new();
        if IS_ANDROID && !*app.sample.peek() {
            if app.phone.peek().android >= 33 && !system::has(system::NOTIFY) {
                missing.push(system::NOTIFY);
            }
            if sound && !system::has(system::MICROPHONE) {
                missing.push(system::MICROPHONE);
            }
        }
        if missing.is_empty() {
            start(sound);
        } else {
            asked.set(true);
            system::request(&missing);
        }
    };
    let wake = b.alarm.or(s.wake).unwrap_or(7 * 60);
    let chosen = WINDOWS.iter().position(|w| *w == b.window_min).unwrap_or(0);
    let names = WINDOWS.map(|w| if w == 0 { "On time".to_string() } else { say!("{w} min") }).to_vec();
    rsx! {
        section { class: "card form",
            div { class: "rows",
                Switch { title: "Alarm", text: "It rings with the sound of your alarm clock", on: b.alarm.is_some(), onchange: move |on: bool| daily.set(|s| s.bedside.alarm = on.then_some(wake)) }
            }
            if b.alarm.is_some() {
                label { class: "field",
                    span { "Up by" }
                    input { r#type: "time", initial_value: time_field(wake), onchange: move |e| if let Some(m) = minute_of(&e.value()) { daily.set(|s| s.bedside.alarm = Some(m)) } }
                }
                div { class: "field",
                    span { "In light sleep, up to this much earlier" }
                    Segments { label: "Earliest time of the alarm", options: names, chosen, onchange: move |i: usize| daily.set(|s| s.bedside.window_min = WINDOWS[i]) }
                    small { class: "fine", "Every early minute costs sleep, so a short time is better." }
                }
            }
            div { class: "rows",
                Switch { title: "Listen for snoring and noise", text: "Sound becomes a few numbers at once. No sound is kept or sent.", on: b.sound, onchange: move |on| daily.set(|s| s.bedside.sound = on) }
            }
            button { class: "button lamp", onclick: press, Glyph { icon: Icon::Moon, size: 20 } "Start the night" }
            p { class: "fine", "Lay the phone on the mattress beside your pillow, screen up, and connect the charger. Do not put it under the pillow or a blanket, it gets warm there." }
            p { class: "fine", "Keep another alarm for days that matter. An empty battery or a phone that is switched off cannot ring." }
            Why { topic: "smart-alarm" }
        }
    }
}

#[component]
fn Running(record: Record, changed: EventHandler<()>) -> Element {
    let plan = record.plan;
    let at = |ms: i64| time(ms, plan.offset_min);
    let now_ms = now().0;
    let rings = record.is_ringing(now_ms);
    let next = record.next_alarm();
    let mut sure = use_signal(|| false);
    let tell = move |action: &'static str| {
        night::tell(action);
        changed.call(());
    };
    rsx! {
        section { class: "card",
            h2 { if rings { "Good morning" } else { "The night runs" } }
            dl { class: "stats",
                Stat { name: "Since", value: at(plan.start_ms) }
                if let Some(next) = next.filter(|_| !rings) {
                    if let Some(a) = plan.alarm.filter(|a| record.rang.is_empty() && a.at_ms == next && a.window_min > 0) {
                        Stat { name: "Wakes you", value: "{at(next - i64::from(a.window_min) * 60_000)} to {at(next)}" }
                    } else {
                        Stat { name: "Wakes you", value: at(next) }
                    }
                }
                Stat { name: "Sound", value: if plan.sound { "Listens" } else { "Off" } }
            }
            if rings {
                button { class: "button lamp", onclick: move |_| tell("stop"), "Stop, I am up" }
                button { class: "button second", onclick: move |_| tell("snooze"), "9 minutes more" }
            } else if next.is_some_and(|at| at > now_ms) && !sure() {
                button { class: "button second", onclick: move |_| sure.set(true), "End the night" }
            } else {
                if next.is_some_and(|at| at > now_ms) { p { "The alarm will not ring then." } }
                button { class: "button lamp", onclick: move |_| tell("stop"), if sure() { "End it without the alarm" } else { "End the night" } }
            }
            if !rings { p { class: "fine", "You can lock the phone now. The night goes on with the screen off." } }
        }
    }
}

#[component]
fn Found(room: Room) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let at = |ms: i64| time(ms, room.offset_min);
    let long = (room.end_ms - room.start_ms).max(1) as f64;
    let part = |ms: i64| ((ms - room.start_ms) as f64 / long * 100.0).clamp(0.0, 100.0);
    let names = rsx! {
        div { class: "chart-names", span { "{at(room.start_ms)}" } span { "{at((room.start_ms + room.end_ms) / 2)}" } span { "{at(room.end_ms)}" } }
    };
    let noise: Vec<Option<f64>> = room.parts.iter().map(|p| p.noise.map(|n| f64::from(n.max(SILENT)))).collect();
    let light: Vec<Option<f64>> = room.parts.iter().map(|p| p.lux.map(f64::from)).collect();
    let id = room.id.clone();
    rsx! {
        section { class: "card",
            h3 { "The night" }
            if let Some(why) = &room.no_sleep {
                p { "There is no estimate of your sleep. {why}" }
            } else {
                div { class: "rows",
                    Row { icon: Icon::Moon, tone: "sleep", title: "Your sleep", text: "Estimated from movement, unless a tracker saw it too", onclick: move |()| app.open(Screen::Sleep) }
                }
            }
            if let Some(r) = room.rang {
                p {
                    "The alarm rang at {at(r.at_ms)}, {because(r.why)}."
                    if let Some(w) = room.wanted_ms.filter(|_| r.why != Because::Time) { " Your latest time was {at(w)}." }
                }
            }
            Why { topic: "phone-sleep" }
        }
        if let Some(s) = &room.snoring {
            section { class: "card",
                h3 { "Snoring" }
                dl { class: "stats two",
                    Stat { name: "Snoring", value: hours_text(s.snoring_min) }
                    Stat { name: "Listened", value: hours_text(s.measured_min) }
                    if !s.episodes.is_empty() {
                        Stat { name: "Times", value: s.episodes.len().to_string() }
                        Stat { name: "Loudest over the room", value: format!("{:.0}", s.loudest), unit: "dB" }
                    }
                }
                if !s.episodes.is_empty() {
                    div { class: "night snores", role: "img", "aria-label": "Times with snoring over the night",
                        for (i, e) in s.episodes.iter().enumerate() {
                            i { key: "{i}", title: "{at(e.from_ms)} to {at(e.to_ms)}", style: "left:{part(e.from_ms):.2}%;width:{(part(e.to_ms) - part(e.from_ms)).max(0.6):.2}%" }
                        }
                    }
                    {names.clone()}
                }
                p { class: "fine", "An estimate. The phone cannot tell who snored. {snore::DOCTOR}" }
                Why { topic: "snoring" }
            }
        }
        if room.lux.is_some() || room.noise.is_some() {
            section { class: "card",
                h3 { "Your bedroom" }
                if let Some(lux) = room.lux {
                    p { if lux <= DARK { "Dark enough: " } else { "Lighter than advised: " } b { "{lux:.1} lux" } if room.no_sleep.is_none() { " on average while you slept." } else { " on average." } " The advice is at most 1." }
                    if light.iter().flatten().any(|l| *l > f64::from(DARK)) {
                        Line { values: light, label: "Light over the night in lux", tone: "sleep", low: 0.0, height: 90 }
                        {names.clone()}
                    }
                }
                if let Some(noise_mean) = room.noise {
                    p {
                        if noise_mean <= QUIET { "Quiet: " } else { "Louder than advised: " }
                        b { if noise_mean < SILENT { "under {SILENT:.0} dB" } else { "about {noise_mean:.0} dB" } }
                        " on average. The advice is at most 30."
                        if let Some(peak) = room.peak.filter(|p| *p > QUIET_PEAK) { " The loudest moment had about {peak:.0} dB, the advice for single sounds is at most 45." }
                    }
                    Line { values: noise, label: "Noise over the night in decibels", tone: "sleep", height: 90 }
                    {names}
                }
                p { class: "fine", "Phones measure both only roughly. One that lies face down sees no light." }
                Why { topic: "bedroom" }
            }
        }
        button { class: "text-button with-icon", onclick: move |_| daily.unkeep::<Room>(&id, "Night with the phone"), Glyph { icon: Icon::Trash, size: 18 } "Delete what the phone found" }
    }
}
