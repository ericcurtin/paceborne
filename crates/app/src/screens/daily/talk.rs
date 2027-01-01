// SPDX-License-Identifier: Apache-2.0
//! The first talk of the coach: what somebody wants, what to be careful with and what is there. Every
//! answer is optional, is shown afterwards and can be deleted.

use super::{data::Daily, open, parts::Field, Page};
use crate::{
    model::App,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Row},
    },
};
use dioxus::prelude::*;
use paceborne_drive::{
    goals::{Every, Goal},
    What,
};
use paceborne_gym::Gear;
use paceborne_words::rsx;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Wish {
    Move,
    Run,
    Strong,
    Sleep,
    Calm,
}

impl Wish {
    pub const ALL: [Wish; 5] = [Wish::Move, Wish::Run, Wish::Strong, Wish::Sleep, Wish::Calm];

    pub fn name(self) -> &'static str {
        match self {
            Wish::Move => "Move more every day",
            Wish::Run => "Run or walk regularly",
            Wish::Strong => "Get stronger",
            Wish::Sleep => "Sleep better",
            Wish::Calm => "Be calmer",
        }
    }

    /// A first goal, low enough to reach, and why it is that one.
    pub fn goal(self) -> (Goal, &'static str) {
        let (what, every, target, why) = match self {
            Wish::Move => (
                What::Steps,
                Every::Day,
                7000.0,
                "7000 steps a day. In large studies people with that many were ill less often than people with few.",
            ),
            Wish::Run => {
                (What::Activities, Every::Week, 3.0, "Three activities a week leave a day of rest between them.")
            }
            Wish::Strong => (
                What::Sets,
                Every::Week,
                20.0,
                "20 sets a week are two short workouts. Public advice is two days a week.",
            ),
            Wish::Sleep => (What::Sleep, Every::Day, 420.0, "Seven hours are the least that is advised for adults."),
            Wish::Calm => (What::Calm, Every::Week, 30.0, "30 minutes a week are five minutes on most days."),
        };
        (Goal { what, every, target }, why)
    }
}

/// What the coach remembers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub wishes: BTreeSet<Wish>,
    /// In somebody's own words, such as a sore knee.
    pub careful: Vec<String>,
    pub talked: bool,
}

/// Goals for the wishes that are not there yet.
fn missing(wishes: &BTreeSet<Wish>, goals: &[Goal]) -> Vec<(Goal, &'static str)> {
    wishes
        .iter()
        .map(|w| w.goal())
        .filter(|(g, _)| goals.iter().all(|old| (old.what, old.every) != (g.what, g.every)))
        .collect()
}

/// The things to be careful with, above a workout.
#[component]
pub fn Careful() -> Element {
    let daily = use_context::<Daily>();
    let app = use_context::<App>();
    let list = daily.settings.read().memory.careful.clone();
    if list.is_empty() {
        return rsx! {};
    }
    rsx! {
        button { class: "card press aside", onclick: move |_| open(app, Page::Talk),
            Glyph { icon: Icon::Info, size: 20 }
            p { "You wrote: {list.join(\", \")}. Leave out or change what hurts." }
        }
    }
}

#[component]
pub fn TalkPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut text = use_signal(String::new);
    let s = daily.settings.read();
    let memory = s.memory.clone();
    let have = s.gear.clone();
    let goals = missing(&memory.wishes, &s.goals);
    let mut add = move || {
        let new = text.peek().trim().to_string();
        if !new.is_empty() {
            daily.set(|s| {
                if !s.memory.careful.contains(&new) {
                    s.memory.careful.push(new)
                }
            });
            text.set(String::new());
        }
    };
    rsx! {
        Head { title: "What the coach should know" }
        section { class: "card",
            h2 { "What do you want?" }
            div { class: "words", role: "group", "aria-label": "What do you want",
                for w in Wish::ALL {
                    button { key: "{w.name()}", class: "chip", "aria-pressed": "{memory.wishes.contains(&w)}", onclick: move |_| daily.set(|s| { s.memory.talked = true; if !s.memory.wishes.remove(&w) { s.memory.wishes.insert(w); } }), "{w.name()}" }
                }
            }
            if !goals.is_empty() {
                div { class: "because",
                    h3 { "A goal to start with" }
                    ul { for (g, why) in goals.iter() { li { key: "{g.what:?}", "{why}" } } }
                }
                button { class: "button small", onclick: move |_| {
                    daily.set(|s| { let new = missing(&s.memory.wishes, &s.goals); s.goals.extend(new.into_iter().map(|(g, _)| g)); });
                    app.say("Added to your goals");
                }, if goals.len() == 1 { "Add this goal" } else { "Add these goals" } }
            } else if !memory.wishes.is_empty() {
                p { class: "muted", "Your goals cover this." }
            }
        }
        section { class: "card",
            h2 { "Is there something to be careful with?" }
            p { class: "muted", "A sore knee, a bad back, an illness. It is shown before each workout." }
            if !memory.careful.is_empty() {
                ul { class: "plain-list careful",
                    for c in memory.careful.iter() {
                        li { key: "{c}", span { "{c}" }
                            button { class: "icon-button", "aria-label": "Delete: {c}", onclick: { let c = c.clone(); move |_| daily.set(|s| s.memory.careful.retain(|x| *x != c)) }, Glyph { icon: Icon::Trash, size: 20 } }
                        }
                    }
                }
            }
            div { class: "field-row",
                Field { label: "In your words", value: text }
                button { class: "button", disabled: text.read().trim().is_empty(), onclick: move |_| add(), "Add" }
            }
            p { class: "fine", "With heart disease, chest pain, fainting or a new pain talk to a doctor before you train." }
        }
        section { class: "card",
            h2 { "What do you have for training?" }
            div { class: "words", role: "group", "aria-label": "Gear",
                for g in [Gear::Dumbbells, Gear::Band, Gear::Bar] {
                    button { key: "{g.name()}", class: "chip", "aria-pressed": "{have.contains(&g)}", onclick: move |_| daily.set(|s| if !s.gear.remove(&g) { s.gear.insert(g); }), "{g.name()}" }
                }
            }
            p { class: "fine", "Without any of these you see the workouts that need none." }
        }
        div { class: "rows",
            Row { icon: Icon::Flame, tone: "lamp", title: "Goals and badges", text: "Change the numbers there", onclick: move |()| open(app, Page::Aims) }
        }
        if memory != Memory::default() {
            button { class: "text-button", onclick: move |_| daily.set(|s| s.memory = Memory { talked: true, ..Memory::default() }), "Forget all of this" }
        }
        p { class: "fine", "It stays on this device. A language model gets none of it." }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goals_are_offered_once() {
        let wishes = BTreeSet::from([Wish::Move, Wish::Calm]);
        let mine = [Goal { what: What::Steps, every: Every::Day, target: 9000.0 }];
        let new = missing(&wishes, &mine);
        assert_eq!(new.len(), 1);
        assert_eq!(new[0].0.what, What::Calm);
        assert!(Wish::ALL.iter().all(|w| w.goal().0.target > 0.0));
    }
}
