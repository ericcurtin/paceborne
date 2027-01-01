// SPDX-License-Identifier: Apache-2.0
//! A time for every kilometre of a route, for the day of a race.

use super::{segments::versus, training::Training};
use crate::{
    model::{today, App},
    ui::{
        icons::{Glyph, Icon},
        parts::{Row, Sheet, Stepper},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    units::{clock, Units},
    Sport,
};
use paceborne_formats::course::Course;
use paceborne_train::{
    insight,
    pacing::{self, Against},
    race,
};
use paceborne_words::{rsx, say};

/// Opens the plan. Only running and walking are known well enough.
#[component]
pub fn PacingRow(course: Course, onfollow: EventHandler<f64>) -> Element {
    let mut open = use_signal(|| false);
    if !(course.sport.is_run() || course.sport.is_walk()) || course.meters() < 1000.0 {
        return rsx! {};
    }
    rsx! {
        div { class: "rows",
            Row { icon: Icon::Flag, title: "Plan for a race", text: "A time for every part, with the hills", onclick: move |()| open.set(true) }
        }
        if open() { Pacing { course, onfollow, onclose: move |()| open.set(false) } }
    }
}

/// What the person can probably do, or else a usual speed. In whole half minutes.
fn first(app: App, course: &Course) -> f64 {
    let shown = insight::shown(&consume_context::<Training>().all.peek());
    let known = race::predict(&shown, course.meters(), today()).filter(|_| course.sport.is_run()).map(|p| p.likely);
    let last = app.activities.peek().iter().find(|a| a.sport == course.sport).and_then(|a| a.summary.avg_speed);
    let speed = last.unwrap_or(if course.sport.is_run() { 2.8 } else { 1.4 });
    let seconds = known.unwrap_or(course.meters() / speed.max(0.5));
    ((seconds / 30.0).round() * 30.0).max(60.0)
}

#[component]
fn Pacing(course: Course, onfollow: EventHandler<f64>, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let mut time = use_signal(|| first(app, &course));
    let way: Vec<(f64, Option<f64>)> = course.places.iter().map(|p| (p.dist, p.alt.map(f64::from))).collect();
    let hills = way.iter().filter(|w| w.1.is_some()).count() > 1;
    let parts = pacing::even(course.sport, &way, time(), units.long());
    // Half a minute for a short race, more for a long one.
    let step = match time() {
        t if t < 3600.0 => 30.0,
        t if t < 3.0 * 3600.0 => 60.0,
        _ => 300.0,
    };
    let last = parts.len();
    // In steps of five grams.
    let all = |grams: f64| (grams * time() / 18_000.0).round() * 5.0;
    rsx! {
        Sheet { title: "Plan for a race", onclose,
            Stepper { label: "Time to reach", text: clock(time()), onstep: move |d: i32| time.with_mut(|t| *t = (*t + f64::from(d) * step).clamp(60.0, 172_800.0)) }
            p { class: "muted", "{units.rate(course.sport, Some(course.meters() / time()))} {units.rate_name(course.sport)} on average" }
            button { class: "button lamp full", onclick: move |_| { onclose.call(()); onfollow.call(time()) }, Glyph { icon: Icon::Go, size: 20 } "Follow this plan" }
            p { class: "fine", "You see and hear on the way whether you are ahead of it." }
            div { class: "pacing",
                div { class: "pacing-row head", span { "To" } span { "Height" } span { "{units.rate_name(course.sport)}" } span { "Clock" } }
                for (i, p) in parts.iter().enumerate() {
                    div { key: "{i}", class: "pacing-row",
                        span { if i + 1 == last { "End" } else { "{i + 1}" } }
                        span { class: "muted", if hills { "{rise(p.rise, units)}" } else { "\u{2013}" } }
                        b { "{units.rate(course.sport, Some(p.meters / p.seconds))}" }
                        span { "{clock(p.at.round())}" }
                    }
                }
            }
            p { class: "fine",
                if hills { "Slower up and quicker down, so that every part takes the same effort. It is an estimate from the slope alone: heat, wind and ground are not in it." }
                else { "The heights of this route are not known, so every part has the same pace." }
            }
            if let Some((from, to)) = pacing::fuel(time()).filter(|_| course.sport.is_run()) {
                h3 { "Eating on the way" }
                p { "{from:.0} to {to:.0} g of carbohydrate an hour, {all(from):.0} to {all(to):.0} g in all. A gel or a banana has about 25 g." }
                p { class: "fine", "Begin in the first half hour, drink with it, and try it out in training first. After the joint advice of the American College of Sports Medicine and the dietitians of the United States and Canada, 2016." }
            }
        }
    }
}

/// How it goes against the plan for the time, while recording.
#[component]
pub fn PlanStrip(plan: Against, arrived: bool, sport: Sport, units: Units) -> Element {
    let (tone, gap) = versus(plan.ahead);
    rsx! {
        div { class: "duel",
            div { class: "duel-line",
                b { class: "duel-name", "Plan for {clock(plan.goal_s)}" }
                b { class: "duel-gap {tone}", "{gap}" }
            }
            div { class: "duel-line muted",
                if arrived {
                    if let Some(took) = plan.likely { span { "The whole way in {clock(took.round())}" } }
                } else {
                    span { if let Some(speed) = plan.speed { "Planned now {units.rate(sport, Some(speed))} {units.rate_name(sport)}" } }
                    span { if let Some(likely) = plan.likely { "End at {clock(likely.round())}" } }
                }
            }
        }
    }
}

fn rise(meters: f64, units: Units) -> String {
    let sign = if meters >= 0.5 {
        "+"
    } else if meters <= -0.5 {
        "\u{2212}"
    } else {
        ""
    };
    say!("{sign}{}", units.height(meters.abs()))
}
