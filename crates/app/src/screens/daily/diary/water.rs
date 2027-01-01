// SPDX-License-Identifier: Apache-2.0
use super::{moment, now_text, Entries, SaveButton};
use crate::{
    model::{date_of, midnight, today, App},
    screens::daily::{
        data::{number, Daily},
        parts::{dots, Choice, DayPick, Field, Trend, Why},
    },
    ui::parts::{Head, Ring, Stepper},
};
use chrono::Days;
use dioxus::prelude::*;
use paceborne_core::Units;
use paceborne_diary::{
    water::{drunk, goal, Drink, What, SIZES},
    Item,
};
use paceborne_health::{Day, Kind, Numbers};
use paceborne_words::rsx;

/// How many days the chart shows.
const DAYS: u64 = 30;

/// Buttons for quick entry where people count in fluid ounces.
const OUNCES: [f64; 4] = [8.0, 12.0, 16.0, 20.0];

#[component]
pub fn WaterPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let mut what = use_signal(|| 0usize);
    let mut other = use_signal(String::new);
    let time = use_signal(now_text);
    // What other apps and bottles wrote counts too. The readings hold the own drinks as well.
    let measured = use_memo(move || {
        let _ = app.days.read();
        let (first, last) = (today() - Days::new(DAYS - 1), today());
        let found = app.store().borrow().readings_of(Kind::Water, midnight(first), midnight(last + Days::new(1)));
        let (found, order) = (found.unwrap_or_default(), app.profile.read().origins.clone());
        let of = |d| Day::value(&found, Kind::Water, midnight(d), midnight(d + Days::new(1)), &order);
        first.iter_days().take_while(|d| *d <= last).filter_map(|d| Some((d, of(d)?.value))).collect::<Vec<_>>()
    });
    let sport: f64 =
        app.activities.read().iter().filter(|a| date_of(a) == day).map(|a| a.summary.moving_s / 60.0).sum();
    let scales = app.profile.read().scales(daily.settings.read().mg);
    let one = scales.drink_factor();
    let sizes = if scales.weight == Units::Metric { SIZES } else { OUNCES.map(|o| o * one) };
    let male = crate::screens::daily::known::body(&app.profile.read(), day).male;
    let advice = goal(male, sport);
    let own = daily.settings.read().water_ml;
    let aim = own.or(advice.value).unwrap_or(2000.0);
    let step = if scales.weight == Units::Metric { 100.0 } else { 4.0 * one };
    let diary = daily.diary.read();
    let noted = drunk(&diary.entries, day);
    let had = app.day(day).get(Kind::Water).map_or(noted, |v| noted.max(v.value * 1000.0));
    let elsewhere = had - noted;
    let (left, goal_text) = (scales.drink((aim - had).max(0.0)), scales.drink(aim));
    let so_far = scales.drink(had).replace(scales.drink_unit(), "");
    let mut numbers = Numbers::new();
    for e in &diary.entries {
        if let Item::Water(d) = &e.item {
            *numbers.entry(e.day()).or_default() += d.water_ml();
        }
    }
    for (day, litres) in measured.read().iter() {
        let all = numbers.entry(*day).or_default();
        *all = all.max(litres * 1000.0);
    }
    let add = move |ml: f64| {
        let drink = Drink { ml, what: What::ALL[*what.peek()] };
        daily.add(Item::Water(drink), moment(daily, &time.peek()), "")
    };
    let mut add_other = move |()| {
        let Some(ml) = number(&other.peek()) else { return app.warn("Type how much it was, as a number.") };
        if add(ml * one) {
            other.set(String::new());
        }
    };
    rsx! {
        Head { title: "Water and drinks" }
        DayPick { day: daily.day }
        div { class: "columns",
            div {
                section { class: "card",
                    div { class: "hero",
                        Ring { part: had / aim, size: 132, tone: "water", b { "{so_far.trim()}" } span { "of {goal_text}" } }
                        div { class: "hero-side",
                            h2 { if had >= aim { "Goal reached" } else { "{left} to go" } }
                            p { class: "muted", if own.is_some() { "Your own goal." } else if sport > 20.0 { "An estimate, with more for the training of this day." } else { "An estimate. Drink more when it is hot." } }
                            if elsewhere >= 1.0 { p { class: "fine", "{scales.drink(elsewhere)} of it from other apps." } }
                        }
                    }
                }
                section { class: "card form",
                    Choice { label: "What it was", options: What::ALL.iter().map(|w| w.name().to_string()).collect::<Vec<_>>(), chosen: Some(*what.read()), onchange: move |i| what.set(i) }
                    div { class: "sizes",
                        for ml in sizes { button { key: "{ml}", class: "button second", onclick: move |_| { add(ml); }, "{scales.drink(ml)}" } }
                    }
                    div { class: "pair",
                        Field { label: "Amount", unit: scales.drink_unit(), number: true, value: other }
                        Field { label: "Time", kind: "time", value: time }
                    }
                    SaveButton { text: "Add", disabled: other.read().trim().is_empty(), onclick: move |()| add_other(()) }
                    p { class: "fine", "Every drink counts with the water in it. Wine and spirits do not count, because alcohol drives water out." }
                }
                Entries { kinds: vec!["water"], title: "This day" }
            }
            div {
                section { class: "card",
                    h2 { "The last 30 days" }
                    Trend { name: "Water", dots: dots(&numbers, DAYS, move |v| scales.drink(v)), bars: true, tone: "water", goal: aim }
                }
                section { class: "card",
                    h2 { "Your goal" }
                    Stepper { label: "Goal for a day", text: "{goal_text}", onstep: move |d: i32| daily.set(|s| s.water_ml = Some((((aim / step).round() + f64::from(d)) * step).clamp(500.0, 6000.0))) }
                    if own.is_some() {
                        button { class: "text-button why", onclick: move |_| daily.set(|s| s.water_ml = None), "Use the estimate again" }
                    }
                    Why { topic: "water-goal" }
                }
            }
        }
    }
}
