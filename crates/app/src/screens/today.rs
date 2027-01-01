// SPDX-License-Identifier: Apache-2.0
use super::{
    daily::Daily,
    story::{next_mission, Coast},
    train::ActivityRow,
};
use crate::{
    model::{date_of, today, week_of, App, Screen},
    run,
    ui::{
        charts::{Bar, Bars},
        icons::{Glyph, Icon},
        parts::{Ring, TabHead},
    },
};
use chrono::{Days, Local, Timelike as _};
use dioxus::prelude::*;
use paceborne_core::units::{count, duration};
use paceborne_health::Kind;

/// The active minutes of this week. Hard ones count twice, as on their own page, once the figures are worked out.
pub fn active_week(app: App, daily: Daily) -> f64 {
    let week = week_of(today());
    let minutes: f64 = match daily.known.read().as_ref() {
        Some(k) => k.active.range(week..).filter_map(|(_, a)| a.figure.value).sum(),
        None => app.activities.read().iter().filter(|a| date_of(a) >= week).map(|a| a.summary.moving_s / 60.0).sum(),
    };
    // Nothing added up is minus zero.
    minutes + 0.0
}

fn greeting(name: &str) -> String {
    let part = match Local::now().hour() {
        0..=3 => "Hello",
        4..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    };
    if name.is_empty() {
        part.into()
    } else {
        format!("{part}, {name}")
    }
}

#[component]
pub fn Today() -> Element {
    let app = use_context::<App>();
    let profile = app.profile.read();
    let activities = app.activities.read();
    let waiting = run::is_waiting(app);
    let last = activities.first().cloned();
    rsx! {
        TabHead { title: greeting(&profile.name), sub: today().format("%A, %-d %B").to_string() }
        if waiting { Left {} } else { super::quick::Go {} }
        super::daily::gym::play::Left {}
        div { class: "columns",
            div {
                super::training::home::PlanCard { only_today: true }
                DayCard {}
                super::daily::coach::CoachCard {}
                Week {}
                if let Some(last) = last {
                    div { class: "section-head", h2 { "Last activity" } }
                    div { class: "rows", ActivityRow { activity: last } }
                }
            }
            div {
                NextMission {}
                super::daily::aims::Strip {}
                if !app.has_health() && crate::system::IS_PHONE {
                    button { class: "card press", onclick: move |_| app.open(Screen::Connect),
                        div { class: "hero",
                            span { class: "badge heart", Glyph { icon: Icon::Pulse, size: 22 } }
                            span { class: "row-text",
                                b { "Bring in your tracker" }
                                span { "Steps, sleep and heart rate from a watch, band or scale." }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A run that was cut off and waits for an answer.
#[component]
fn Left() -> Element {
    let app = use_context::<App>();
    let mut gone = use_signal(|| false);
    if *gone.read() {
        return rsx! {};
    }
    rsx! {
        section { class: "card",
            h2 { "A recording was interrupted" }
            p { class: "muted", "The phone was switched off or stopped the app. Everything up to that moment is safe." }
            div { class: "actions",
                button { class: "button", onclick: move |_| { run::resume(app); app.open(Screen::Live); }, "Go on" }
                button { class: "button second",
                    onclick: move |_| match paceborne_tracker::Host::save_left(&app.dir()) {
                        Ok(Some(id)) => { app.reload(); app.open(Screen::Activity(id)); }
                        _ => { app.warn("The recording could not be saved. Is the storage full?"); gone.set(true); }
                    },
                    "Save it as it is"
                }
            }
        }
    }
}

#[component]
fn DayCard() -> Element {
    let app = use_context::<App>();
    let day = app.day(today());
    let profile = app.profile.read();
    let steps = day.get(Kind::Steps).map(|v| v.value);
    let mine: Vec<_> = app.activities.read().iter().filter(|a| date_of(a) == today()).cloned().collect();
    let moved: f64 = mine.iter().map(|a| a.summary.moving_s).sum();
    let meters: f64 = mine.iter().map(|a| a.summary.meters).sum();
    let heart = day.heart.as_ref().map(|h| (h.value.round(), super::health::heart_text(h)));
    let night = day.sleep.as_ref().map(|s| s.asleep() * 60.0);
    // Without a source of steps, the day is about the week's goal of active minutes.
    let minutes = active_week(app, use_context::<Daily>());
    let goal = f64::from(profile.goals.active_minutes_week);
    rsx! {
        section { class: "card",
            div { class: "hero",
                if let Some(steps) = steps {
                    Ring { part: steps / f64::from(profile.goals.steps),
                        b { "{count(steps.round() as i64)}" }
                        span { "of {count(i64::from(profile.goals.steps))} steps" }
                    }
                } else {
                    Ring { part: minutes / goal.max(1.0),
                        b { "{minutes.round() as u32}" }
                        span { "of {goal} min" }
                        span { "this week" }
                    }
                }
                div { class: "hero-side",
                    if moved > 0.0 {
                        div { b { "{duration(moved)}" } span { "Recorded today" } }
                    } else if let Some(left) = steps.map(|s| f64::from(profile.goals.steps) - s).filter(|l| *l >= 1.0) {
                        div { b { "{count(left.round() as i64)}" } span { "Steps to your goal" } }
                    } else if steps.is_none() && goal > minutes {
                        div { b { "{(goal - minutes).ceil() as u32} min" } span { "To your week's goal" } }
                    }
                    if meters > 0.0 {
                        div { b { "{profile.units.distance_named(meters)}" } span { "Distance" } }
                    }
                    if let Some(night) = night {
                        div { b { "{duration(night)}" } span { "Asleep last night" } }
                    } else if let Some(heart) = day.get(Kind::RestingHeart) {
                        div { b { "{heart.value.round()} bpm" } span { "Resting heart rate" } }
                    }
                    if let Some((value, text)) = heart {
                        div { b { "{value} bpm" } span { "Heart rate {text}" } }
                    }
                }
            }
            super::fresh::Newest {}
        }
    }
}

#[component]
fn Week() -> Element {
    let app = use_context::<App>();
    let activities = app.activities.read();
    let units = app.profile.read().units;
    let monday = week_of(today());
    let bars: Vec<Bar> = (0..7)
        .map(|i| {
            let date = monday + Days::new(i);
            let seconds: f64 = activities.iter().filter(|a| date_of(a) == date).map(|a| a.summary.moving_s).sum();
            Bar {
                value: seconds,
                label: date.format("%a").to_string(),
                text: duration(seconds),
                strong: date == today(),
            }
        })
        .collect();
    let all: Vec<_> = activities.iter().filter(|a| date_of(a) >= monday).collect();
    let seconds: f64 = all.iter().map(|a| a.summary.moving_s).sum();
    let meters: f64 = all.iter().map(|a| a.summary.meters).sum();
    rsx! {
        button { class: "card press", onclick: move |_| app.open(Screen::Train),
            div { class: "section-head", style: "margin:0",
                h2 { "This week" }
                span { class: "muted", if all.is_empty() { "Nothing recorded yet" } else { "{units.distance_named(meters)} \u{b7} {duration(seconds)}" } }
            }
            Bars { bars }
        }
    }
}

#[component]
fn NextMission() -> Element {
    let app = use_context::<App>();
    let Some((mission, left)) = next_mission(&app.story.read()) else { return rsx! {} };
    let id = mission.id.clone();
    let open = id.clone();
    rsx! {
        section { class: "scene",
            Coast {}
            p { class: "over", if left > 0 { "Go on with your mission" } else { "Your next mission" } }
            h2 { "{mission.title}" }
            p { "{mission.summary}" }
            div { class: "actions",
                button { class: "button lamp", onclick: move |_| app.open(Screen::Start(Some(id.clone()))), Glyph { icon: Icon::Go, size: 20 } "Start, {mission.minutes} min" }
                button { class: "button small second", style: "background:rgb(255 255 255/.16);color:#fff;min-height:3.25rem", onclick: move |_| app.open(Screen::Mission(open.clone())), "About" }
            }
        }
    }
}
