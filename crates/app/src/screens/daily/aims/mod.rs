// SPDX-License-Identifier: Apache-2.0
//! Goals, the level, badges, challenges and the look back.

use super::{
    data::{number, Daily},
    known::Known,
    open,
    parts::{Choice, Field, Wait, Why},
    voice, Page,
};
use crate::{
    model::{today, App},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Sheet, Stat, Switch},
    },
};
use badges::Medal;
use chrono::Weekday;
use dioxus::prelude::*;
use paceborne_core::{units::count, Units};
use paceborne_drive::{
    badges as medals,
    goals::{suggest, Every, Goal},
    journeys,
    levels::{self, level},
    thirty, What,
};
use paceborne_words::{rsx, say};

pub mod badges;
pub mod beat;
pub mod challenges;
pub mod recap;
pub mod tale;
pub mod targets;
pub mod thirty_days;

/// The app counts weeks from Monday.
pub const WEEK: Weekday = Weekday::Mon;

const KINDS: [What; 13] = [
    What::Steps,
    What::Active,
    What::Sleep,
    What::Water,
    What::Distance,
    What::Floors,
    What::Energy,
    What::Activities,
    What::Meters,
    What::Minutes,
    What::Calm,
    What::Sets,
    What::Missions,
];
const TIMES: [Every; 4] = [Every::Day, Every::Week, Every::Month, Every::Year];

/// The unit in which somebody types a goal, and how much of the stored value it is.
fn unit(what: What, units: Units) -> (&'static str, f64) {
    match what {
        What::Distance | What::Meters if units == Units::Imperial => ("mi", 1609.344),
        What::Distance | What::Meters => ("km", 1000.0),
        What::Sleep | What::Minutes => ("hours", 60.0),
        What::Water => ("litres", 1000.0),
        What::Active | What::Calm => ("minutes", 1.0),
        What::Ascent => ("metres", 1.0),
        _ => ("", 1.0),
    }
}

/// `12 days in a row`
pub fn row_text(n: u32, every: Every) -> String {
    let (one, more) = match every {
        Every::Day => ("day", "days"),
        Every::Week => ("week", "weeks"),
        Every::Month => ("month", "months"),
        Every::Year => ("year", "years"),
    };
    say!("{n} {} in a row", if n == 1 { one } else { more })
}

/// Says when a goal is reached or a badge is earned, once.
pub fn celebrate(app: App, settings: &super::settings::Settings, old: &Known, new: &Known) {
    if old.today != new.today {
        return;
    }
    let units = app.profile.peek().units;
    let cheer = |text: String| {
        app.cheer(text);
        if settings.cheer {
            voice::cheer();
        }
    };
    for g in &settings.goals {
        let done = |k: &Known| g.progress(&k.facts, WEEK, k.today).done;
        if let Some(text) = g.celebrate(done(old), done(new), units) {
            return cheer(text);
        }
    }
    let had = medals::earned(&old.facts, old.today);
    let fresh = medals::earned(&new.facts, new.today)
        .into_iter()
        .find(|b| b.earned == Some(new.today) && !had.iter().any(|h| h.key == b.key && h.level == b.level));
    if let Some(b) = fresh {
        cheer(say!("A new badge: {}", b.name));
    }
}

#[component]
pub fn AimsPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let settings = daily.settings.read();
    let units = app.profile.read().units;
    let mut edit = use_signal(|| None::<Option<usize>>);
    let Some(k) = known.as_ref() else {
        return rsx! { Head { title: "Goals and badges" } Wait {} };
    };
    let l = level(&k.facts, k.today);
    let earned = medals::earned(&k.facts, k.today);
    let near = medals::next(&k.facts, k.today);
    let running = challenges::running(&settings.challenges, k);
    let journey = settings.journey.as_ref().and_then(|t| Some((journeys::find(&t.key)?, t.from)));
    rsx! {
        Head { title: "Goals and badges" }
        button { class: "card press level", onclick: move |_| open(app, Page::Level),
            b { class: "level-number", "{l.level}" }
            div {
                b { "Level {l.level}" }
                div { class: "meter", "aria-hidden": "true", i { style: "width:{l.into / l.needs * 100.0:.0}%" } }
                span { class: "muted", "{count((l.needs - l.into) as i64)} points to level {l.level + 1}" }
            }
            Glyph { icon: Icon::Next, size: 20 }
        }
        div { class: "columns",
            div {
                section {
                    div { class: "section-head sub", h2 { "Goals" }
                        button { class: "icon-button", "aria-label": "Add a goal", onclick: move |_| edit.set(Some(None)), Glyph { icon: Icon::Plus } }
                    }
                    if settings.goals.is_empty() {
                        div { class: "card", Empty { icon: Icon::Flame, title: "No goal yet", text: "Choose what you want to do each day, week, month or year. Days off are part of it.",
                            button { class: "button lamp", onclick: move |_| edit.set(Some(None)), "Add a goal" } } }
                    } else {
                        div { class: "rows", for (i, g) in settings.goals.iter().enumerate() { GoalRow { key: "{i}{g.target}", goal: g.clone(), onclick: move |()| edit.set(Some(Some(i))) } } }
                        div { class: "rows", Switch { title: "A sound when a goal is reached", text: "Two soft tones, while the app is open", on: settings.cheer, onchange: move |on| {
                            daily.set(|s| s.cheer = on);
                            if on { voice::cheer(); }
                        } } }
                        Why { topic: "streak", text: "How days in a row are counted" }
                    }
                }
                targets::Targets {}
                section {
                    div { class: "section-head sub", h2 { "Your own bests" } button { class: "text-button", onclick: move |_| open(app, Page::Beat), "Choose" } }
                    beat::BeatRows { onopen: move |()| open(app, Page::Beat) }
                }
                section {
                    div { class: "section-head sub", h2 { "Look back" } }
                    div { class: "rows",
                        Row { icon: Icon::Clock, title: "Week, month and year", text: "What you did, what changed and your best days", onclick: move |()| open(app, Page::Recap) }
                    }
                }
            }
            div {
                section {
                    div { class: "section-head sub", h2 { "Badges" } button { class: "text-button", onclick: move |_| open(app, Page::Badges), "All {medals::all(&k.facts, k.today).len()}" } }
                    div { class: "card",
                        if earned.is_empty() { p { class: "muted", "None yet. The first ones are near." } }
                        div { class: "medals latest", for b in earned.into_iter().take(4) { Medal { key: "{b.key}{b.level}", badge: b, units } } }
                        if let Some(b) = near.first() { p { class: "muted", "Next: {b.name}, {b.text(units)}. You have {b.share() * 100.0:.0} per cent of it." } }
                    }
                }
                section {
                    div { class: "section-head sub", h2 { "Challenges" } button { class: "text-button", onclick: move |_| open(app, Page::Challenges), "Choose" } }
                    div { class: "rows",
                        for r in running { {r.row(app, units)} }
                        if let Some((j, from)) = journey {
                            Row { icon: Icon::Route, tone: "move", title: j.name, text: challenges::journey_line(j, from, k, units), onclick: move |()| open(app, Page::Journey(j.key.into())) }
                        } else {
                            Row { icon: Icon::Route, tone: "move", title: "Go on a journey", text: "Your steps move you through made-up country", onclick: move |()| open(app, Page::Challenges) }
                        }
                        tale::TaleRow {}
                        for m in thirty::Move::ALL {
                            if let Some(t) = thirty_days::taken(&settings.challenges, m) { Row { key: "{m.key()}", icon: Icon::Gym, title: "Thirty days of {m.name().to_lowercase()}", text: thirty_days::line(&t), onclick: move |()| open(app, Page::Thirty(m.key().into())) } }
                        }
                    }
                }
            }
        }
        if let Some(which) = *edit.read() {
            GoalSheet { at: which, onclose: move |()| edit.set(None) }
        }
    }
}

/// The goals on the first page, and the way to all of it.
#[component]
pub fn Strip() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let goals = daily.settings.read().goals.clone();
    let Some(k) = known.as_ref() else { return rsx! {} };
    let l = level(&k.facts, k.today).level;
    let left = goals.len().saturating_sub(3);
    rsx! {
        div { class: "section-head", h2 { "Goals" } button { class: "text-button", onclick: move |_| open(app, Page::Aims), "Level {l}" } }
        div { class: "rows",
            for (i, g) in goals.into_iter().take(3).enumerate() { GoalRow { key: "{i}", goal: g, onclick: move |()| open(app, Page::Aims) } }
            Row { icon: Icon::Flame, tone: "lamp", title: "Goals and badges", text: if left > 0 { say!("{left} more goals, challenges and the look back") } else { "Challenges, journeys and the look back".into() }, onclick: move |()| open(app, Page::Aims) }
        }
    }
}

#[component]
pub fn GoalRow(goal: Goal, onclick: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let units = app.profile.read().units;
    let Some(k) = known.as_ref() else { return rsx! {} };
    let p = goal.progress(&k.facts, WEEK, k.today);
    let s = goal.streak(&k.facts, WEEK, k.today);
    let text = if goal.is_blind(&k.facts) {
        "No such value has arrived yet from a tracker or another app.".to_string()
    } else {
        goal.text(&p, units)
    };
    rsx! {
        button { class: "row goal", onclick: move |_| onclick.call(()),
            span { class: "row-text",
                b { "{goal.what.text(goal.target, units)} {goal.every.name()}" }
                span { "{goal.what.name()}. {text}" }
                span { class: "meter", "aria-hidden": "true", i { class: if p.is_reached() { "full" }, style: "width:{p.share * 100.0:.0}%" } }
                if s.now > 1 { span { "{row_text(s.now, goal.every)}" if s.longest > s.now { ", {s.longest} at most" } } }
            }
            if p.is_reached() { span { class: "done-mark", Glyph { icon: Icon::Check, size: 24 } } }
        }
    }
}

#[component]
fn GoalSheet(at: Option<usize>, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let units = app.profile.read().units;
    let old = use_hook(|| at.and_then(|i| daily.settings.peek().goals.get(i).cloned()));
    let mut what = use_signal(|| old.as_ref().and_then(|g| KINDS.iter().position(|k| *k == g.what)).unwrap_or(0));
    let mut every = use_signal(|| old.as_ref().and_then(|g| TIMES.iter().position(|t| *t == g.every)).unwrap_or(0));
    let shown = move |v: f64, w: What| format!("{}", (v / unit(w, units).1 * 100.0).round() / 100.0);
    let mut target = use_signal(|| old.as_ref().map(|g| shown(g.target, g.what)).unwrap_or_default());
    let idea = {
        let known = daily.known.read();
        known.as_ref().and_then(|k| suggest(&k.facts, KINDS[*what.read()], TIMES[*every.read()], WEEK, today()))
    };
    let save = move |_| {
        let w = KINDS[*what.peek()];
        let Some(v) = number(&target.peek()).filter(|v| *v > 0.0) else {
            return app.warn("Enter a number above zero.");
        };
        let goal = Goal { what: w, every: TIMES[*every.peek()], target: v * unit(w, units).1 };
        // The first goal for steps is also the one on the first page.
        if goal.what == What::Steps && goal.every == Every::Day {
            app.set(|p| p.goals.steps = goal.target.round().clamp(100.0, 100_000.0) as u32);
        }
        if goal.what == What::Active && goal.every == Every::Week {
            app.set(|p| p.goals.active_minutes_week = goal.target.round().clamp(10.0, 5000.0) as u32);
        }
        daily.set(|s| match at {
            Some(i) if i < s.goals.len() => s.goals[i] = goal,
            _ => {
                s.goals.retain(|g| (g.what, g.every) != (goal.what, goal.every));
                s.goals.push(goal);
            }
        });
        onclose.call(());
    };
    let name = unit(KINDS[*what.read()], units).0;
    rsx! {
        Sheet { title: if at.is_some() { "Change the goal" } else { "A new goal" }, onclose,
            Choice { label: "What", options: KINDS.iter().map(|k| k.name().to_string()).collect::<Vec<_>>(), chosen: Some(*what.read()), onchange: move |i| { what.set(i); target.set(String::new()); } }
            Segments { label: "How often", options: ["Day", "Week", "Month", "Year"].map(String::from).to_vec(), chosen: *every.read(), onchange: move |i| { every.set(i); target.set(String::new()); } }
            Field { label: "Goal", unit: name, number: true, value: target }
            if let Some(v) = idea {
                button { class: "text-button", onclick: move |_| target.set(shown(v, KINDS[*what.peek()])), "Take {KINDS[*what.read()].text(v, units)}: " if TIMES[*every.read()] == Every::Year { "about as much as in your last years" } else { "you reached that in four of ten of the last times" } }
            } else { p { class: "fine", "There are not enough values yet for a suggestion." } }
            div { class: "actions",
                if let Some(i) = at { button { class: "button bad", onclick: move |_| { daily.set(|s| if i < s.goals.len() { s.goals.remove(i); }); onclose.call(()); }, "Delete" } }
                button { class: "button lamp", onclick: save, "Save" }
            }
        }
    }
}

#[component]
pub fn LevelPage() -> Element {
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let Some(k) = known.as_ref() else {
        return rsx! { Head { title: "Level" } Wait {} };
    };
    let l = level(&k.facts, k.today);
    rsx! {
        Head { title: "Level {l.level}" }
        section { class: "card",
            dl { class: "stats",
                Stat { name: "Points", value: count(l.points as i64) }
                Stat { name: "Today", value: "{levels::points(&k.facts, k.today):.0}" }
                Stat { name: "To level {l.level + 1}", value: count((l.needs - l.into) as i64) }
            }
            div { class: "meter", "aria-hidden": "true", i { style: "width:{l.into / l.needs * 100.0:.0}%" } }
        }
        section { class: "card",
            h2 { "How points come" }
            ul { class: "plain-list sets",
                for r in levels::RULES { li { key: "{r.text}", b { "{r.text}" } span { "{r.most:.0} a day at most" } } }
                li { b { "{levels::NIGHT_TEXT}" } }
            }
            p { class: "muted", "Each day has a limit, so more is not always better. Every level takes 100 points more than the one before. Points come only from what is on this device." }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_drive::challenges as tasks;

    #[test]
    fn days_in_a_row() {
        assert_eq!(
            (row_text(1, Every::Day), row_text(3, Every::Week)),
            ("1 day in a row".into(), "3 weeks in a row".into())
        );
    }

    #[test]
    fn units_of_goals() {
        assert_eq!(unit(What::Meters, Units::Metric), ("km", 1000.0));
        assert_eq!(unit(What::Sleep, Units::Imperial), ("hours", 60.0));
        assert!(tasks::CHALLENGES.iter().all(|c| tasks::find(c.key).is_some()));
    }
}
