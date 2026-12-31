// SPDX-License-Identifier: Apache-2.0
//! A season of the story that several people run together: one runs a mission, and the others hear
//! what happened.

use super::{open, use_ask, view, Face, Page};
use crate::{
    model::{App, Screen},
    ui::{
        counted,
        icons::{Glyph, Icon},
    },
};
use dioxus::prelude::*;
use paceborne_social::*;
use paceborne_story::{format::Mission, library::library};
use std::collections::BTreeMap;

/// The titles of missions that this app knows.
pub fn titles(missions: &[String]) -> Vec<String> {
    missions.iter().filter_map(|id| Some(library().mission(id)?.title.clone())).collect()
}

/// The first mission that nobody ran. Whoever is on a run already cannot be seen from here.
fn next<'a>(missions: &'a [String], told: &BTreeMap<String, Told>) -> Option<&'a String> {
    missions.iter().find(|id| !told.contains_key(*id))
}

#[component]
pub fn Telling(challenge: Challenge) -> Element {
    let app = use_context::<App>();
    let id = challenge.id.clone();
    let got = use_ask(move || GetTold { id: id.clone() });
    let told: BTreeMap<String, Told> = match view(got) {
        Ok(all) => all.into_iter().map(|t| (t.mission.clone(), t)).collect(),
        Err(wait) => return wait,
    };
    let now = paceborne_tracker::link::now_ms();
    let running = challenge.joined && (challenge.from_ms..challenge.to_ms).contains(&now);
    let all = challenge.missions.len();
    let next = next(&challenge.missions, &told).and_then(|id| library().mission(id));
    let ran: Vec<(&'static Mission, Told)> = challenge
        .missions
        .iter()
        .rev()
        .filter_map(|id| Some((library().mission(id)?, told.get(id)?.clone())))
        .collect();
    let part = told.len() as f64 / all.max(1) as f64 * 100.0;
    rsx! {
        section { class: "card form",
            p { class: "big", "{told.len()}" small { " of {counted(all, \"mission\", \"missions\")}" } }
            div { class: "meter", role: "img", "aria-label": "{part:.0} percent", i { style: "width:{part:.1}%" } }
            if let Some(m) = next {
                p { "Nobody has run \u{201c}{m.title}\u{201d} yet. It is number {m.number} and takes {m.minutes} minutes." }
                if running { button { class: "button full", onclick: move |_| app.open(Screen::Start(Some(m.id.clone()))), Glyph { icon: Icon::Go, size: 20 } "Run it for all" } }
            } else {
                p { "The whole season is told." }
            }
        }
        if !ran.is_empty() {
            ol { class: "rows",
                for (m, by) in ran { ToldRow { key: "{m.id}", mission: m.id.clone(), title: m.title.clone(), number: m.number, by } }
            }
        }
    }
}

/// A press opens the mission, which can then be heard and read without a run of one's own.
#[component]
fn ToldRow(mission: String, title: String, number: u32, by: Told) -> Element {
    let app = use_context::<App>();
    let (mine, item) = (app.story.read().is_done(&mission), by.item.clone());
    rsx! {
        li { class: "told",
            button { class: "row", onclick: move |_| {
                    if !app.story.peek().knows(&mission) {
                        app.set_story(|s| { s.told.insert(mission.clone()); });
                    }
                    app.open(Screen::Mission(mission.clone()));
                },
                Face { person: by.by.clone() }
                span { class: "row-text", b { "{number}. {title}" }
                    span { if by.by.me { "You ran it" } else if mine { "{by.by.shown} ran it, and so did you" } else { "{by.by.shown} ran it. Hear what happened" } }
                }
            }
            button { class: "icon-button", "aria-label": "The run of {by.by.shown}", onclick: move |_| open(app, Page::Item(item.clone())), Glyph { icon: Icon::Route, size: 20 } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_gap_comes_next() {
        let missions: Vec<String> = library().season(1).take(3).map(|m| m.id.clone()).collect();
        let mut told = BTreeMap::new();
        assert_eq!(next(&missions, &told), Some(&missions[0]));
        for i in [0, 2] {
            told.insert(missions[i].clone(), Told::default());
        }
        assert_eq!(next(&missions, &told), Some(&missions[1]));
        told.insert(missions[1].clone(), Told::default());
        assert_eq!(next(&missions, &told), None);
        assert_eq!(titles(&["unknown".into(), missions[0].clone()]).len(), 1);
    }
}
