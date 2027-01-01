// SPDX-License-Identifier: Apache-2.0
//! Several things written down in one sentence. Nothing is kept before the person has seen how it was understood.

use super::{food_add::own, line, medicine, moment, now_text, Line};
use crate::{
    model::App,
    screens::daily::{
        data::{clock, Daily},
        parts::{use_settled, Area},
        sleep::minute_of,
    },
    ui::icons::{Glyph, Icon},
};
use dioxus::prelude::*;
use paceborne_core::units::Units;
use paceborne_diary::{food::Meal, Entry, Item};
use paceborne_food::say::{understand, Known, Said};

/// One line of what was understood. Without an item it was not.
#[derive(Clone, PartialEq)]
struct Part {
    from: String,
    item: Option<Item>,
    guessed: bool,
}

fn read(text: &str, known: Known, meal: Meal) -> Vec<Part> {
    understand(text, known)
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
    let diary = daily.diary.read();
    let day = *daily.day.read();
    let foods = own(daily);
    let mut parts = read(&settled.read(), Known { foods: &foods, scales, medicines: &diary.medicines }, meal);
    for p in &mut parts {
        if let Some(Item::Dose(d)) = &mut p.item {
            d.due = medicine::meant(&diary.medicines, &diary.entries, &d.medicine, day);
        }
    }
    let names = |id: &str| diary.medicines.iter().find(|m| m.id == id).map(|m| m.name.clone());
    let entry = |item: Item| Entry { id: String::new(), at_ms: 0, offset_min: 0, note: String::new(), item };
    let lines: Vec<(Part, Option<Line>, Option<String>)> = parts
        .into_iter()
        .map(|p| {
            let entry = p.item.clone().map(entry);
            let wrong = entry.as_ref().and_then(|e| e.check().err());
            let mut shown = entry.map(|e| line(&e, scales, &names));
            if let (Some(l), Some(Item::Dose(d))) = (&mut shown, &p.item) {
                let which = d
                    .due
                    .map_or("outside of the plan".into(), |d| format!("planned for {}", clock(f64::from(d.minute))));
                l.text = format!("{}, {which}", l.text);
            }
            (p, shown, wrong)
        })
        .collect();
    let good: Vec<Item> = lines
        .iter()
        .filter(|(p, _, wrong)| wrong.is_none() && !left_out.read().contains(&p.from))
        .filter_map(|(p, ..)| p.item.clone())
        .collect();
    let count = good.len();
    let example = if scales.weight_factor() == 1.0 { "72.4" } else { "160" };
    let save = move |_| {
        for item in &good {
            let kept = match item {
                Item::Dose(d) => medicine::answer(daily, &d.medicine, d.due, d.taken),
                item => daily.add(item.clone(), moment(daily, &now_text()), ""),
            };
            if !kept {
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
        let all = read("weight 72.4, a banana, qwxyz", Known::default(), Meal::Lunch);
        assert_eq!(all.len(), 3);
        assert_eq!(all.iter().filter(|p| p.item.is_some()).count(), 2);
        assert!(matches!(&all[1].item, Some(Item::Meal(m)) if m.meal == Meal::Lunch));
        assert_eq!(all[2].from, "qwxyz");
    }
}
