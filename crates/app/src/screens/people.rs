// SPDX-License-Identifier: Apache-2.0
//! Several people on one device, such as a family. Each has data of their own, and nobody an account.

use super::data::Data;
use crate::{
    app::Turn,
    model::{date_of, week_of, App, Screen},
    run,
    ui::{
        counted,
        icons::Icon,
        parts::{Head, Row, Sheet},
    },
};
use dioxus::prelude::*;
use paceborne_core::{units::duration, Activity};
use paceborne_store::{people, Store};
use paceborne_words::{rsx, say, t};

#[derive(Clone, PartialEq)]
struct Person {
    number: u32,
    name: String,
    /// Nothing for somebody with a lock.
    week: Option<String>,
    here: bool,
}

/// The way to the page, where there is one device with real data.
#[component]
pub fn SettingsRow() -> Element {
    let app = use_context::<App>();
    let others = use_hook(|| people::all(&app.dir()).map_or(0, |all| all.len() - 1));
    if *app.sample.read() {
        return rsx! {};
    }
    rsx! {
        Row { icon: Icon::People, title: "People on this device", text: "Such as a family, each with data of their own",
            value: if others > 0 { (others + 1).to_string() } else { String::new() }, onclick: move |()| app.open(Screen::People) }
    }
}

fn week(app: App, all: &[Activity]) -> String {
    let monday = week_of(crate::model::today());
    let these: Vec<_> = all.iter().filter(|a| date_of(a) >= monday).collect();
    if these.is_empty() {
        return t("Nothing yet this week").into();
    }
    let meters: f64 = these.iter().map(|a| a.summary.meters).sum();
    let mut text = say!("This week: {}", counted(these.len(), "activity", "activities"));
    if meters >= 100.0 {
        text = say!("{text}, {}", app.profile.peek().units.distance_named(meters));
    }
    say!("{text}, {}", duration(these.iter().map(|a| a.summary.moving_s).sum()))
}

fn look(app: App) -> Result<Vec<Person>, String> {
    let dir = app.dir();
    let now = people::now(&dir).map_err(|e| e.to_string())?;
    let read = |number| {
        if number == now {
            let name = app.profile.peek().name.clone();
            return Ok(Person { number, name, week: Some(week(app, &app.activities.peek())), here: true });
        }
        let store: Store = people::open(&dir, number).map_err(|e| e.to_string())?;
        let profile = store.profile().map_err(|e| e.to_string())?;
        let week = (!profile.lock).then(|| store.activities().map(|all| week(app, &all))).transpose();
        Ok(Person { number, name: profile.name, week: week.map_err(|e| e.to_string())?, here: false })
    };
    people::all(&dir).map_err(|e| e.to_string())?.into_iter().map(read).collect()
}

#[component]
pub fn PeoplePage() -> Element {
    let app = use_context::<App>();
    let data = use_context::<Data>();
    let turn = use_context::<Turn>();
    let mut all = use_signal(|| look(app));
    let mut adds = use_signal(|| false);
    let mut name = use_signal(String::new);
    let mut asked = use_signal(|| None::<(u32, String)>);
    let running = run::is_on(&app.live.read()) || run::is_waiting(app);
    let still = running || data.is_busy();
    let add = move |_| {
        adds.set(false);
        match people::add(&app.dir(), name.peek().trim()) {
            Ok(number) => turn.to(app, number),
            Err(e) => app.warn(say!("This did not work: {e}.")),
        }
    };
    let list = match &*all.read() {
        Ok(list) => list.clone(),
        Err(e) => {
            return rsx! {
                Head { title: "People on this device" }
                p { class: "warn-text", role: "alert", "The data of the others could not be read: {e}." }
            }
        }
    };
    rsx! {
        Head { title: "People on this device" }
        p { class: "muted", "Everybody has activities, health values, a story, friends and settings of their own. Voices, maps and music are shared. Nobody needs an account." }
        if running {
            p { class: "warn-text", "While something is being recorded, nobody else can take over." }
        }
        for p in list {
            section { key: "{p.number}", class: "card",
                h2 { if p.name.is_empty() { "Without a name" } else { "{p.name}" } }
                match &p.week {
                    Some(week) => rsx! { p { "{week}" } },
                    None => rsx! { p { class: "muted", "Has a lock and shows nothing here." } },
                }
                if p.here {
                    p { class: "fine", "Uses the app now. The name can be changed in the settings." }
                } else {
                    div { class: "pair",
                        button { class: "button second", disabled: still, onclick: move |_| turn.to(app, p.number), "Change over" }
                        // Only a person with a lock can delete what is behind it.
                        if p.week.is_some() {
                            button { class: "text-button", onclick: move |_| asked.set(Some((p.number, p.name.clone()))), "Take out" }
                        }
                    }
                }
            }
        }
        button { class: "button full", disabled: still, onclick: move |_| { name.set(String::new()); adds.set(true); }, "Add a person" }
        p { class: "fine", "Everybody who can open the app can change to the others. Whoever does not want that sets a lock under Settings: it then asks first, and this page shows no week." }
        if adds() {
            Sheet { title: "Add a person", onclose: move |()| adds.set(false),
                div { class: "form",
                    label { class: "field", span { "Name" } input { maxlength: "60", oninput: move |e| name.set(e.value()) } }
                    p { class: "fine", "The app then starts from the beginning for this person. You come back here through Settings." }
                    button { class: "button", disabled: name.read().trim().is_empty(), onclick: add, "Add and change over" }
                }
            }
        }
        if let Some((number, name)) = asked() {
            Sheet { title: if name.is_empty() { "Take out the person without a name".into() } else { say!("Take out: {name}") }, onclose: move |()| asked.set(None),
                div { class: "form",
                    p { "Everything of this person goes: activities, health values, the diary and the story. A backup made before, under Your data, could bring it back." }
                    button { class: "button bad", onclick: move |_| {
                        asked.set(None);
                        if let Err(e) = people::remove(&app.dir(), number) { app.warn(say!("This did not work: {e}.")); }
                        all.set(look(app));
                    }, "Yes, delete for good" }
                    button { class: "button second", onclick: move |_| asked.set(None), "Keep it" }
                }
            }
        }
    }
}

/// The way to the others from the page that asks for the code of one person.
#[component]
pub fn Others() -> Element {
    let app = use_context::<App>();
    let data = use_context::<Data>();
    let turn = use_context::<Turn>();
    let others = use_hook(|| has_others(app));
    let mut asked = use_signal(|| false);
    if !others || run::is_on(&app.live.read()) || data.is_busy() {
        return rsx! {};
    }
    rsx! {
        button { class: "text-button", onclick: move |_| asked.set(true), "I am somebody else" }
        if asked() {
            Sheet { title: "Who are you?", onclose: move |()| asked.set(false),
                div { class: "form",
                    for p in look(app).unwrap_or_default().into_iter().filter(|p| !p.here) {
                        button { key: "{p.number}", class: "button second", onclick: move |_| turn.to(app, p.number),
                            if p.name.is_empty() { "Without a name" } else { "{p.name}" }
                        }
                    }
                }
            }
        }
    }
}

/// Whether somebody else has data here too.
pub fn has_others(app: App) -> bool {
    !*app.sample.peek() && people::all(&app.dir()).is_ok_and(|all| all.len() > 1)
}
