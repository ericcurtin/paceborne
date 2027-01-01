// SPDX-License-Identifier: Apache-2.0
//! The coach: advice from rules on this device, with the numbers behind it.

use super::{
    data::Daily,
    known::Known,
    open,
    parts::{Choice, Wait},
    Page,
};
use crate::{
    model::{today, App, Screen},
    screens::{training::Training, weather},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Sheet, Switch},
    },
};
use chrono::Days;
use dioxus::prelude::*;
use paceborne_coach::{
    advice::{Known as Told, Muted},
    advise, notes, Action, Advice,
};
use paceborne_core::{units::duration, Sport};
use paceborne_diary::mood;
use paceborne_train::{plan::Session, weather::SOURCE};
use paceborne_words::{rsx, t};

/// The training that the plan still has for today.
fn planned(day: chrono::NaiveDate) -> Option<Session> {
    let training = try_consume_context::<Training>()?;
    let course = training.course.read();
    let found = course.plan.as_ref()?.on(day).find(|s| s.is_open()).cloned();
    found
}

/// Calls `ask` with everything that the rules may look at.
pub fn told<T>(daily: Daily, k: &Known, ask: impl FnOnce(&Told) -> T) -> T {
    let settings = daily.settings.read();
    let diary = daily.diary.read();
    let drinks = diary.entries.iter().any(|e| e.day() == k.today && matches!(e.item, paceborne_diary::Item::Water(_)));
    let hard = planned(k.today).filter(|s| s.kind.is_hard()).map(|s| s.kind.name().to_lowercase());
    ask(&Told {
        today: k.today,
        minute: k.minute,
        facts: &k.facts,
        loads: &k.loads,
        readiness: k.readiness.get(&k.today),
        together: k.together.get(&k.today),
        sleep_debt: k.debt.value,
        bed_spread: k.spread,
        tension: k.tension.get(&k.today),
        low_mood: mood::is_low(&diary.entries, k.today),
        hard_today: hard.as_deref(),
        water_goal: drinks.then_some(settings.water_ml.unwrap_or(2000.0)),
    })
}

/// What the button under an advice says and does.
fn action(app: App, a: Action) -> Option<(&'static str, EventHandler<()>)> {
    let go = |screen: Screen| EventHandler::new(move |()| app.open(screen.clone()));
    Some(match a {
        Action::None => return None,
        Action::EasyRun => ("Start an easy run", go(Screen::Start)),
        Action::Walk => (
            "Start a walk",
            EventHandler::new(move |()| {
                app.set(|p| p.last_sport = Sport::Walk);
                app.open(Screen::Start);
            }),
        ),
        Action::ChangePlan => ("Look at the plan", go(Screen::Train)),
        Action::Strength => ("Choose a workout", go(Screen::Daily(Page::Workouts))),
        Action::Breathe => ("Breathe for a minute", go(Screen::Daily(Page::Calm))),
        Action::Bedtime => ("Look at your sleep", go(Screen::Sleep)),
        Action::Drink => ("Write down a drink", go(Screen::Daily(Page::Water))),
    })
}

#[component]
pub fn CoachPage() -> Element {
    let daily = use_context::<Daily>();
    if *daily.settled.read() {
        rsx! { Whole {} }
    } else {
        rsx! { Head { title: "Coach" } Wait {} }
    }
}

#[component]
fn Whole() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let settings = daily.settings.read();
    let units = app.profile.read().units;
    let scales = app.profile.read().scales(false);
    let name = app.profile.read().name.clone();
    let Some(k) = known.as_ref() else {
        return rsx! { Head { title: "Coach" } Wait {} };
    };
    let forecast = weather::use_forecast();
    let mut choosing = use_signal(|| false);
    let wanted = settings.notes;
    let bed = (settings.wake.is_some() || !k.nights.is_empty()).then(|| k.bedtime.lights_out.rem_euclid(1440.0) as u32);
    let late = k.minute >= 18 * 60;
    let plan = planned(k.today).map(|s| format!("{}, {}", s.kind.name(), duration(s.minutes * 60.0)));
    let [morning, afternoon, hello] = [t("Good morning"), t("Good afternoon"), t("Hello")];
    let (note, list) = told(daily, k, |t| {
        let mut note = if late {
            notes::evening(t, &settings.goals, bed, units)
        } else {
            notes::morning(t, plan.as_deref(), Some(name.trim()).filter(|n| !n.is_empty()))
        };
        if (12 * 60..18 * 60).contains(&k.minute) {
            note.title = note.title.replace(morning, afternoon);
        }
        if k.minute < 4 * 60 {
            note.title = note.title.replace(morning, hello);
        }
        let list = advise(t, &settings.muted, 5);
        // The card below says it already.
        note.lines.retain(|line| list.iter().all(|a| a.text != *line));
        (note, list)
    });
    let greets = !note.lines.is_empty() && if late { wanted.evening } else { wanted.morning };
    let trained = k.facts.entries.iter().rfind(|e| wanted.after && e.day == k.today && e.moving_s >= 300.0);
    let after = trained.map(|e| (e.id.clone(), e.sport, told(daily, k, |t| notes::after(t, e, units))));
    let forecast = forecast.read();
    let (outside, name) = if late { (k.today + Days::new(1), "Tomorrow") } else { (k.today, "Outside today") };
    let outside = forecast.days.iter().find(|d| d.day == outside);
    let quiet = settings.muted.values().filter(|until| **until >= k.today).count();
    rsx! {
        Head { title: "Coach" }
        div { class: "columns",
            div {
                if greets || outside.is_some() {
                    section { class: "card",
                        if greets {
                            h2 { "{note.title}" }
                            ul { class: "plain-list tight", for (i, line) in note.lines.iter().enumerate() { li { key: "{i}", "{line}" } } }
                        }
                        if let Some(d) = outside {
                            p { "{name}: {d.text(scales)}." if let Some(care) = d.care() { " {care}" } }
                            p { class: "fine", "From a weather model for the area of your last outdoor activity. Weather data by {SOURCE}, CC BY 4.0." }
                        } else if let Some(why) = forecast.missing {
                            p { class: "fine", "{why}" }
                        }
                    }
                }
                if let Some((id, sport, note)) = after {
                    section { class: "card",
                        h2 { "{note.title}: {sport.name()}" }
                        ul { class: "plain-list tight", for (i, line) in note.lines.iter().enumerate() { li { key: "{i}", "{line}" } } }
                        div { class: "head-actions", button { class: "button small", onclick: move |_| app.open(Screen::Activity(id.clone())), "Look at it" } }
                    }
                }
                if list.is_empty() {
                    div { class: "card", Empty { icon: Icon::Check, title: "Nothing to change", text: "None of the rules has something to say today. Go on as you do." } }
                }
                for a in list { AdviceCard { key: "{a.key}", advice: a } }
                div { class: "rows",
                    Row { icon: Icon::Ask, title: "Ask about your data", text: "Training, sleep and health records, answered on this device", onclick: move |()| app.open(Screen::Training(crate::screens::training::Page::Ask)) }
                    Row { icon: Icon::Link, title: "What goes together", text: "Sleep, training, food and mood", onclick: move |()| open(app, Page::Pairs) }
                    Row { icon: Icon::Info, title: "What the coach should know", text: if settings.memory.talked { "Your wishes, what to be careful with and your gear" } else { "Three questions to start with" }, onclick: move |()| open(app, Page::Talk) }
                }
            }
            div {
                section { class: "card",
                    h2 { "How it works" }
                    p { class: "muted", "The advice comes from fixed rules on this device. No text is made up, your values stay here, and each piece shows the numbers and the rule behind it. It knows only what is measured: if you feel different, trust that." }
                    if quiet > 0 { button { class: "button small second", onclick: move |_| daily.set(|s| s.muted.clear()), "Show the {quiet} hidden again" } }
                }
                div { class: "rows",
                    weather::DaySetting {}
                    Row { icon: Icon::Bell, title: "Notes", text: "In the morning, after a training and in the evening", onclick: move |()| choosing.set(true) }
                    Row { icon: Icon::Edit, title: "Ask a language model", text: if settings.chat.on { "On, at an address that you entered" } else { "Off. Only with an address of your own" }, onclick: move |()| open(app, Page::Chat) }
                    Row { icon: Icon::Link, title: "Other assistants", text: if settings.open.on { "Open for programs on this device" } else { "Closed. A program on this device could ask for values that you tick" }, onclick: move |()| open(app, Page::Open) }
                    Row { icon: Icon::Clock, title: "Reminders", text: "Bed, training, water and more", onclick: move |()| open(app, Page::Reminders) }
                }
            }
        }
        if *choosing.read() {
            Sheet { title: "Notes", onclose: move |()| choosing.set(false),
                div { class: "rows",
                    Switch { title: "Morning", text: "The night, how ready you are and the plan", on: wanted.morning, onchange: move |on| daily.set(|s| s.notes.morning = on) }
                    Switch { title: "After a training", text: "What stands out, on the same day", on: wanted.after, onchange: move |on| daily.set(|s| s.notes.after = on) }
                    Switch { title: "Evening", text: "The day in a few numbers and when to sleep", on: wanted.evening, onchange: move |on| daily.set(|s| s.notes.evening = on) }
                }
            }
        }
        p { class: "fine", "Not medical advice. See a doctor with pain, chest tightness, fainting or anything that worries you." }
    }
}

#[component]
pub fn AdviceCard(advice: Advice, #[props(default)] short: bool) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut why = use_signal(|| false);
    let mut hide = use_signal(|| false);
    let key = advice.key;
    let act = action(app, advice.action);
    let mute = move |days: u64| {
        daily.set(|s| {
            s.muted.insert(key.into(), today() + Days::new(days));
        });
        hide.set(false);
    };
    rsx! {
        section { class: "card advice",
            h2 { "{advice.title}" }
            p { "{advice.text}" }
            if *why.read() {
                div { class: "because",
                    h3 { "Because" }
                    ul { for (i, b) in advice.because.iter().enumerate() { li { key: "{i}", "{b}" } } }
                    p { class: "fine", "{advice.rule}" }
                }
            }
            div { class: "head-actions",
                if let Some((text, go)) = act { button { class: "button small", onclick: move |_| go.call(()), "{text}" } }
                button { class: "text-button", "aria-expanded": "{why}", onclick: move |_| why.toggle(), if *why.read() { "Less" } else { "Why?" } }
                if !short { button { class: "icon-button", "aria-label": "Hide this advice", onclick: move |_| hide.set(true), Glyph { icon: Icon::Close, size: 20 } } }
            }
        }
        if *hide.read() {
            Sheet { title: "Hide this advice", onclose: move |()| hide.set(false),
                p { class: "muted", "For how long?" }
                Choice { label: "For how long", options: ["Today", "A week", "A month", "A year"].map(String::from).to_vec(), chosen: None,
                    onchange: { let mut mute = mute; move |i: usize| mute([0, 7, 30, 365][i]) } }
            }
        }
    }
}

#[component]
fn Title() -> Element {
    let app = use_context::<App>();
    rsx! {
        div { class: "section-head", h2 { "Coach" } button { class: "text-button", onclick: move |_| open(app, Page::Coach), "More" } }
    }
}

/// The most important advice on the first page, or nothing.
#[component]
pub fn CoachCard() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let Some(k) = known.as_ref().filter(|_| *daily.settled.read()) else {
        if !app.has_health() && app.activities.read().is_empty() {
            return rsx! {};
        }
        // Keeps the place, so that nothing jumps when the advice arrives.
        return rsx! {
            Title {}
            section { class: "card advice is-coming", role: "status", p { class: "muted", "Looking at your days\u{2026}" } }
        };
    };
    let muted: Muted = daily.settings.read().muted.clone();
    let list = told(daily, k, |t| advise(t, &muted, 1));
    let Some(a) = list.into_iter().next() else { return rsx! {} };
    rsx! {
        Title {}
        AdviceCard { advice: a, short: true }
    }
}
