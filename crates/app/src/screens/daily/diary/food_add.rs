// SPDX-License-Identifier: Apache-2.0
//! Finding a food: by its name, from a sentence, or by its barcode.

use super::{
    food::{amount, Nutrition},
    moment, now_text, SaveButton,
};
use crate::{
    model::App,
    net::{fetch, Ask},
    screens::daily::{
        data::{now, number, Daily},
        look::FromPhoto,
        open,
        parts::{use_settled, Area, Choice, Field, Typed},
        Page,
    },
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Sheet, Switch},
        pictures,
    },
};
use dioxus::prelude::*;
use paceborne_coach::chat::Photo;
use paceborne_diary::{
    food::{frequent, Food, Meal},
    Item,
};
use paceborne_food::{barcode, credit, lookup, table, text};
use paceborne_words::{rsx, say};
use serde::Deserialize;

/// Own foods and recipes, as foods.
pub fn own(daily: Daily) -> Vec<Food> {
    let diary = daily.diary.read();
    diary.foods.iter().cloned().chain(diary.recipes.iter().filter_map(|r| r.food())).collect()
}

fn found(query: &str, own: &[Food]) -> Vec<Food> {
    let mut out: Vec<Food> = Vec::new();
    for f in table::search(query, own, 40) {
        // A food from the table that was kept as a favourite is there twice.
        if !out.iter().any(|o| o.id == f.id) {
            out.push(f.clone());
        }
    }
    out
}

fn kcal_line(f: &Food) -> String {
    let kcal = f.per_100.kcal.map_or("energy not known".into(), |k| say!("{k:.0} kcal in 100 g"));
    match f.source.as_str() {
        "own" => say!("{kcal}, own food"),
        "recipe" => say!("{kcal}, own recipe"),
        _ => kcal,
    }
}

/// A field for the name and what fits it.
#[component]
pub fn Search(onpick: EventHandler<Food>, #[props(default)] often: Vec<Food>) -> Element {
    let daily = use_context::<Daily>();
    let query = use_signal(String::new);
    let settled = use_settled(query);
    let own = own(daily);
    let text = settled.read().trim().to_string();
    let list = if text.is_empty() { often } else { found(&text, &own) };
    rsx! {
        label { class: "field search",
            span { "Name of the food" }
            Typed { kind: "search", value: query }
        }
        if list.is_empty() {
            if !text.is_empty() {
                section { class: "card", Empty { icon: Icon::Food, title: "Nothing with this name", text: "Try another word for it, or write it down as a food of your own." } }
            } else { p { class: "muted", "{table::common().len()} common foods are on this device. What you eat often shows up here." } }
        } else {
            div { if text.is_empty() { div { class: "section-head sub", h2 { "Often" } } }
                div { class: "rows",
                    for f in list {
                        Row { key: "{f.id}{f.name}", title: f.title(), text: kcal_line(&f), onclick: { let f = f.clone(); move |()| onpick.call(f.clone()) } }
                    }
                }
            }
        }
    }
}

#[component]
pub fn AddFood(meal: Meal) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut way = use_signal(|| 0usize);
    let mut chosen = use_signal(|| None::<(Food, f64)>);
    let often: Vec<Food> = use_hook(|| {
        let diary = daily.diary.peek();
        let as_food = |e: paceborne_diary::food::Eaten| {
            let known = diary.foods.iter().find(|f| f.id == e.food);
            let common = table::common().iter().find(|f| f.id == e.food);
            known.or(common).cloned().unwrap_or(Food {
                id: e.food,
                name: e.name,
                per_100: e.per_100,
                source: e.source,
                ..Food::default()
            })
        };
        let mut list: Vec<Food> = diary.foods.iter().filter(|f| f.favourite).cloned().collect();
        for f in frequent(&diary.entries, 20).into_iter().map(as_food) {
            if !list.iter().any(|l| l.id == f.id && l.name == f.name) {
                list.push(f);
            }
        }
        list.truncate(24);
        list
    });
    let pick = move |f: Food| {
        let last = daily.diary.peek().entries.iter().rev().find_map(|e| match &e.item {
            Item::Meal(m) if m.food == f.id && m.name == f.title() => Some(m.grams),
            _ => None,
        });
        let grams = last.or(table::one_of(&f)).unwrap_or(100.0);
        chosen.set(Some((f, grams)));
    };
    rsx! {
        Head { title: "Add to {meal.name()}" }
        Segments { label: "Find it by", options: ["Search", "Describe", "Barcode", "Ideas"].map(String::from).to_vec(), chosen: *way.read(), onchange: move |i| way.set(i) }
        match *way.read() {
            0 => rsx! {
                Search { often: often.clone(), onpick: pick }
                div { class: "rows", Row { icon: Icon::Plus, title: "New own food", text: "Type it from the packet", onclick: move |()| open(app, Page::OwnFood(String::new())) } }
            },
            1 => rsx! { Describe { meal } },
            2 => rsx! { Barcode { onfound: pick } },
            _ => rsx! { super::ideas::Ideas { meal } },
        }
        if let Some((food, grams)) = chosen.read().clone() {
            Portion { key: "{food.id}{food.name}", food, grams, meal, onclose: move |()| chosen.set(None) }
        }
    }
}

/// How much of a food, and what is in that.
#[component]
fn Portion(food: Food, grams: f64, meal: Meal, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut text = use_signal(|| amount(grams));
    let mut meal = use_signal(|| meal);
    let time = use_signal(now_text);
    let now = number(&text.read()).unwrap_or(0.0);
    let eaten = food.eaten(now, *meal.read());
    let kept = daily.diary.read().foods.iter().find(|f| f.id == food.id).cloned();
    let favourite = kept.as_ref().is_some_and(|f| f.favourite);
    let options: Vec<(String, f64)> =
        food.portions.iter().map(|p| (p.name.clone(), p.grams)).chain([("100 g".to_string(), 100.0)]).collect();
    let keep = food.clone();
    let save = food.clone();
    rsx! {
        Sheet { title: food.title(), onclose,
            if !options.is_empty() {
                Choice { label: "Portion", options: options.iter().map(|(n, g)| if n.ends_with(" g") { n.clone() } else { say!("{n}, {} g", amount(*g)) }).collect::<Vec<_>>(),
                    chosen: options.iter().position(|o| (o.1 - now).abs() < 0.05),
                    onchange: { let options = options.clone(); move |i: usize| text.set(amount(options[i].1)) } }
            }
            div { class: "pair",
                Field { label: "Amount", unit: "g", number: true, value: text }
                Field { label: "Time", kind: "time", value: time }
            }
            Choice { label: "Meal", options: Meal::ALL.iter().map(|m| m.name().to_string()).collect::<Vec<_>>(), chosen: Meal::ALL.iter().position(|m| *m == *meal.read()), onchange: move |i: usize| meal.set(Meal::ALL[i]) }
            Nutrition { total: eaten.nutrients().list(), unknown: [0; 8] }
            p { class: "fine", "{credit(&food.source)}" }
            div { class: "actions",
                if food.source != "recipe" {
                    button { class: "button second", "aria-pressed": "{favourite}",
                        onclick: move |_| { let mut f = kept.clone().unwrap_or(keep.clone()); f.favourite = !favourite; daily.keep(&f); },
                        if favourite { "No favourite any more" } else { "Favourite" }
                    }
                }
                button { class: "button lamp",
                    onclick: move |_| if daily.add(Item::Meal(save.eaten(now, *meal.peek())), moment(daily, &time.peek()), "") { onclose.call(()); app.say("Added"); },
                    "Add"
                }
            }
        }
    }
}

/// A meal as people say it. It is understood on this device, by rules.
#[component]
fn Describe(meal: Meal) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let text = use_signal(String::new);
    let settled = use_settled(text);
    let mut left_out = use_signal(Vec::<usize>::new);
    let mut is_photo = use_signal(|| false);
    let own = own(daily);
    let found = text::understand(&settled.read(), &own);
    let good: Vec<(usize, Food, f64)> = found
        .iter()
        .enumerate()
        .filter(|(i, _)| !left_out.read().contains(i))
        .filter_map(|(i, f)| Some((i, f.food.clone()?, f.grams)))
        .collect();
    let count = good.len();
    let save = move |_| {
        let mut text = text;
        for (_, food, grams) in &good {
            if !daily.add(Item::Meal(food.eaten(*grams, meal)), daily.moment(), "") {
                return;
            }
        }
        text.set(String::new());
        app.back();
    };
    rsx! {
        Area { label: "What you ate, for example: two eggs, 80 g oats and a banana", value: text }
        FromPhoto { what: Photo::Food, title: "From a photo", onread: move |t| { let mut text = text; text.set(t); left_out.set(Vec::new()); is_photo.set(true); } }
        if is_photo() && !found.is_empty() { p { class: "note", "A language model named these foods and estimated how much there is. Correct the lines above where it is wrong. The values come from the food table of the app." } }
        if !found.is_empty() {
            div { class: "rows entries",
                for (i, f) in found.iter().enumerate() {
                    div { key: "{i}{f.text}", class: "row",
                        span { class: "row-text",
                            if let Some(food) = &f.food {
                                b { "{food.title()}" }
                                span { "{amount(f.grams)} g" if f.guessed { ", the amount is a guess" } if let Some(k) = food.per_100.kcal { ", {k * f.grams / 100.0:.0} kcal" } }
                            } else { b { "{f.text}" } span { "Not found. Look for it with the search." } }
                        }
                        if f.food.is_some() {
                            button { class: "icon-button", "aria-label": if left_out.read().contains(&i) { "Take {f.text} back in" } else { "Leave out {f.text}" },
                                onclick: move |_| left_out.with_mut(|l| match l.iter().position(|x| *x == i) { Some(at) => { l.remove(at); } None => l.push(i) }),
                                Glyph { icon: if left_out.read().contains(&i) { Icon::Plus } else { Icon::Close }, size: 20 }
                            }
                        }
                    }
                }
            }
            button { class: "button lamp full", disabled: count == 0, onclick: save, if count == 1 { "Add 1 food" } else { "Add {count} foods" } }
        }
        p { class: "fine", "What you type stays on this device. Simple rules look for the foods, so check what they found." }
    }
}

/// A picture as grey values, from the page that shows it.
#[derive(Deserialize)]
struct Grey {
    width: usize,
    height: usize,
    /// Two characters for each point.
    hex: String,
}

fn points(hex: &str) -> Vec<u8> {
    let digit = |b: u8| char::from(b).to_digit(16).unwrap_or(0) as u8;
    hex.as_bytes().as_chunks::<2>().0.iter().map(|p| digit(p[0]) * 16 + digit(p[1])).collect()
}

const READ_PICTURE: &str = "
const scale = Math.min(1, 1280 / Math.max(img.naturalWidth, img.naturalHeight));
const canvas = document.createElement('canvas');
canvas.width = Math.round(img.naturalWidth * scale); canvas.height = Math.round(img.naturalHeight * scale);
const pen = canvas.getContext('2d');
pen.drawImage(img, 0, 0, canvas.width, canvas.height);
const data = pen.getImageData(0, 0, canvas.width, canvas.height).data, parts = [];
for (let i = 0; i < data.length; i += 4) {
  const grey = (data[i] * 77 + data[i + 1] * 150 + data[i + 2] * 29) >> 8;
  parts.push((grey < 16 ? '0' : '') + grey.toString(16));
}
return { width: canvas.width, height: canvas.height, hex: parts.join('') };
";

#[component]
fn Barcode(onfound: EventHandler<Food>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut digits = use_signal(String::new);
    let mut state = use_signal(|| None::<Result<String, String>>);
    let on = daily.settings.read().lookup.on;
    let mut look = move |code: String| {
        let Some(code) = barcode::product(&code) else {
            state.set(Some(Err("One of the digits is wrong. Compare them with the packet.".into())));
            return;
        };
        digits.set(code.clone());
        if let Some(f) = daily.diary.peek().foods.iter().find(|f| f.barcode.as_deref() == Some(&code)) {
            state.set(None);
            return onfound.call(f.clone());
        }
        let store = app.store();
        let cached = store.borrow().cached_food(&code).ok().flatten();
        if let Some((Some(food), at)) = &cached {
            if now().0 - at < lookup::KEEP_MS {
                state.set(None);
                return onfound.call(food.clone());
            }
        }
        let request = match lookup::request(&daily.settings.peek().lookup, &code, env!("CARGO_PKG_VERSION")) {
            Ok(r) => r,
            Err(lookup::Refused::Off) => {
                state.set(Some(Err("This food is not on your device, and looking it up is switched off.".into())));
                return;
            }
            Err(_) => {
                state.set(Some(Err("The address of the service or the digits are not right.".into())));
                return;
            }
        };
        state.set(Some(Ok("Looking it up".into())));
        spawn(async move {
            let ask = Ask {
                url: request.url,
                headers: vec![("User-Agent".into(), request.user_agent)],
                body: None,
                seconds: 20,
                ..Ask::default()
            };
            let answer = match fetch(ask).await {
                Ok((status, body)) => lookup::read(&code, status, &body),
                Err(_) => {
                    state.set(Some(Err("The service could not be reached. Are you online?".into())));
                    return;
                }
            };
            match answer {
                lookup::Answer::Found(food) => {
                    let _ = app.store().borrow().cache_food(&code, Some(&food), now().0);
                    state.set(None);
                    onfound.call(*food);
                }
                lookup::Answer::Unknown => state.set(Some(Err(
                    "Open Food Facts does not know this product. You can type it in as an own food.".into(),
                ))),
                lookup::Answer::Later => state.set(Some(Err("The service is busy. Try again in a minute.".into()))),
                lookup::Answer::Broken(why) => state.set(Some(Err(say!("The answer could not be read. {why}")))),
            }
        });
    };
    let has_camera = use_hook(|| system::phone().camera);
    let scan = move || {
        spawn(async move {
            if let Some(code) = pictures::scan().await {
                look(code);
            }
        });
    };
    let photo = move || {
        spawn(async move {
            let Some(picture) = pictures::choose(false).await.into_iter().next() else { return };
            state.set(Some(Ok("Reading the picture".into())));
            let grey = match picture {
                Some(p) => pictures::draw::<Grey>(&p.bytes, READ_PICTURE).await,
                None => None,
            };
            let code = grey.and_then(|g| {
                let bytes = points(&g.hex);
                barcode::read(&barcode::Picture::new(&bytes, g.width, g.height, g.width)?)
            });
            match code {
                Some(code) => look(code),
                None => state.set(Some(Err(
                    "There is no barcode to read in this picture. Go closer, avoid shine, or type the digits.".into(),
                ))),
            }
        });
    };
    rsx! {
        section { class: "card form",
            if has_camera { button { class: "button full", onclick: move |_| scan(), Glyph { icon: Icon::Camera, size: 20 } "Scan with the camera" } }
            button { class: "button second full", onclick: move |_| photo(), "Choose a picture" }
            Field { label: "Digits under the lines", number: true, value: digits }
            SaveButton { text: "Look it up", disabled: digits.read().trim().is_empty(), onclick: move |()| { let code = digits.peek().clone(); look(code); } }
            match state.read().as_ref() {
                Some(Ok(text)) => rsx! { p { role: "status", class: "muted", "{text}" } },
                Some(Err(text)) => rsx! {
                    p { role: "status", class: "care", Glyph { icon: Icon::Info, size: 18 } "{text}" }
                    button { class: "button small second", onclick: move |_| open(app, Page::OwnFood(digits.peek().clone())), "Type it in" }
                },
                None => rsx! {},
            }
        }
        div { class: "rows",
            Switch { title: "Look up barcodes", text: lookup::WHAT_IS_SENT, on, onchange: move |on| daily.set(|s| s.lookup.on = on) }
        }
        p { class: "fine", "The picture is read on this device and never leaves it. {lookup::CREDIT}." }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_of_a_picture() {
        assert_eq!(points("00ff7a"), [0, 255, 122]);
    }

    #[test]
    fn a_favourite_is_found_once() {
        let mut f = table::search("banana", &[], 1)[0].clone();
        f.favourite = true;
        let list = found("banana", std::slice::from_ref(&f));
        assert_eq!(list.iter().filter(|x| x.id == f.id).count(), 1);
        assert!(list[0].favourite);
    }
}
