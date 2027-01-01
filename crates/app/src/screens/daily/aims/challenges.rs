// SPDX-License-Identifier: Apache-2.0
//! Challenges to take on, and journeys through made-up country.

use super::badges::Art;
use crate::{
    model::{day_name, today, App},
    screens::daily::{
        data::{day_inside, Daily},
        known::Known,
        open,
        parts::Wait,
        Page,
    },
    ui::{
        icons::Icon,
        parts::{Head, Row, Sheet},
    },
};
use chrono::NaiveDate;
use dioxus::prelude::*;
use paceborne_core::Units;
use paceborne_drive::{
    challenges::{self, Challenge, Standing, Taken},
    journeys::{self, Journey, JOURNEYS},
    thirty::Move,
};
use paceborne_words::{rsx, say};

#[derive(Clone, Copy)]
pub struct Running {
    pub task: &'static Challenge,
    pub state: Standing,
}

/// The challenges that somebody took on, open ones first. Thirty-day programmes are not among them.
pub fn running(taken: &[Taken], k: &Known) -> Vec<Running> {
    let one = |t: &Taken| {
        let task = challenges::find(&t.key)?;
        Some(Running { task, state: task.standing(&k.facts, t.from, k.today) })
    };
    let mut out: Vec<Running> = taken.iter().filter_map(one).collect();
    out.sort_by_key(|r| (r.state.reached.is_some(), r.state.lost));
    out
}

impl Running {
    fn text(&self, units: Units) -> String {
        let s = &self.state;
        let done = self.task.progress_text(s, units);
        match s.reached {
            Some(day) => say!("Done, {}", day_inside(day)),
            None if s.lost => say!("Not this time: {done}"),
            None if s.days_left == 1 => say!("{done}, today is the last day"),
            None => say!("{done}, {} days left", s.days_left),
        }
    }

    pub fn row(&self, app: App, units: Units) -> Element {
        let (task, share) = (self.task, (self.state.done / self.state.target * 100.0).min(100.0));
        let (good, text) = (self.state.reached.is_some(), self.text(units));
        rsx! {
            button { key: "{task.key}", class: "row goal", onclick: move |_| open(app, Page::Challenges),
                span { class: "row-text",
                    b { "{task.name}" }
                    span { "{text}" }
                    span { class: "meter", "aria-hidden": "true", i { class: if good { "full" }, style: "width:{share:.0}%" } }
                }
            }
        }
    }
}

pub fn journey_line(j: &Journey, from: NaiveDate, k: &Known, units: Units) -> String {
    let s = j.standing(&k.facts, from, k.today);
    let at = j.stops[s.at].name;
    match s.next {
        Some(n) => {
            say!("{at}. {} to {}", units.distance_named((j.stops[n].km - s.km).max(0.0) * 1000.0), j.stops[n].name)
        }
        None => say!("You arrived: {at}"),
    }
}

#[component]
pub fn ChallengesPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let settings = daily.settings.read();
    let units = app.profile.read().units;
    let mut ask = use_signal(|| None::<&'static Challenge>);
    let Some(k) = known.as_ref() else {
        return rsx! { Head { title: "Challenges" } Wait {} };
    };
    let mine = running(&settings.challenges, k);
    let journey = settings.journey.clone();
    // A finished one stays as a badge.
    let drop_it = move |key: &'static str, done: Option<NaiveDate>| {
        daily.set(|s| {
            s.challenges.retain(|t| t.key != key);
            s.won.extend(done.map(|from| Taken { key: key.into(), from }));
        })
    };
    let won = challenges::won(&settings.won, &settings.challenges, &k.facts, k.today);
    let far = |j: &Journey| match journey.as_ref().filter(|t| t.key == j.key) {
        Some(t) if j.standing(&k.facts, t.from, k.today).finished.is_some() => "Arrived".to_string(),
        Some(_) => "On the way".to_string(),
        None => units.distance_named(j.length() * 1000.0),
    };
    rsx! {
        Head { title: "Challenges" }
        div { class: "columns",
            div {
                if !mine.is_empty() {
                    section {
                        div { class: "section-head sub", h2 { "Yours" } }
                        for r in mine.iter() {
                            div { key: "{r.task.key}", class: "card",
                                h3 { "{r.task.name}" }
                                p { class: "muted", "{r.task.text}" }
                                div { class: "meter", "aria-hidden": "true", i { class: if r.state.reached.is_some() { "full" }, style: "width:{(r.state.done / r.state.target * 100.0).min(100.0):.0}%" } }
                                p { "{r.text(units)}" }
                                button { class: "button small second", onclick: { let (key, done) = (r.task.key, r.state.reached); move |_| drop_it(key, done) }, if r.state.reached.is_some() || r.state.lost { "Take off the list" } else { "Give up" } }
                            }
                        }
                    }
                }
                if !won.is_empty() {
                    section { class: "card",
                        h2 { "Finished" }
                        div { class: "medals", for (i, (c, day)) in won.iter().enumerate() { Won { key: "{i}", task: c.key.to_string(), day: *day } } }
                    }
                }
                section {
                    div { class: "section-head sub", h2 { "To take on" } }
                    div { class: "rows",
                        for c in challenges::CHALLENGES.iter().filter(|c| !mine.iter().any(|r| r.task.key == c.key)) {
                            Row { key: "{c.key}", title: c.name, text: c.text, value: "{c.days} days", onclick: move |()| ask.set(Some(c)) }
                        }
                    }
                }
                super::targets::Beat {}
            }
            div {
                section {
                    div { class: "section-head sub", h2 { "Journeys" } }
                    div { class: "rows",
                        for j in JOURNEYS {
                            Row { key: "{j.key}", icon: Icon::Route, tone: "move", title: j.name, text: j.text,
                                value: far(j),
                                onclick: move |()| open(app, Page::Journey(j.key.into())) }
                        }
                    }
                }
                section {
                    div { class: "section-head sub", h2 { "Thirty days" } }
                    div { class: "rows",
                        for m in Move::ALL { Row { key: "{m.key()}", icon: Icon::Gym, title: m.name(), text: "A little more every day, with rest days", onclick: move |()| open(app, Page::Thirty(m.key().into())) } }
                    }
                }
            }
        }
        if let Some(c) = *ask.read() {
            Sheet { title: c.name, onclose: move |()| ask.set(None),
                p { "{c.text}" }
                p { class: "muted", "It runs for {c.days} days from today. Only you see it." }
                button { class: "button lamp full", onclick: move |_| { daily.set(|s| s.challenges.push(Taken { key: c.key.into(), from: today() })); ask.set(None); }, "Start today" }
            }
        }
    }
}

/// The badge of a finished challenge.
#[component]
pub fn Won(task: String, day: NaiveDate) -> Element {
    let Some(c) = challenges::find(&task) else { return rsx! {} };
    rsx! {
        div { class: "medal",
            Art { badge: c.badge(day) }
            b { "{c.name}" }
            span { "{day_name(day)}" }
        }
    }
}

#[component]
pub fn JourneyPage(kind: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let units = app.profile.read().units;
    let (Some(j), Some(k)) = (journeys::find(&kind), known.as_ref()) else {
        return rsx! { Head { title: "Journey" } Wait {} };
    };
    let settings = daily.settings.read();
    let from = settings.journey.as_ref().filter(|t| t.key == j.key).map(|t| t.from);
    let other =
        settings.journey.as_ref().filter(|t| t.key != j.key).and_then(|t| journeys::find(&t.key)).map(|j| j.name);
    let s = j.standing(&k.facts, from.unwrap_or(k.today), k.today);
    let share = if from.is_some() { (s.km / s.length).clamp(0.0, 1.0) } else { 0.0 };
    let path = j.path();
    let at = (share * 200.0).round() as usize;
    let line = |points: &[[f32; 2]]| {
        points
            .iter()
            .enumerate()
            .map(|(i, p)| format!("{}{:.1} {:.1}", if i == 0 { "M" } else { "L" }, p[0] * 600.0, p[1] * 220.0))
            .collect::<String>()
    };
    let here = path[at.min(200)];
    let stops: Vec<(f32, f32, bool)> = j
        .stops
        .iter()
        .map(|x| {
            let p = path[((x.km / s.length * 200.0).round() as usize).min(200)];
            (p[0] * 600.0, p[1] * 220.0, from.is_some() && x.km <= s.km)
        })
        .collect();
    rsx! {
        Head { title: j.name }
        section { class: "card",
            p { "{j.text}" }
            svg { class: "journey", view_box: "0 0 600 220", role: "img", "aria-label": "The path, {share * 100.0:.0} per cent of it is behind you",
                path { class: "way", d: line(&path) }
                if at > 0 { path { class: "gone", d: line(&path[..=at.min(200)]) } }
                for (i, (x, y, been)) in stops.into_iter().enumerate() { circle { key: "{i}", class: if been { "stop been" } else { "stop" }, cx: "{x:.1}", cy: "{y:.1}", r: "7" } }
                if from.is_some() { circle { class: "walker", cx: "{here[0] * 600.0:.1}", cy: "{here[1] * 220.0:.1}", r: "12" } }
            }
            if let Some(from) = from {
                p { b { "{units.distance_named(s.km * 1000.0)}" } " of {units.distance_named(s.length * 1000.0)}, since {day_inside(from)}" }
                p { class: "muted", "{journey_line(j, from, k, units)}" }
                button { class: "button small second", onclick: move |_| { daily.set(|s| s.journey = None); app.back(); }, if s.finished.is_some() { "End this journey" } else { "Leave this journey" } }
            } else {
                if let Some(other) = other { p { class: "muted", "You are on another journey, {other}. This one takes its place." } }
                button { class: "button lamp full", onclick: move |_| daily.set(|s| s.journey = Some(Taken { key: j.key.into(), from: today() })), "Set off today" }
                p { class: "fine", "The distance of each day moves you on, from your tracker or your steps." }
            }
        }
        section { class: "card",
            ol { class: "stops",
                for (i, x) in j.stops.iter().enumerate() {
                    li { key: "{x.km}", class: if from.is_some() && i <= s.at { "been" },
                        div { b { "{x.name}" } span { "{units.distance_named(x.km * 1000.0)}" } }
                        if from.is_some() && i <= s.at { p { "{x.text}" } }
                    }
                }
            }
        }
    }
}
