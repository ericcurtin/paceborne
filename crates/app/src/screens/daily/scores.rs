// SPDX-License-Identifier: Apache-2.0
//! Readiness, stress and movement, each with its parts, its time line and its explanation.

use super::{
    data::Daily,
    known::{Known, FIRST_HOUR, LAST_HOUR},
    parts::{dots, from_line, DayPick, MissingList, PartList, ScoreHead, Trend, Wait, Why},
};
use crate::{
    model::{local, week_of, App, Screen},
    screens::health::{kind_icon, shown},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Ring, Row, Stat},
    },
};
use chrono::{Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_core::units::{count, duration, Scales};
use paceborne_health::{
    active, explain,
    stress::{Block, Level},
    usual::{self, Place, Usual},
    Kind, Numbers,
};
use paceborne_words::{rsx, say};

pub fn hours_text(minutes: f64) -> String {
    duration(minutes * 60.0)
}

#[component]
pub fn ReadinessPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let known = daily.known.read();
    let Some(k) = known.as_ref() else { return rsx! { Head { title: "Readiness" } Wait {} } };
    let score = k.readiness.get(&day).cloned();
    let over: Numbers = k.readiness.iter().filter_map(|(d, s)| Some((*d, s.figure.value?))).collect();
    let scales = app.profile.read().scales(daily.settings.read().mg);
    let waits = day == k.today
        && super::sleep::night_runs()
        && !over.is_empty()
        && score.as_ref().is_some_and(|s| s.figure.value.is_none());
    rsx! {
        Head { title: "Readiness" }
        DayPick { day: daily.day }
        if let Some(t) = k.together.get(&day) {
            section { class: "card notice", role: "status",
                h2 { "Several values are off together" }
                p { "{t.text}" }
                p { class: "fine", "If you feel ill, rest, and see a doctor when it gets worse or does not pass." }
                Why { topic: "together" }
            }
        }
        div { class: "columns",
            div {
                section { class: "card",
                    if let Some(score) = score {
                        ScoreHead { score: score.clone(), sub: advice(score.figure.value) }
                        if score.figure.value.is_some() { PartList { parts: score.parts.clone() } }
                        if waits {
                            p { "The night is not over yet. This is worked out from its values in the morning." }
                        } else {
                            MissingList { missing: score.figure.missing.clone(), title: if score.figure.value.is_none() { "What is needed" } else { "" } }
                        }
                        p { class: "fine", "{from_line(&score.figure)}" }
                        Why { topic: "readiness" }
                    } else {
                        Empty { icon: Icon::Pulse, title: "Too long ago", text: "Readiness is worked out for the last three months." }
                    }
                }
            }
            div {
                section { class: "card",
                    h2 { "Last 30 days" }
                    Trend { name: "Readiness", dots: dots(&over, 30, |v| say!("{v:.0} of 100")), low: 0.0, high: 100.0 }
                }
                section {
                    div { class: "section-head sub", h2 { "Your values in the night" } }
                    div { class: "rows",
                        for kind in [Kind::Hrv, Kind::RestingHeart, Kind::Breathing, Kind::SkinTemperature] {
                            KindRow { key: "{kind.key()}", kind, day, value: k.histories.get(&kind).and_then(|h| h.days.get(&day)).map(|v| v.value), usual: Usual::of(kind, &k.numbers(kind), day).ok().map(|u| (u.low, u.high)), scales }
                        }
                    }
                }
            }
        }
    }
}

fn advice(value: Option<f64>) -> &'static str {
    match value {
        Some(v) if v >= 75.0 => "Your body looks ready for a hard day, if you want one.",
        Some(v) if v >= 55.0 => "A normal day. Train as planned.",
        Some(v) if v >= 40.0 => "Something easy fits better than something hard.",
        Some(_) => "Rest, or move gently. How you feel counts more than this number.",
        None => "",
    }
}

/// One kind with its value of a day beside its usual range.
#[component]
pub fn KindRow(kind: Kind, day: NaiveDate, value: Option<f64>, usual: Option<(f64, f64)>, scales: Scales) -> Element {
    let app = use_context::<App>();
    let (icon, tone) = kind_icon(kind);
    let write = |v: f64| {
        let (value, unit) = shown(kind, v, None, scales);
        format!("{value} {unit}").trim().to_string()
    };
    let text = match usual {
        Some((low, high)) => say!("Usually {} to {}", shown(kind, low, None, scales).0, write(high)),
        None => "Your usual range needs a week of values".into(),
    };
    rsx! {
        Row { icon, tone, title: kind.name(), text, value: value.map(write).unwrap_or_else(|| "–".into()), onclick: move |()| app.open(Screen::Kind(kind)) }
    }
}

#[component]
pub fn StressPage() -> Element {
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let known = daily.known.read();
    let Some(k) = known.as_ref() else { return rsx! { Head { title: "Stress" } Wait {} } };
    let over: Numbers = k.tension.iter().filter_map(|(d, t)| Some((*d, t.figure.value?))).collect();
    let tension = k.tension.get(&day).cloned();
    rsx! {
        Head { title: "Stress" }
        DayPick { day: daily.day }
        div { class: "columns",
            div {
                section { class: "card",
                    if let Some(t) = tension {
                        if let Some(v) = t.figure.value {
                            div { class: "hero",
                                Ring { part: v / 100.0, size: 132, b { "{v:.0}" } span { "of 100" } }
                                div { class: "hero-side", h2 { "{t.word}" }
                                    p { class: "muted", "Low is calm. It follows your pulse at rest, not your thoughts." }
                                    p { class: "fine", "An estimate, not a measurement." }
                                }
                            }
                            Blocks { blocks: t.blocks.clone() }
                            dl { class: "stats",
                                for (i, level) in [Level::Calm, Level::Usual, Level::Raised, Level::High].into_iter().enumerate() {
                                    Stat { key: "{i}", name: level.name(), value: hours_text(t.minutes[i]) }
                                }
                            }
                        } else {
                            Empty { icon: Icon::Heart, title: "Not known for this day", text: "Stress is read from your heart rate while you sit or stand still." }
                        }
                        MissingList { missing: t.figure.missing.clone(), title: if t.figure.value.is_none() { "What is needed" } else { "" } }
                        p { class: "fine", "{from_line(&t.figure)}" }
                    } else {
                        Empty { icon: Icon::Heart, title: "Too long ago", text: "Stress is worked out for the last four weeks." }
                    }
                    Why { topic: "tension" }
                }
            }
            div {
                section { class: "card",
                    h2 { "Last 28 days" }
                    Trend { name: "Stress", dots: dots(&over, 28, |v| say!("{v:.0} of 100")), low: 0.0, high: 100.0, tone: "heart" }
                }
                p { class: "fine", "Coffee, heat, a cold, a meal and joy raise the pulse too. If stress weighs on you for weeks, talk to a doctor or somebody you trust." }
            }
        }
    }
}

/// The quarters of an hour of a day. Taller is more tense.
#[component]
fn Blocks(blocks: Vec<Block>) -> Element {
    let offset = crate::system::offset_min();
    let tall = |l: Level| match l {
        Level::None => 0,
        Level::Calm => 22,
        Level::Usual => 45,
        Level::Raised => 72,
        Level::High => 100,
    };
    let class = |l: Level| match l {
        Level::None => "none",
        Level::Calm => "calm",
        Level::Usual => "usual",
        Level::Raised => "raised",
        Level::High => "high",
    };
    let at = |ms: i64| local(ms, offset).format("%H:%M").to_string();
    rsx! {
        div { class: "blocks", role: "img", "aria-label": "Stress over the day in quarters of an hour",
            for b in blocks {
                i { key: "{b.from_ms}", title: "{at(b.from_ms)}, {b.level.name()}", u { class: class(b.level), style: "height:{tall(b.level)}%" } }
            }
        }
        div { class: "chart-names", "aria-hidden": "true", span { "0:00" } span { "6:00" } span { "12:00" } span { "18:00" } span { "24:00" } }
    }
}

#[component]
pub fn ActivePage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let known = daily.known.read();
    let Some(k) = known.as_ref() else { return rsx! { Head { title: "Active minutes" } Wait {} } };
    let goals = app.profile.read().goals;
    let goal = f64::from(goals.active_minutes_week);
    let over: Numbers = k.active.iter().filter_map(|(d, a)| Some((*d, a.figure.value?))).collect();
    let monday = week_of(day);
    let week = over.range(monday..=monday + Days::new(6)).map(|(_, v)| v).sum::<f64>() + 0.0;
    let one = k.active.get(&day).cloned();
    let steps = k.numbers(Kind::Steps);
    let streak = active::streak(&steps, f64::from(goals.steps), k.today);
    rsx! {
        Head { title: "Active minutes" }
        DayPick { day: daily.day }
        div { class: "columns",
            div {
                section { class: "card",
                    div { class: "hero",
                        Ring { part: week / goal.max(1.0), size: 132, tone: "move", b { "{week:.0}" } span { "of {goal:.0} min" } }
                        div { class: "hero-side",
                            h2 { if week >= goal { "This week's goal is reached" } else { "{(goal - week).max(0.0):.0} minutes to go this week" } }
                            p { class: "muted", "A hard minute counts twice, as in the advice of the World Health Organization." }
                        }
                    }
                    if let Some(a) = one {
                        if a.figure.value.is_some() {
                            dl { class: "stats",
                                Stat { name: "Moderate", value: format!("{:.0}", a.minutes.moderate), unit: "min" }
                                Stat { name: "Hard", value: format!("{:.0}", a.minutes.vigorous), unit: "min" }
                                Stat { name: "In activities", value: format!("{:.0}", a.from_exercise), unit: "min" }
                                Stat { name: "By heart rate", value: format!("{:.0}", a.from_heart), unit: "min" }
                                Stat { name: "By steps", value: format!("{:.0}", a.from_steps), unit: "min" }
                            }
                        }
                        MissingList { missing: a.figure.missing.clone(), title: "Good to know" }
                        p { class: "fine", "{from_line(&a.figure)}" }
                    }
                    Why { topic: "active-minutes" }
                }
                Hourly { day }
            }
            div {
                section { class: "card",
                    h2 { "Last 30 days" }
                    Trend { name: "Active minutes", dots: dots(&over, 30, |v| say!("{v:.0} min")), bars: true, tone: "move" }
                }
                StepGoal { streak: streak.now, best: streak.longest }
                Energy {}
            }
        }
    }
}

/// The hours with enough steps.
#[component]
fn Hourly(day: NaiveDate) -> Element {
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let Some(h) = known.as_ref().and_then(|k| k.moving(day)) else { return rsx! {} };
    let hour = known.as_ref().filter(|k| k.today == day).map(|k| k.minute / 60);
    let running = hour.is_some_and(|h| (FIRST_HOUR..LAST_HOUR).contains(&h));
    rsx! {
        section { class: "card",
            div { class: "section-head", style: "margin:0", h2 { "Moving every hour" } span { class: "muted", "{h.count} of {h.of} hours" } }
            div { class: "hours", role: "list",
                for (i, moved) in h.moved.iter().enumerate() {
                    span { key: "{i}", role: "listitem", class: if *moved { "yes" } else if (i as u32) < h.of { "no" } else { "later" },
                        "aria-label": "{h.first + i as u32} o'clock, {word(*moved, (i as u32) < h.of)}",
                        if *moved { Glyph { icon: Icon::Check, size: 14 } }
                        small { "{h.first + i as u32}" }
                    }
                }
            }
            p { "{still_text(h.still(running))}" }
            p { class: "fine", "An hour counts with {active::HOUR_STEPS} steps, about two and a half minutes on foot. The day runs from {FIRST_HOUR}:00 to 21:00." }
            Why { topic: "hourly", text: "Why sitting less helps" }
        }
    }
}

fn still_text((all, longest): (u32, u32)) -> String {
    let hours = |n: u32| format!("{n} {}", if n == 1 { "hour" } else { "hours" });
    match (all, longest) {
        (0, _) => "No hour without movement so far.".into(),
        (1, _) => "1 hour without movement.".into(),
        (_, 1) => say!("{} without movement, never two in a row.", hours(all)),
        _ => say!("{} without movement, at most {longest} in a row.", hours(all)),
    }
}

fn word(moved: bool, begun: bool) -> &'static str {
    match (moved, begun) {
        (true, _) => "you moved",
        (false, true) => "too few steps",
        (false, false) => "not yet",
    }
}

#[component]
fn StepGoal(streak: u32, best: u32) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let Some(k) = known.as_ref() else { return rsx! {} };
    let goal = app.profile.read().goals.steps;
    let fits = k.step_goal.value.map(|v| v as u32).filter(|v| v.abs_diff(goal) >= 250);
    rsx! {
        section { class: "card",
            h2 { "Steps" }
            dl { class: "stats",
                Stat { name: "Your goal", value: count(i64::from(goal)) }
                Stat { name: "Days in a row", value: "{streak}" }
                Stat { name: "Longest", value: "{best}" }
            }
            if let Some(fits) = fits {
                p { "From your last weeks, {count(i64::from(fits))} steps a day would be a goal that you can reach." }
                button { class: "button second small", onclick: move |_| { app.set(|p| p.goals.steps = fits); app.say("Your goal is changed."); }, "Take {count(i64::from(fits))}" }
            }
            MissingList { missing: k.step_goal.missing.clone(), title: "For a goal that fits you" }
            Why { topic: "step-goal" }
        }
    }
}

#[component]
fn Energy() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let Some(k) = known.as_ref() else { return rsx! {} };
    let e = &k.energy;
    rsx! {
        section { class: "card",
            h2 { "Energy used today" }
            if let Some(total) = e.total.value {
                p { class: "big mid", "{count(total as i64)}" small { " kcal so far, estimate" } }
                dl { class: "stats",
                    Stat { name: "At rest", value: count(e.resting as i64) }
                    Stat { name: "Walking", value: count(e.walking as i64) }
                    Stat { name: "Activities", value: count(e.exercise as i64) }
                    Stat { name: "Digesting", value: count(e.digesting as i64) }
                }
            }
            MissingList { missing: e.total.missing.clone(), title: if e.total.value.is_none() { "What is needed" } else { "" } }
            if e.total.value.is_none() {
                button { class: "button second small", onclick: move |_| app.open(Screen::Settings), "Enter your size and weight" }
            }
            Why { topic: "daily-energy" }
        }
    }
}

/// A line about a value of a day that is not as usual.
pub fn remark(k: &Known, kind: Kind, day: NaiveDate) -> Option<(String, Option<&'static str>)> {
    let n = usual::notice(kind, &k.numbers(kind), day).ok()?;
    (n.place != Place::Within).then_some((n.text, n.doctor))
}

pub fn has_topic(kind: Kind) -> Option<&'static str> {
    let key = match kind {
        Kind::Steps => "step-goal",
        Kind::Floors => "floors",
        Kind::Weight => "weight-trend",
        Kind::BloodPressure => "blood-pressure",
        Kind::Glucose => "glucose",
        Kind::Energy => "daily-energy",
        Kind::Vo2Max => "vo2-max",
        Kind::Water => "water-goal",
        Kind::Food => "food-goals",
        _ => "usual-range",
    };
    explain::topic(key).map(|t| t.key)
}
