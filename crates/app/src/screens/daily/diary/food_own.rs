// SPDX-License-Identifier: Apache-2.0
//! Foods and recipes of somebody's own.

use super::{food::Nutrition, food_add::Search, SaveButton};
use crate::{
    model::App,
    screens::daily::{
        data::{now, number, Daily},
        open,
        parts::{Area, Field},
        Page,
    },
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Sheet, Stepper},
    },
};
use dioxus::prelude::*;
use paceborne_diary::food::{Food, Nutrients, Part, Portion, Recipe, NAMES};
use paceborne_words::{rsx, say};

#[component]
pub fn OwnFoods() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let diary = daily.diary.read();
    let per = |f: Option<Food>| {
        f.and_then(|f| f.per_100.kcal).map_or("Energy not known".into(), |k| say!("{k:.0} kcal in 100 g"))
    };
    rsx! {
        Head { title: "Own foods and recipes" }
        if diary.foods.is_empty() && diary.recipes.is_empty() {
            section { class: "card", Empty { icon: Icon::Food, title: "None yet", text: "Write down what is on a packet, or put a recipe together from foods. It then shows up in the search." } }
        }
        if !diary.recipes.is_empty() {
            section {
                div { class: "section-head sub", h2 { "Recipes" } }
                div { class: "rows",
                    for r in diary.recipes.iter() {
                        Row { key: "{r.id}", icon: Icon::Book, title: r.name.clone(), text: say!("{}, {} servings", per(r.food()), r.servings), onclick: { let id = r.id.clone(); move |()| open(app, Page::Recipe(id.clone())) } }
                    }
                }
            }
        }
        if !diary.foods.is_empty() {
            section {
                div { class: "section-head sub", h2 { "Foods" } }
                div { class: "rows",
                    for f in diary.foods.iter() {
                        Row { key: "{f.id}", icon: Icon::Food, title: f.title(), text: if f.favourite { say!("{}, favourite", per(Some(f.clone()))) } else { per(Some(f.clone())) }, onclick: { let id = f.id.clone(); move |()| open(app, Page::OwnFood(id.clone())) } }
                    }
                }
            }
        }
        div { class: "actions",
            button { class: "button second", onclick: move |_| open(app, Page::OwnFood(String::new())), Glyph { icon: Icon::Plus, size: 20 } "New food" }
            button { class: "button second", onclick: move |_| open(app, Page::Recipe(String::new())), Glyph { icon: Icon::Plus, size: 20 } "New recipe" }
        }
    }
}

/// What a food label says. `id` is that of a food, the digits of a barcode for a new one, or empty.
#[component]
pub fn OwnFood(id: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let old = use_hook(|| {
        let known = daily.diary.peek().foods.iter().find(|f| f.id == id).cloned();
        known.unwrap_or(Food {
            barcode: paceborne_food::barcode::product(&id),
            source: "own".into(),
            ..Food::default()
        })
    });
    let new = old.id.is_empty();
    let name = use_signal(|| old.name.clone());
    let brand = use_signal(|| old.brand.clone());
    let first = old.portions.first().cloned().unwrap_or(Portion { name: String::new(), grams: 0.0 });
    let portion = use_signal(|| first.name.clone());
    let grams = use_signal(|| if first.grams > 0.0 { first.grams.to_string() } else { String::new() });
    let values: Vec<Signal<String>> = {
        let list = old.per_100.list();
        let make = |v: Option<f64>| v.map(|v| format!("{}", (v * 10.0).round() / 10.0)).unwrap_or_default();
        vec![
            use_signal(|| make(list[0])),
            use_signal(|| make(list[1])),
            use_signal(|| make(list[2])),
            use_signal(|| make(list[3])),
            use_signal(|| make(list[4])),
            use_signal(|| make(list[5])),
            use_signal(|| make(list[6])),
            use_signal(|| make(list[7])),
        ]
    };
    let typed: [Option<f64>; 8] = std::array::from_fn(|i| number(&values[i].read()).filter(|v| *v >= 0.0));
    let per_100 = Nutrients::from_list(typed);
    let check =
        per_100.worked_out_kcal().zip(per_100.kcal).filter(|(a, b)| (a - b).abs() > 40.0 && (a - b).abs() > b * 0.25);
    let grown = old.clone();
    let gone = (old.id.clone(), old.name.clone());
    let save = move |()| {
        if name.peek().trim().is_empty() {
            return app.warn("Give the food a name.");
        }
        if typed[1..].iter().flatten().any(|v| *v > 100.0) {
            return app.warn("100 g of a food cannot hold more than 100 g of something.");
        }
        let mut f = grown.clone();
        if f.id.is_empty() {
            f.id = paceborne_store::new_id(now().0);
        }
        f.name = name.peek().trim().into();
        f.brand = brand.peek().trim().into();
        f.per_100 = per_100.tidy();
        f.portions = match number(&grams.peek()).filter(|g| (0.1..=5000.0).contains(g)) {
            Some(g) => {
                let word = portion.peek().trim().to_string();
                vec![Portion { name: if word.is_empty() { "1 portion".into() } else { word }, grams: g }]
            }
            None => Vec::new(),
        };
        if daily.keep(&f) {
            app.back();
        }
    };
    rsx! {
        Head { title: if new { "New food" } else { "Own food" },
            if !new { button { class: "icon-button", "aria-label": "Delete this food", onclick: move |_| { daily.unkeep::<Food>(&gone.0, &gone.1); app.back(); }, Glyph { icon: Icon::Trash } } }
        }
        div { class: "columns",
            section { class: "card form",
                Field { label: "Name", value: name }
                Field { label: "Brand, if any", value: brand }
                div { class: "pair",
                    Field { label: "Usual portion", value: portion, hint: "For example 1 slice" }
                    Field { label: "Weight of it", unit: "g", number: true, value: grams }
                }
                if let Some(code) = &old.barcode { p { class: "fine", "Barcode {code}" } }
            }
            section { class: "card form",
                h2 { "In 100 g" }
                p { class: "muted", "As the packet says. Leave empty what it does not say." }
                div { class: "pair",
                    for (i, (label, unit)) in NAMES.iter().enumerate() { Field { key: "{label}", label: label.replace("of it", "Of it"), unit: *unit, number: true, value: values[i] } }
                }
                if let Some((a, _)) = check { p { class: "care", Glyph { icon: Icon::Info, size: 18 } "Protein, fat and carbohydrate add up to about {a:.0} kcal. Is one number wrong?" } }
                SaveButton { onclick: save }
            }
        }
    }
}

#[component]
pub fn RecipePage(id: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let old = use_hook(|| {
        let known = daily.diary.peek().recipes.iter().find(|r| r.id == id).cloned();
        known.unwrap_or(Recipe { servings: 2.0, ..Recipe::default() })
    });
    let new = old.id.is_empty();
    let name = use_signal(|| old.name.clone());
    let steps = use_signal(|| old.steps.clone());
    let cooked = use_signal(|| old.cooked_grams.map(|g| g.to_string()).unwrap_or_default());
    let mut servings = use_signal(|| old.servings);
    // Counts removals, so that the rows after a gap show their own grams.
    let mut turn = use_signal(|| 0u32);
    let mut parts = use_signal(|| old.parts.clone());
    let mut looking = use_signal(|| false);
    let now_is = {
        let old = old.clone();
        move || Recipe {
            id: old.id.clone(),
            name: name.read().trim().to_string(),
            parts: parts.read().clone(),
            servings: *servings.read(),
            cooked_grams: number(&cooked.read()).filter(|g| *g > 0.0),
            steps: steps.read().clone(),
            favourite: old.favourite,
        }
    };
    let food = now_is().food();
    let one = food.as_ref().and_then(|f| Some(f.per_100.times(f.portions.first()?.grams / 100.0)));
    let gone = (old.id.clone(), old.name.clone());
    let save = move |()| {
        let mut r = now_is();
        if r.name.is_empty() || r.parts.is_empty() {
            return app.warn("A recipe needs a name and at least one food.");
        }
        if r.id.is_empty() {
            r.id = paceborne_store::new_id(now().0);
        }
        if daily.keep(&r) {
            app.back();
        }
    };
    rsx! {
        Head { title: if new { "New recipe" } else { "Recipe" },
            if !new { button { class: "icon-button", "aria-label": "Delete this recipe", onclick: move |_| { daily.unkeep::<Recipe>(&gone.0, &gone.1); app.back(); }, Glyph { icon: Icon::Trash } } }
        }
        div { class: "columns",
            div {
                section { class: "card form",
                    Field { label: "Name", value: name }
                    div { class: "field", span { "Servings" } Stepper { label: "Servings", text: "{servings}", onstep: move |d: i32| { let v = (*servings.peek() + f64::from(d)).clamp(1.0, 40.0); servings.set(v); } } }
                    Field { label: "Weight when cooked, if known", unit: "g", number: true, value: cooked, hint: "Water boils away. Without it the raw weight counts." }
                }
                section { class: "rows entries",
                    div { class: "row meal-head", span { class: "row-text", h2 { "Foods in it" } }
                        button { class: "icon-button", "aria-label": "Add a food", onclick: move |_| looking.set(true), Glyph { icon: Icon::Plus } }
                    }
                    for (i, p) in parts.read().iter().enumerate() {
                        PartRow { key: "{turn}-{i}{p.name}", part: p.clone(), ongrams: move |g| parts.with_mut(|l| if let Some(p) = l.get_mut(i) { p.grams = g }), ondelete: move |()| { turn += 1; parts.with_mut(|l| { l.remove(i); }); } }
                    }
                }
                section { class: "card form", Area { label: "How to make it", rows: 5, value: steps } }
            }
            div {
                section { class: "card",
                    h2 { "One serving" }
                    if let Some(n) = one { Nutrition { total: n.list(), unknown: [0; 8] } } else { p { class: "muted", "Add foods to see what is in it." } }
                }
                SaveButton { onclick: save }
            }
        }
        if *looking.read() {
            Sheet { title: "Add a food", onclose: move |()| looking.set(false),
                Search { onpick: move |f: Food| {
                    let grams = f.portions.first().map_or(100.0, |p| p.grams);
                    parts.with_mut(|l| l.push(Part { name: f.title(), grams, per_100: f.per_100 }));
                    looking.set(false);
                } }
            }
        }
    }
}

#[component]
fn PartRow(part: Part, ongrams: EventHandler<f64>, ondelete: EventHandler<()>) -> Element {
    rsx! {
        div { class: "row",
            span { class: "row-text", b { "{part.name}" } }
            label { class: "grams", input { r#type: "text", inputmode: "decimal", "aria-label": "Grams of {part.name}", initial_value: "{part.grams}", onchange: move |e| if let Some(g) = number(&e.value()).filter(|g| *g > 0.0) { ongrams.call(g) } } "g" }
            button { class: "icon-button", "aria-label": "Take out {part.name}", onclick: move |_| ondelete.call(()), Glyph { icon: Icon::Trash, size: 20 } }
        }
    }
}
