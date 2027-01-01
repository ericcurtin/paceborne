// SPDX-License-Identifier: Apache-2.0
//! What to do today and how much this week.

use super::{extra::AgeRow, parts::Why, session::Steps, Training};
use crate::{
    model::{today, week_of, App, Screen},
    screens::daily::{self, data::Daily},
    ui::{
        icons::{sport as sport_icon, Icon},
        parts::{Row, Sheet},
    },
};
use dioxus::prelude::*;
use paceborne_core::{units::duration, Sport};
use paceborne_train::{
    insight,
    plan::Targets,
    suggest::{self, Facts, Focus, Idea, Level},
};
use paceborne_words::rsx;

/// The readiness of the day goes to the plan, which makes a hard session easier when it is low.
pub fn follow_readiness(training: Training, daily: Daily) {
    use_effect(move || {
        let now = today();
        let known = daily.known.read();
        let Some(known) = known.as_ref().filter(|k| k.today == now) else { return };
        let ready = known.readiness.get(&now).and_then(|s| s.figure.value).map(f64::round);
        let status = training.course.read().status.clone();
        if status.today != now || status.readiness == ready {
            return;
        }
        let is_low = |r: Option<f64>| r.is_some_and(|r| r < suggest::LOW);
        if is_low(status.readiness) == is_low(ready) {
            training.change_status(|s| s.readiness = ready);
        } else {
            training.feels(|s| s.readiness = ready);
        }
    });
}

fn level_name(level: Option<Level>, first: bool) -> &'static str {
    match level {
        _ if first => "For today",
        None => "Besides",
        Some(Level::Hard) => "Harder",
        Some(Level::Steady) => "Steady",
        Some(_) => "Easier",
    }
}

fn day_name(level: Level) -> &'static str {
    match level {
        Level::Rest => "A day to rest",
        Level::Easy => "An easy day",
        Level::Steady => "A usual day",
        Level::Hard => "A day for something harder",
    }
}

#[component]
pub fn AdviceCard() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let mut choosing = use_signal(|| false);
    let mut opened = use_signal(|| None::<usize>);
    if !training.is_ready() {
        return rsx! {};
    }
    let now = today();
    let course = training.course.read();
    let entries = training.entries();
    let all = training.all.read();
    let loads = insight::loads(&all);
    let facts = Facts {
        entries: &entries,
        loads: &loads,
        status: &course.status,
        today: now,
        week: week_of(now),
        focus: course.focus,
        plan: course.plan.as_ref(),
        targets: Targets { index: insight::running_index(&all, now), athlete: *training.who.read() },
    };
    let planned = course.plan.as_ref().is_some_and(|p| p.on(now).any(|s| s.is_open()));
    let day = suggest::day(&facts);
    let week = suggest::week(&facts);
    let ideas = day.ideas.clone();
    let chosen = opened.read().and_then(|i| match ideas.get(i) {
        Some((_, Idea::Train { sport, minutes, workout, purpose })) => {
            Some((*sport, *minutes, workout.clone(), purpose.clone()))
        }
        _ => None,
    });
    rsx! {
        section { class: "advice",
            div { class: "section-head", style: "margin:0 0 .5rem",
                h2 { if planned { "This week" } else { "{day_name(day.level)}" } }
                button { class: "text-button", "aria-label": "What you want: {course.focus.name()}", onclick: move |_| choosing.set(true), "{course.focus.name()}" }
            }
            if !planned { p { class: "muted", style: "margin-bottom:.625rem", "{day.reason}" } }
            if !planned {
                div { class: "rows",
                    for (i, (level, idea)) in ideas.into_iter().enumerate() {
                        match idea {
                            Idea::Train { sport, workout, .. } => rsx! {
                                Row { key: "{i}", icon: sport_icon(sport), tone: if i == 0 { "lamp" } else { "" }, title: "{sport.name()}, {workout.name}", text: level_name(level, i == 0), onclick: move |()| opened.set(Some(i)) }
                            },
                            Idea::Strength => rsx! {
                                Row { key: "{i}", icon: Icon::Gym, title: "Strength at home or in the gym", text: "Makes you last longer and protects your joints", onclick: move |()| daily::open(app, daily::Page::Workouts) }
                            },
                            Idea::Stretch => rsx! {
                                Row { key: "{i}", icon: Icon::Gym, title: "Quiet stretches", text: "A few minutes, on a mat or a carpet", onclick: move |()| daily::open(app, daily::Page::Workout("after-run".into())) }
                            },
                        }
                    }
                }
            }
            if app.activities.read().iter().take(20).any(|a| a.summary.avg_heart.is_some()) { AgeRow {} }
            if let Some(w) = week {
                div { class: "card week-aim",
                    div { class: "week-aim-head",
                        span { "Effort this week" }
                        b { "{w.done:.0} " small { "of {w.low:.0} to {w.high:.0}" } }
                    }
                    div { class: "week-aim-bar", "aria-hidden": "true",
                        i { style: "width:{(w.done / (w.high * 1.15).max(w.done).max(1.0) * 100.0):.0}%" }
                        u { style: "left:{(w.low / (w.high * 1.15).max(w.done).max(1.0) * 100.0):.0}%;width:{((w.high - w.low) / (w.high * 1.15).max(w.done).max(1.0) * 100.0):.0}%" }
                    }
                    p { class: "fine", "{w.reasons.join(\" \")}" }
                    Why { topic: "suggestions", text: "How this is worked out" }
                }
            }
        }
        if *choosing.read() {
            Sheet { title: "What do you want?", onclose: move |()| choosing.set(false),
                div { class: "rows", role: "radiogroup", "aria-label": "What you want",
                    for f in Focus::ALL {
                        button { key: "{f.name()}", class: "row", role: "radio", "aria-checked": "{course.focus == f}",
                            onclick: move |_| { choosing.set(false); training.change(move |c| c.focus = f); },
                            span { class: "row-text", b { "{f.name()}" } span { "{f.about()}" } }
                            if course.focus == f { span { class: "tone-move", crate::ui::icons::Glyph { icon: Icon::Check, size: 22 } } }
                        }
                    }
                }
            }
        }
        if let Some((sport, minutes, workout, purpose)) = chosen {
            Sheet { title: "{sport.name()}, {workout.name}", onclose: move |()| opened.set(None),
                p { class: "muted", "About {duration(minutes * 60.0)}. {purpose}" }
                p { "{workout.about}" }
                Steps { workout: workout.clone(), sport }
                button { class: "button lamp full", onclick: move |_| begin(app, training, sport, workout.clone()), "Get ready" }
            }
        }
    }
}

fn begin(app: App, training: Training, sport: Sport, workout: paceborne_core::workout::Workout) {
    let mut next = training.next;
    next.set(Some((sport, workout)));
    app.open(Screen::Start(None));
}
