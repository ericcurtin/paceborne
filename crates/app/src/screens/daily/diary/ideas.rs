// SPDX-License-Identifier: Apache-2.0
//! Simple dishes to choose from when nothing comes to mind.

use super::{
    food::{plan, Nutrition},
    moment, now_text,
};
use crate::{
    model::App,
    screens::daily::data::{now, Daily},
    ui::{
        icons::Icon,
        parts::{Empty, Row, Sheet},
    },
};
use dioxus::prelude::*;
use paceborne_core::units::count;
use paceborne_diary::{
    food::{self, Meal, Recipe},
    Item,
};
use paceborne_food::{
    credit,
    ideas::{self, Holds, Idea},
};
use paceborne_words::{rsx, say};

#[component]
pub fn Ideas(meal: Meal) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut open = use_signal(|| None::<usize>);
    let left_out = daily.settings.read().leave_out.clone();
    let goal = daily.known.read().as_ref().and_then(|k| {
        plan(k, &app.profile.read(), daily, &app.activities.read(), *daily.day.read()).goals.and_then(|g| g.kcal)
    });
    let eaten = food::day(&daily.diary.read().entries, *daily.day.read()).total.kcal.unwrap_or(0.0);
    let room = goal.and_then(|g| ideas::room(meal, g, eaten));
    let list = ideas::fitting(meal, room, &left_out);
    let shown = (*open.read()).and_then(|i| ideas::all().get(i));
    rsx! {
        p { class: "muted", "Leave out" }
        div { class: "chips", role: "group", "aria-label": "Leave out",
            for h in Holds::ALL {
                button { key: "{h.name()}", class: "chip plain", "aria-pressed": "{left_out.contains(&h)}",
                    onclick: move |_| daily.set(|s| if s.leave_out.contains(&h) { s.leave_out.retain(|o| *o != h) } else { s.leave_out.push(h) }),
                    "{h.name()}"
                }
            }
        }
        if let Some(r) = room {
            p { class: "muted", "About {count((r / 10.0).round() as i64 * 10)} kcal suit this meal. The nearest dishes come first." }
        }
        if list.is_empty() {
            section { class: "card", Empty { icon: Icon::Food, title: "Nothing is left", text: "Take one of the words above back in." } }
        } else {
            div { class: "rows",
                for i in list {
                    Row { key: "{i.recipe.id}", title: i.recipe.name.clone(), text: say!("{:.0} kcal, {:.0} g protein", i.kcal(), i.protein()),
                        onclick: move |()| open.set(ideas::all().iter().position(|a| a.recipe.id == i.recipe.id)) }
                }
            }
        }
        p { class: "fine", "With an allergy, read the packets too. This list knows the foods, not how they were made." }
        if let Some(idea) = shown { Dish { idea: idea.clone(), meal, onclose: move |()| open.set(None) } }
    }
}

#[component]
fn Dish(idea: Idea, meal: Meal, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let grams = idea.food.portions.first().map_or(100.0, |p| p.grams);
    let eaten = idea.food.eaten(grams, meal);
    let has = daily.diary.read().recipes.iter().any(|r| r.name == idea.recipe.name);
    let recipe = idea.recipe.clone();
    rsx! {
        Sheet { title: idea.recipe.name.clone(), onclose,
            ul { class: "dish",
                for p in idea.recipe.parts.iter() { li { key: "{p.name}", span { "{p.name}" } b { "{p.grams:.0} g" } } }
            }
            p { "{idea.recipe.steps}" }
            Nutrition { total: eaten.nutrients().list(), unknown: [0; 8] }
            p { class: "fine", "{credit(&idea.food.source)}." }
            div { class: "actions",
                button { class: "button second", disabled: has,
                    onclick: move |_| if daily.keep(&Recipe { id: paceborne_store::new_id(now().0), ..recipe.clone() }) { app.say("Kept with your recipes, where you can change it"); },
                    if has { "In your recipes" } else { "Keep as a recipe" }
                }
                button { class: "button lamp",
                    onclick: move |_| if daily.add(Item::Meal(eaten.clone()), moment(daily, &now_text()), "") { onclose.call(()); app.say("Added"); },
                    "Add"
                }
            }
        }
    }
}
