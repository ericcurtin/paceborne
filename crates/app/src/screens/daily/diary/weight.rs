// SPDX-License-Identifier: Apache-2.0
use super::{moment, now_text, weight_text, Entries, SaveButton};
use crate::{
    model::{today, use_view, App},
    screens::daily::{
        data::{number, Daily},
        known::body,
        parts::{dots, Choice, DayPick, Field, FigureTile, Trend, Why},
    },
    ui::parts::{Head, Segments},
};
use dioxus::prelude::*;
use paceborne_core::units::Scales;
use paceborne_diary::{
    body::{
        check_goal, fat_index, fat_index_word, lean_kg, mass_index, mass_index_word, trend, waist_ratio,
        waist_ratio_word, way, Goal, Measure, Weighing,
    },
    cycle::Mode,
    Item,
};
use paceborne_food::say::PLACES;
use paceborne_health::{Kind, Numbers};
use paceborne_words::{rsx, say, Dated};

const SPANS: [(&str, u64); 2] = [("Month", 30), ("Quarter", 91)];

#[component]
pub fn WeightPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let profile = app.profile.read();
    let scales = profile.scales(false);
    let (unit, factor) = (scales.weight_unit(), scales.weight_factor());
    let weight = use_signal(String::new);
    let fat = use_signal(String::new);
    let time = use_signal(now_text);
    let mut span = use_view("span", || 1usize);
    let known = daily.known.read();
    let numbers = known.as_ref().map(|k| k.numbers(Kind::Weight)).unwrap_or_default();
    let line = trend(&numbers);
    let now = line.last_key_value().map(|(d, v)| (*d, *v));
    let who = body(&profile, today());
    let goal = daily.settings.read().weight;
    let on_way = goal.as_ref().and_then(|g| way(&numbers, g, today()));
    let days = SPANS[*span.read()].1;
    let show = move |v: f64| weight_text(v, scales);
    let last = daily.diary.read().entries.iter().rev().find_map(|e| match &e.item {
        Item::Weight(w) if w.fat.is_some() => Some(*w),
        _ => None,
    });
    let index = mass_index(now.map_or(0.0, |n| n.1), who.height_cm);
    let pregnant = matches!(daily.settings.read().cycle, Mode::Pregnant { .. });
    let adult = !pregnant && who.age.is_some_and(|a| a >= 20.0);
    let fat_part = last.zip(who.male.filter(|_| adult)).and_then(|(w, male)| {
        let male = male > 0.5;
        let figure = fat_index(&w, who.height_cm)?;
        Some((figure.value?, male, figure))
    });
    let waist = daily.diary.read().entries.iter().rev().find_map(|e| match &e.item {
        Item::Measure(m) if m.place == "Waist" => Some(m.cm),
        _ => None,
    });
    let large = now.is_some() && index.value.is_some_and(|v| v >= 35.0);
    let waist_part = waist.filter(|_| adult && !large).and_then(|cm| {
        let figure = waist_ratio(cm, who.height_cm)?;
        Some((figure.value?, figure))
    });
    let save = move |()| {
        let (mut weight, mut fat) = (weight, fat);
        let Some(typed) = number(&weight.peek()) else { return app.warn("Type your weight first.") };
        let share = number(&fat.peek());
        let kg = typed * factor;
        if daily.add(Item::Weight(Weighing { kg, fat: share }), moment(daily, &time.peek()), "") {
            weight.set(String::new());
            fat.set(String::new());
            if *daily.day.peek() == today() {
                app.set(|p| p.weight_kg = Some(kg as f32));
            }
        }
    };
    rsx! {
        Head { title: "Weight and measures" }
        DayPick { day: daily.day }
        div { class: "columns",
            div {
                section { class: "card",
                    if let Some((day, kg)) = now {
                        div { p { class: "big mid", "{show(kg)}" } p { class: "muted", "Your trend" if day != today() { " on {day.said(\"%-d %B\")}" } ", without the ups and downs of single days" } }
                        Segments { label: "Time", options: SPANS.iter().map(|s| s.0.to_string()).collect::<Vec<_>>(), chosen: *span.read(), onchange: move |i| span.set(i) }
                        Trend { name: "Weight trend", dots: dots(&line, days, show), behind: dots(&numbers, days, show), tone: "ink", goal: goal.as_ref().map(|g| g.kg), height: 170 }
                        p { class: "fine", "The line is the trend, the dots are what the scale said." }
                    } else {
                        h2 { "No weight yet" }
                        p { class: "muted", "Write it down here or let a scale send it. A few days a week, in the morning, are enough." }
                    }
                    Why { topic: "weight-trend" }
                }
                section { class: "card form",
                    div { class: "pair",
                        Field { label: "Weight", unit, number: true, value: weight }
                        Field { label: "Body fat", unit: "%", number: true, value: fat }
                        Field { label: "Time", kind: "time", value: time }
                    }
                    SaveButton { disabled: weight.read().trim().is_empty(), onclick: save }
                }
                Entries { kinds: vec!["weight", "measure"], title: "This day" }
            }
            div {
                GoalCard { now: now.map(|n| n.1), way_text: on_way.map(|w| way_text(&w, scales)) }
                if now.is_some() || waist_part.is_some() {
                    div { class: "tiles",
                        if now.is_some() {
                            FigureTile { name: "Body mass index", text: format!("{:.1}", index.value.unwrap_or(0.0)), note: index.value.map(mass_index_word).unwrap_or("").to_string(), figure: index }
                        }
                        if let Some((value, figure)) = waist_part {
                            FigureTile { name: "Waist for your height", text: format!("{value:.2}"), note: waist_ratio_word(value), figure }
                        }
                        if let Some((w, lean)) = last.and_then(|w| { let lean = lean_kg(&w)?; Some((w, lean)) }) {
                            div { class: "tile", span { class: "tile-name", "Without fat" } b { "{show(lean)}" } span { "At {show(w.kg)} and {w.fat.unwrap_or(0.0):.1}\u{a0}% body fat" } }
                        }
                        if let Some((value, male, figure)) = fat_part {
                            FigureTile { name: "Fat for your height", text: format!("{value:.1}"), note: fat_index_word(value, male), figure }
                        }
                    }
                }
                Measures {}
                super::looks::Looks { weights: numbers.clone() }
            }
        }
    }
}

fn way_text(w: &paceborne_diary::body::Way, scales: Scales) -> Vec<String> {
    let date = |d: chrono::NaiveDate| d.said("%-d %B %Y");
    if w.left.abs() < 0.3 {
        return vec!["You are there. Now it is about keeping it.".into()];
    }
    let left = weight_text(w.left.abs(), scales);
    let mut out = vec![if w.left < 0.0 { say!("{left} to lose.") } else { say!("{left} to gain.") }];
    match &w.change {
        Ok(c) if c.sure => {
            let week = weight_text(c.per_week.abs(), scales);
            out.push(if c.per_week < 0.0 {
                say!("In the last four weeks you lost {week} a week.")
            } else {
                say!("In the last four weeks you gained {week} a week.")
            });
        }
        Ok(_) => out.push("In the last four weeks your weight stayed about the same.".into()),
        Err(m) => out.push(m.text()),
    }
    if let Some(d) = w.heading {
        out.push(say!("If it goes on like this, you are there around {}. That is an estimate.", date(d)));
    }
    if let Some(d) = w.planned {
        out.push(say!("At the pace you chose it would be around {}.", date(d)));
    }
    out
}

#[component]
fn GoalCard(now: Option<f64>, way_text: Option<Vec<String>>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let scales = app.profile.read().scales(false);
    let factor = scales.weight_factor();
    let goal = daily.settings.read().weight;
    let mut edit = use_signal(|| false);
    let mut wish = use_signal(String::new);
    let mut pace = use_signal(|| 1usize);
    const PACES: [(&str, f64); 3] = [("Slow", 0.25), ("Steady", 0.5), ("Fast", 0.75)];
    let mut save = move |()| {
        let Some(kg) = number(&wish.peek()).map(|v| v * factor) else {
            return app.warn("Type the weight that you want to reach.");
        };
        let goal = Goal { kg, pace: PACES[*pace.peek()].1 };
        let who = body(&app.profile.peek(), today());
        match check_goal(&goal, now.unwrap_or(kg), who.height_cm, who.age) {
            Ok(()) => {
                daily.set(|s| s.weight = Some(goal));
                edit.set(false);
            }
            Err(why) => app.warn(why),
        }
    };
    rsx! {
        section { class: "card form",
            h2 { "Goal" }
            if *edit.read() {
                Field { label: "Weight to reach", unit: scales.weight_unit(), number: true, value: wish }
                div { class: "field",
                    span { "Pace" }
                    Choice { label: "Pace", options: PACES.iter().map(|p| say!("{}, {} a week", p.0, if factor == 1.0 { say!("{} kg", p.1) } else { weight_text(p.1, scales) })).collect::<Vec<_>>(), chosen: Some(*pace.read()), onchange: move |i| pace.set(i) }
                }
                div { class: "actions",
                    button { class: "button small second", onclick: move |_| edit.set(false), "Cancel" }
                    button { class: "button small", onclick: move |_| save(()), "Set goal" }
                }
            } else if let Some(g) = goal {
                p { class: "big mid", "{weight_text(g.kg, scales)}" }
                match way_text {
                    Some(lines) => rsx! { for l in lines { p { key: "{l}", "{l}" } } },
                    None => rsx! { p { class: "muted", "There is no weight from the last 30 days to compare with." } },
                }
                div { class: "actions",
                    button { class: "button small second", onclick: move |_| daily.set(|s| s.weight = None), "Remove" }
                    button { class: "button small second", onclick: move |_| { wish.set(format!("{:.1}", g.kg / factor)); edit.set(true); }, "Change" }
                }
            } else {
                p { class: "muted", "No goal is fine too. If you want one, it also sets how much energy the food page plans with." }
                button { class: "button small second", onclick: move |_| edit.set(true), "Set a goal" }
            }
        }
    }
}

#[component]
fn Measures() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut place = use_signal(|| 0usize);
    let mut cm = use_signal(String::new);
    let mut shown = use_signal(|| false);
    let scales = app.profile.read().scales(false);
    let (unit, factor) = (scales.body_unit(), scales.body_factor());
    let diary = daily.diary.read();
    let of = |name: &str| -> Numbers {
        let all = diary.entries.iter().filter_map(|e| match &e.item {
            Item::Measure(m) if m.place == name => Some((e.day(), m.cm)),
            _ => None,
        });
        all.collect()
    };
    let latest: Vec<(&str, f64, Option<f64>)> = PLACES
        .iter()
        .filter_map(|p| {
            let n = of(p);
            let last = *n.values().next_back()?;
            Some((*p, last, n.values().next().filter(|_| n.len() > 1).map(|first| last - first)))
        })
        .collect();
    let save = move |()| {
        let Some(v) = number(&cm.peek()) else { return app.warn("Type the measure.") };
        let item = Item::Measure(Measure { place: PLACES[*place.peek()].into(), cm: v * factor });
        if daily.add(item, daily.moment(), "") {
            cm.set(String::new());
        }
    };
    rsx! {
        section { class: "card form",
            h2 { "Measures" }
            if !latest.is_empty() {
                table { class: "plain",
                    thead { tr { th { scope: "col", "Place" } th { scope: "col", "Last" } th { scope: "col", "Since the first" } } }
                    tbody { for (name, last, change) in latest { tr { key: "{name}", td { "{name}" } td { "{last / factor:.1} {unit}" } td { if let Some(c) = change { "{c / factor:+.1} {unit}" } else { "–" } } } } }
                }
            }
            if *shown.read() {
                Choice { label: "Place", options: PLACES.map(String::from).to_vec(), chosen: Some(*place.read()), onchange: move |i| place.set(i) }
                Field { label: "Around it", unit, number: true, value: cm, hint: if PLACES[*place.read()] == "Waist" { "Midway between the lowest ribs and the top of the hips, after breathing out." } else { "" } }
                SaveButton { disabled: cm.read().trim().is_empty(), onclick: save }
            } else {
                button { class: "button small second", onclick: move |_| shown.set(true), "Write down a measure" }
            }
        }
    }
}
