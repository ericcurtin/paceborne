// SPDX-License-Identifier: Apache-2.0
//! What the first page and the Train page show of all this.

use super::{plan::SessionRow, vo2, Page, Training};
use crate::{
    model::{today, week_of, App, Screen},
    ui::{
        charts::{Bar, Bars},
        icons::{Glyph, Icon},
        parts::{Row, Segments},
    },
};
use chrono::{Days, Weekday};
use dioxus::prelude::*;
use paceborne_core::units::duration;
use paceborne_train::{
    fitness::{balance, curve, form_word},
    insight, race,
    totals::{sum, week_streak},
};
use paceborne_words::{rsx, say, Dated};

/// The session of the day, or the next one.
#[component]
pub fn PlanCard(#[props(default)] only_today: bool) -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let course = training.course.read();
    let open = move |_| app.open(Screen::Training(Page::Plan));
    let Some(plan) = &course.plan else {
        if only_today {
            return rsx! {};
        }
        return rsx! {
            div { class: "rows",
                Row { icon: Icon::Route, tone: "lamp", title: "Training plan", text: "From the first 5 km to a marathon, fitted to you", onclick: move |()| app.open(Screen::Training(Page::Plan)) }
            }
        };
    };
    let now = today();
    let here: Vec<_> = plan.on(now).filter(|s| only_today || s.is_open()).cloned().collect();
    if only_today && here.is_empty() {
        return rsx! {};
    }
    let next = if here.is_empty() { plan.next(now).cloned().into_iter().collect() } else { here };
    let week = plan.week_of(now).map(|w| say!("Week {} of {}", w.number, plan.weeks.len()));
    let week = week.unwrap_or_else(|| "The plan".into());
    rsx! {
        section {
            div { class: "section-head", style: "margin:0 0 .5rem",
                h2 { if only_today { "Today's session" } else { "{plan.setup.aim.name()}" } }
                button { class: "text-button", onclick: open, "{week}" }
            }
            div { class: "rows",
                for s in next { SessionRow { key: "{s.id}", session: s } }
            }
        }
    }
}

/// Twelve weeks by distance, time or effort.
#[component]
pub fn WeekCard() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let mut measure = use_signal(|| 0usize);
    if !training.is_ready() {
        return rsx! {
            section { class: "card waiting", p { class: "muted", "Adding up your activities\u{2026}" } }
        };
    }
    let units = app.profile.read().units;
    let entries = training.entries();
    let monday = week_of(today());
    let text = |v: f64| match *measure.read() {
        0 => units.distance_named(v),
        1 => duration(v),
        _ => format!("{v:.0}"),
    };
    let weeks: Vec<Bar> = (0..12u64)
        .rev()
        .map(|back| {
            let from = monday - Days::new(back * 7);
            let t = sum(entries.iter().filter(|e| (from..from + Days::new(7)).contains(&e.day)));
            let value = [t.meters, t.moving_s, t.effort][*measure.read()];
            Bar {
                value,
                label: if back % 3 == 0 { from.said("%-d %b") } else { String::new() },
                text: text(value),
                strong: back == 0,
            }
        })
        .collect();
    let this = weeks.last().map_or(0.0, |b| b.value);
    let before = weeks[7..11].iter().map(|b| b.value).sum::<f64>() / 4.0;
    let streak = week_streak(&entries, Weekday::Mon, today());
    rsx! {
        section { class: "card",
            Segments { label: "Measure", options: vec!["Distance".into(), "Time".into(), "Effort".into()], chosen: *measure.read(), onchange: move |i| measure.set(i) }
            div {
                p { class: "muted", "This week" }
                p { class: "big", "{text(this)}" }
                if before > 0.0 { p { class: "fine", "Four weeks before, on average: {text(before)}" } }
            }
            Bars { bars: weeks, height: 104 }
            if streak.now > 1 { p { class: "fine", "Active for {streak.now} weeks in a row." } }
        }
    }
}

#[component]
fn Tile(icon: Icon, name: String, value: String, #[props(default)] unit: String, text: String, page: Page) -> Element {
    let app = use_context::<App>();
    rsx! {
        button { class: "tile", onclick: move |_| app.open(Screen::Training(page.clone())),
            span { class: "tile-name", Glyph { icon, size: 18 } "{name}" }
            b { "{value}" if !unit.is_empty() { small { " {unit}" } } }
            span { "{text}" }
        }
    }
}

#[component]
pub fn Tiles() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    if !training.is_ready() {
        return rsx! {};
    }
    let now = today();
    let all = training.all.read();
    let loads = insight::loads(&all);
    let first = loads.keys().next().copied();
    let state = first.and_then(|f| curve(&loads, &Default::default(), f, now, now).last().copied());
    let load = balance(&loads, now);
    let runs = vo2::of(&all);
    let tracked = vo2::given(app);
    let oxygen = paceborne_train::vo2::current(&runs, now)
        .map(|v| (v, "Estimate from your runs".to_string()))
        .or_else(|| vo2::latest(&tracked).map(|g| (g.value, say!("From {}", g.origin))));
    let five = race::predict(&insight::shown(&all), 5000.0, now);
    rsx! {
        div { class: "tiles",
            if let Some(d) = state {
                Tile { icon: Icon::Pulse, name: "Form", value: form_word(&d), text: "Fitness {d.fitness:.0}, fatigue {d.fatigue:.0}", page: Page::Fitness }
                Tile { icon: Icon::Flame, name: "Training load", value: "{load.week:.0}", text: "Usual week: {load.usual:.0}", page: Page::Fitness }
            }
            if let Some((v, from)) = oxygen {
                Tile { icon: Icon::Lungs, name: "VO₂ max", value: "{v:.0}", text: from, page: Page::Vo2 }
            }
            if let Some(p) = five {
                Tile { icon: Icon::Clock, name: "5 km", value: paceborne_train::race::rough(p.likely), text: "What you could run now", page: Page::Races }
            }
        }
    }
}

/// The ways on from here. Before the `first` activity, those that would be empty are left out.
#[component]
pub fn Links(#[props(default)] first: bool) -> Element {
    let app = use_context::<App>();
    let open = move |page: Page| app.open(Screen::Training(page));
    rsx! {
        div { class: "rows",
            Row { icon: Icon::Gym, title: "Workouts", text: "Strength, stretching and yoga with a moving figure", onclick: move |()| app.open(Screen::Daily(crate::screens::daily::Page::Workouts)) }
            crate::screens::routes::RoutesRow {}
            if !first {
                Row { icon: Icon::Clock, title: "Records", text: "Best times, longest and highest", onclick: move |()| open(Page::Records) }
                Row { icon: Icon::Run, title: "Race times", text: "From 5 km to the marathon", onclick: move |()| open(Page::Races) }
            }
            Row { icon: Icon::Heart, title: "Zones", text: "Heart rate, pace and power", onclick: move |()| open(Page::Zones) }
            if !first {
                Row { icon: Icon::Today, title: "Training log", text: "Weeks, months and years", onclick: move |()| open(Page::Log) }
                Row { icon: Icon::Ask, title: "Ask about your data", text: "How far, how fast, how you slept, in your own words", onclick: move |()| open(Page::Ask) }
            }
            Row { icon: Icon::Steps, title: "Gear", text: "Shoes and bikes, and how far they went", onclick: move |()| app.open(Screen::Gear) }
        }
    }
}
