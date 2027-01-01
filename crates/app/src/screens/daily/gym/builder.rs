// SPDX-License-Identifier: Apache-2.0
//! A workout of somebody's own.

use super::{exercises::Library, figure::Figure, weights};
use crate::{
    model::App,
    screens::daily::{
        data::{now, Daily},
        parts::Field,
    },
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Sheet, Stepper, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_gym::{Amount, Block, Gear, Step, Workout};
use paceborne_words::{rsx, say};

fn start(daily: Daily, id: &str) -> Workout {
    let fresh = paceborne_store::new_id(now().0);
    let own = daily.diary.peek().workouts.iter().find(|w| w.id == id).cloned();
    match own.or_else(|| {
        paceborne_gym::ready::find(id).map(|w| Workout { id: fresh.clone(), name: say!("{}, my way", w.name), ..w })
    }) {
        Some(w) => w,
        None => Workout::new(&fresh, "", "", vec![Block::new("Main part", 3, 20, 60, Vec::new())]),
    }
}

/// Seconds go in steps of five.
fn step(value: u32, by: i32, least: u32, most: u32) -> u32 {
    (value as i32 + by).clamp(least as i32, most as i32) as u32
}

#[component]
pub fn BuilderPage(id: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut w = use_signal(|| start(daily, &id));
    let name = use_signal(|| w.peek().name.clone());
    let text = use_signal(|| w.peek().text.clone());
    // The block that gets the next exercise.
    let mut adding = use_signal(|| None::<usize>);
    let mut told = use_signal(Vec::<String>::new);
    let own = daily.diary.read().workouts.iter().any(|x| x.id == id);
    let save = move |_| {
        let mut new = w.peek().clone();
        new.name = name.peek().trim().into();
        new.text = text.peek().trim().into();
        new.blocks.retain(|b| !b.steps.is_empty());
        let problems = new.problems();
        if problems.is_empty() {
            if daily.keep(&new) {
                app.back();
            }
        } else {
            told.set(problems);
        }
    };
    let shown = w.read().clone();
    let any = shown.steps().next().is_some();
    rsx! {
        Head { title: if own { "Change the workout" } else { "Your own workout" } }
        section { class: "card form",
            Field { label: "Name", value: name }
            Field { label: "What it is for", value: text }
        }
        div { class: "rows",
            Switch { title: "Exercises for recovery", text: "Given to you by a physiotherapist or doctor. The app asks for the pain afterwards and keeps it with the log.", on: shown.rehab, onchange: move |on| w.write().rehab = on }
        }
        for (b, block) in shown.blocks.iter().enumerate() {
            section { key: "{b}", class: "card form",
                div { class: "section-head sub",
                    h2 { "{block.name}" }
                    if shown.blocks.len() > 1 { button { class: "icon-button", "aria-label": "Remove {block.name}", onclick: move |_| { w.write().blocks.remove(b); }, Glyph { icon: Icon::Trash, size: 20 } } }
                }
                div { class: "pair three",
                    div { class: "field", span { "Rounds" } Stepper { label: "Rounds", text: "{block.rounds}", onstep: move |d| { let b = &mut w.write().blocks[b]; b.rounds = step(b.rounds, d, 1, 50); } } }
                    div { class: "field", span { "Rest in between" } Stepper { label: "Rest in between", text: "{block.rest} s", onstep: move |d: i32| { let b = &mut w.write().blocks[b]; b.rest = step(b.rest, d * 5, 0, 300); } } }
                    div { class: "field", span { "Rest after a round" } Stepper { label: "Rest after a round", text: "{block.round_rest} s", onstep: move |d: i32| { let b = &mut w.write().blocks[b]; b.round_rest = step(b.round_rest, d * 5, 0, 600); } } }
                }
                for (i, s) in block.steps.iter().enumerate() {
                    if let Some(e) = s.find() {
                        div { key: "{i}{s.exercise}", class: "build-step",
                            Figure { exercise: e.key, still: true, height: 52 }
                            b { "{e.name}" }
                            div { class: "build-order",
                                button { class: "icon-button turned", disabled: i == 0, "aria-label": "{e.name} earlier", onclick: move |_| w.write().blocks[b].steps.swap(i, i - 1), Glyph { icon: Icon::Back, size: 20 } }
                                button { class: "icon-button", "aria-label": "Remove {e.name}", onclick: move |_| { w.write().blocks[b].steps.remove(i); }, Glyph { icon: Icon::Trash, size: 20 } }
                            }
                            div { class: "build-amount",
                                Stepper { label: "How much of {e.name}", text: match s.amount { Amount::Reps(n) => crate::ui::counted(n as usize, "time", "times"), Amount::Seconds(n) => say!("{n} s") },
                                    onstep: move |d: i32| { let a = &mut w.write().blocks[b].steps[i].amount; *a = match *a { Amount::Reps(n) => Amount::Reps(step(n, d, 1, 200)), Amount::Seconds(n) => Amount::Seconds(step(n, d * 5, 5, 3600)) }; } }
                                button { class: "text-button", onclick: move |_| { let a = &mut w.write().blocks[b].steps[i].amount; *a = match *a { Amount::Reps(_) => Amount::Seconds(30), Amount::Seconds(_) => Amount::Reps(10) }; }, if matches!(s.amount, Amount::Reps(_)) { "By time" } else { "By number" } }
                                if e.gear == Some(Gear::Dumbbells) {
                                    Stepper { label: "Weight for {e.name}", text: s.kg.map_or("No weight".to_string(), |k| weights(app).load(k)), onstep: move |d| { let s = &mut w.write().blocks[b].steps[i]; s.kg = Some(weights(app).heavier(s.kg.unwrap_or(0.0), d)).filter(|k| *k > 0.0); } }
                                }
                            }
                        }
                    }
                }
                button { class: "button second full", onclick: move |_| adding.set(Some(b)), Glyph { icon: Icon::Plus, size: 20 } "Add an exercise" }
            }
        }
        button { class: "button second full", onclick: move |_| { let mut w = w.write(); let n = w.blocks.len(); w.blocks.push(Block::new(&say!("Part {}", n + 1), 1, 20, 60, Vec::new())); }, Glyph { icon: Icon::Plus, size: 18 } "Another part" }
        if any { p { class: "muted", "About {shown.minutes()} minutes, {super::gear_text(&shown)}." } }
        if !told.read().is_empty() { ul { class: "problems", role: "alert", for t in told.read().iter() { li { key: "{t}", "{t}" } } } }
        div { class: "actions",
            if own { button { class: "button bad", onclick: { let w = shown.clone(); move |_| { daily.unkeep::<Workout>(&w.id, &w.name); app.back(); app.back(); } }, "Delete" } }
            button { class: "button lamp", onclick: save, "Save" }
        }
        if let Some(b) = *adding.read() {
            Sheet { title: "Add an exercise", onclose: move |()| adding.set(None),
                Library { onpick: move |key: &'static str| {
                    if let Some(e) = paceborne_gym::find(key) { w.write().blocks[b].steps.push(Step::usual(e)); }
                    told.set(Vec::new());
                    adding.set(None);
                } }
            }
        }
    }
}
