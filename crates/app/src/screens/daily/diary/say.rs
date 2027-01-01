// SPDX-License-Identifier: Apache-2.0
//! Several things written down in one sentence. Nothing is kept before the person has seen how it was understood.

use super::{food_add::own, line, moment, now_text, Line};
use crate::{
    model::App,
    screens::daily::{
        data::Daily,
        parts::{use_settled, Area},
        sleep::minute_of,
    },
    ui::icons::{Glyph, Icon},
};
use dioxus::prelude::*;
use paceborne_core::units::Units;
use paceborne_diary::{food::Meal, Entry, Item};
use paceborne_food::say::{understand, Said};

/// One line of what was understood. Without an item it was not.
#[derive(Clone, PartialEq)]
struct Part {
    from: String,
    item: Option<Item>,
    guessed: bool,
}

fn read(text: &str, foods: &[paceborne_diary::food::Food], meal: Meal, weights: Units) -> Vec<Part> {
    understand(text, foods, weights)
        .into_iter()
        .map(|s| match s {
            Said::Entry(item, from) => Part { from, item: Some(item), guessed: false },
            Said::Food(f) => Part {
                item: f.food.map(|food| Item::Meal(food.eaten(f.grams, meal))),
                from: f.text,
                guessed: f.guessed,
            },
        })
        .collect()
}

#[component]
pub fn Sentence() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut text = use_signal(String::new);
    let settled = use_settled(text);
    let mut left_out = use_signal(Vec::<String>::new);
    let scales = app.profile.read().scales(daily.settings.read().mg);
    let meal = Meal::at(minute_of(&now_text()).unwrap_or(720));
    let parts = read(&settled.read(), &own(daily), meal, scales.weight);
    let entry = |item: Item| Entry { id: String::new(), at_ms: 0, offset_min: 0, note: String::new(), item };
    let lines: Vec<(Part, Option<Line>, Option<String>)> = parts
        .into_iter()
        .map(|p| {
            let entry = p.item.clone().map(entry);
            let wrong = entry.as_ref().and_then(|e| e.check().err());
            let shown = entry.map(|e| line(&e, scales, &|_| None));
            (p, shown, wrong)
        })
        .collect();
    let good: Vec<Item> = lines
        .iter()
        .filter(|(p, _, wrong)| wrong.is_none() && !left_out.read().contains(&p.from))
        .filter_map(|(p, ..)| p.item.clone())
        .collect();
    let count = good.len();
    let save = move |_| {
        for item in &good {
            if !daily.add(item.clone(), moment(daily, &now_text()), "") {
                return;
            }
        }
        text.set(String::new());
        left_out.write().clear();
        app.say(if count == 1 { "Saved" } else { "All saved" });
    };
    let (weight, drunk) = if scales.weight == Units::Metric { ("72.4", "500 ml") } else { ("160", "16 oz") };
    rsx! {
        section { class: "card form",
            Area { label: "Say it in a sentence", value: text }
            if lines.is_empty() {
                p { class: "fine", "For example: weight {weight}, drank {drunk}, two eggs and a mild headache. It is understood on this device." }
            } else {
                div { class: "rows entries inside", role: "status",
                    for (i, (part, shown, wrong)) in lines.into_iter().enumerate() {
                        SaidRow { key: "{i}{part.from}", out: left_out.read().contains(&part.from), icon: shown.as_ref().map_or(Icon::Info, |l| l.icon), tone: shown.as_ref().map_or("", |l| l.tone),
                            title: shown.as_ref().map_or(part.from.clone(), |l| l.title.clone()),
                            text: match (&shown, wrong) {
                                (_, Some(why)) => why,
                                (None, _) => "Not understood, so it is not saved.".to_string(),
                                (Some(l), _) if part.guessed => [l.text.as_str(), ", the amount is a guess"].concat(),
                                (Some(l), _) => l.text.clone(),
                            },
                            known: shown.is_some(),
                            onswitch: { let from = part.from.clone(); move |()| left_out.with_mut(|l| match l.iter().position(|x| *x == from) { Some(at) => { l.remove(at); } None => l.push(from.clone()) }) }
                        }
                    }
                }
                button { class: "button lamp full", disabled: count == 0, onclick: save, if count == 1 { "Save 1 entry" } else { "Save {count} entries" } }
            }
        }
    }
}

#[component]
fn SaidRow(
    icon: Icon,
    tone: &'static str,
    title: String,
    text: String,
    known: bool,
    out: bool,
    onswitch: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: if out { "row out" } else { "row" },
            span { class: "badge {tone}", Glyph { icon, size: 22 } }
            span { class: "row-text", b { "{title}" } span { if out { "Left out" } else { "{text}" } } }
            if known {
                button { class: "icon-button", "aria-label": if out { "Take {title} back in" } else { "Leave out {title}" }, onclick: move |_| onswitch.call(()),
                    Glyph { icon: if out { Icon::Plus } else { Icon::Close }, size: 20 }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_known_is_shown_too() {
        let all = read("weight 72.4, a banana, qwxyz", &[], Meal::Lunch, Units::Metric);
        assert_eq!(all.len(), 3);
        assert_eq!(all.iter().filter(|p| p.item.is_some()).count(), 2);
        assert!(matches!(&all[1].item, Some(Item::Meal(m)) if m.meal == Meal::Lunch));
        assert_eq!(all[2].from, "qwxyz");
    }
}
