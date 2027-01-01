// SPDX-License-Identifier: Apache-2.0
//! What somebody ate on a day, against goals.

use crate::{
    model::{date_of, today, App},
    screens::daily::{
        data::{clock_of, Daily},
        known::{body, Known},
        open,
        parts::{dots, DayPick, MissingList, Trend, Why},
        Page,
    },
    screens::training::Training,
    ui::{
        counted,
        icons::{Glyph, Icon},
        parts::{Head, Ring, Row, Stepper, Switch},
    },
};
use chrono::{Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_core::{units::count, Activity};
use paceborne_diary::{
    food::{self, energy_goal, goals, Eaten, Goals, Meal, NAMES},
    Item,
};
use paceborne_health::{energy, Kind, Missing, Numbers};
use paceborne_store::Profile;

/// The aims of a day. They come from the energy of the last four weeks.
pub struct Plan {
    pub goals: Option<Goals>,
    /// The energy goal of a usual day, when that of single days goes with the training.
    pub usual: Option<f64>,
    /// The goal was held up because less would be too little.
    pub held: bool,
    pub missing: Vec<Missing>,
    pub work: Option<Work>,
}

/// The training of one day, done or still to come.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    pub names: Vec<String>,
    pub minutes: f64,
    pub kcal: f64,
}

impl Work {
    /// Two names at most, a number of them above that.
    fn short(&self) -> String {
        match self.names.len() {
            0..=2 => self.names.join(" and "),
            n => format!("{n} trainings"),
        }
    }
}

/// What was done on `day`, and from today on what the plan still has for it.
fn work_on(day: NaiveDate, k: &Known, activities: &[Activity], recent: &[&Activity], weight_kg: f64) -> Work {
    let mut work = Work::default();
    for a in activities.iter().filter(|a| date_of(a) == day) {
        work.names.push(a.title());
        work.minutes += a.summary.moving_s / 60.0;
        work.kcal += a.summary.kcal.unwrap_or(0.0);
    }
    let Some(training) = try_consume_context::<Training>().filter(|_| day >= k.today) else { return work };
    let course = training.course.read();
    for s in course.plan.iter().flat_map(|p| p.on(day)).filter(|s| s.is_open()) {
        // An hour of the last weeks says more about somebody than the table.
        let (kcal, seconds) = recent
            .iter()
            .filter(|a| a.sport == s.sport && a.summary.moving_s > 0.0)
            .filter_map(|a| Some((a.summary.kcal?, a.summary.moving_s)))
            .fold((0.0, 0.0), |sum, a| (sum.0 + a.0, sum.1 + a.1));
        work.names.push(s.workout.name.clone());
        work.minutes += s.minutes;
        work.kcal += if seconds > 3600.0 {
            kcal / seconds * 60.0 * s.minutes
        } else {
            energy::by_met(f64::from(s.sport.met()), s.minutes, weight_kg)
        };
    }
    work
}

pub fn plan(k: &Known, profile: &Profile, daily: Daily, activities: &[Activity], day: NaiveDate) -> Plan {
    const SPAN: u64 = 28;
    let who = body(profile, k.today);
    let from = k.today - Days::new(SPAN);
    let recent: Vec<_> = activities.iter().filter(|a| (from..k.today).contains(&date_of(a))).collect();
    let mean = |n: Numbers| {
        let part: Vec<f64> = n.range(from..k.today).map(|(_, v)| *v).collect();
        (!part.is_empty()).then(|| part.iter().sum::<f64>() / part.len() as f64)
    };
    let on_foot =
        recent.iter().filter(|a| a.sport.is_run() || a.sport.is_walk()).map(|a| a.summary.meters).sum::<f64>();
    let walked = mean(k.numbers(Kind::Distance))
        .or_else(|| mean(k.numbers(Kind::Steps)).map(|s| energy::meters_of_steps(s, &who)))
        .map(|m| (m - on_foot / SPAN as f64).max(0.0));
    let burnt = recent.iter().filter_map(|a| a.summary.kcal).sum::<f64>() / SPAN as f64;
    let use_of_day = energy::day(&who, 1.0, walked, burnt);
    let settings = daily.settings.read();
    let has_plan = try_consume_context::<Training>().is_some_and(|t| t.course.read().plan.is_some());
    let trains = recent.len() >= 8;
    let change = settings
        .weight
        .as_ref()
        .and_then(|g| paceborne_diary::body::way(&k.numbers(Kind::Weight), g, k.today))
        .map_or(0.0, |w| w.energy);
    let work = (settings.food_by_training && (trains || has_plan))
        .then(|| work_on(day, k, activities, &recent, who.weight_kg.unwrap_or(70.0)));
    let aims = |kcal: f64| {
        let goals = goals(kcal, who.weight_kg, trains);
        work.as_ref().map_or(goals, |w| goals.for_training(w.minutes, who.weight_kg))
    };
    if let Some(own) = settings.kcal {
        return Plan { goals: Some(aims(own)), usual: None, held: false, missing: Vec::new(), work };
    }
    let Some(uses) = use_of_day.total.value else {
        return Plan { goals: None, usual: None, held: false, missing: use_of_day.total.missing, work: None };
    };
    let (usual, usual_held) = energy_goal(uses, use_of_day.resting, change);
    let of_day = work.as_ref().and_then(|w| energy::day(&who, 1.0, walked, w.kcal).total.value);
    let (kcal, held) = of_day.map_or((usual, usual_held), |uses| energy_goal(uses, use_of_day.resting, change));
    Plan { goals: Some(aims(kcal)), usual: of_day.map(|_| usual), held, missing: Vec::new(), work }
}

pub fn amount(v: f64) -> String {
    if v < 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    }
}

/// How much it was, or the app that it came from: other apps give no weight.
pub fn amount_or_app(m: &Eaten) -> String {
    match m.app() {
        Some("") => "From another app".into(),
        Some(app) => format!("From {app}"),
        None => format!("{:.0} g", m.grams),
    }
}

#[component]
pub fn FoodPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let diary = daily.diary.read();
    let eaten = food::day(&diary.entries, day);
    let known = daily.known.read();
    let plan = known.as_ref().map(|k| plan(k, &app.profile.read(), daily, &app.activities.read(), day));
    let aims = plan.as_ref().and_then(|p| p.goals);
    let kcal = eaten.total.kcal.unwrap_or(0.0);
    let aim = aims.as_ref().and_then(|g| g.kcal);
    let own = daily.settings.read().kcal.is_some();
    let usual = plan.as_ref().and_then(|p| p.usual);
    let work = plan.as_ref().and_then(|p| p.work.clone());
    let by_training = daily.settings.read().food_by_training;
    let mut numbers = Numbers::new();
    for e in &diary.entries {
        if let (Item::Meal(m), true) = (&e.item, (today() - e.day()).num_days() < 40) {
            if let Some(k) = m.nutrients().kcal {
                *numbers.entry(e.day()).or_default() += k;
            }
        }
    }
    let ids = |list: &[String]| -> Vec<(String, String, String, String)> {
        diary
            .entries
            .iter()
            .filter(|e| list.contains(&e.id))
            .filter_map(|e| match &e.item {
                Item::Meal(m) => {
                    let kcal = m.nutrients().kcal.map(|k| format!("{k:.0} kcal")).unwrap_or("not known".into());
                    let from = format!("{} at {}", amount_or_app(m), clock_of(e));
                    Some((e.id.clone(), m.name.clone(), from, kcal))
                }
                _ => None,
            })
            .collect()
    };
    rsx! {
        Head { title: "Food" }
        DayPick { day: daily.day }
        div { class: "columns",
            div {
                section { class: "card",
                    div { class: "hero",
                        Ring { part: aim.map_or(0.0, |a| kcal / a), size: 132, b { "{count(kcal.round() as i64)}" } span { if let Some(a) = aim { "of {count(a as i64)} kcal" } else { "kcal" } } }
                        div { class: "hero-side",
                            if let Some(a) = aim {
                                h2 { if kcal > a * 1.05 { "{count((kcal - a) as i64)} kcal over" } else { "{count((a - kcal).max(0.0) as i64)} kcal left" } }
                                p { class: "muted",
                                    if own { "Your own goal." }
                                    else if let Some(w) = work.as_ref().filter(|w| !w.names.is_empty()) { "With {w.short()}, about {count(w.kcal.round() as i64)} kcal. An estimate." }
                                    else if usual.is_some() { "A day without training. An estimate." }
                                    else { "A goal worked out from how much you usually use. An estimate." }
                                }
                            } else { h2 { "No goal yet" } p { class: "muted", "Set one on this page, or complete your profile." } }
                        }
                    }
                    if let Some(p) = &plan { MissingList { title: "Needed for a goal", missing: p.missing.clone() } }
                    if plan.as_ref().is_some_and(|p| p.held) {
                        p { class: "care", Glyph { icon: Icon::Info, size: 18 } "Your weight goal asks for less than your body needs at rest. The plan does not go below that. Talk to a doctor or dietitian if you want to lose weight faster." }
                    }
                }
                for meal in Meal::ALL {
                    MealCard { key: "{meal.name()}", meal,
                        kcal: eaten.meals.iter().find(|m| m.0 == meal).and_then(|m| m.1.kcal),
                        items: eaten.meals.iter().find(|m| m.0 == meal).map(|m| ids(&m.2)).unwrap_or_default() }
                }
            }
            div {
                section { class: "card",
                    h2 { "What was in it" }
                    Nutrition { total: eaten.total.list(), unknown: eaten.unknown, aims }
                    Why { topic: "food-goals" }
                }
                section { class: "card",
                    h2 { "The last 30 days" }
                    Trend { name: "Energy", dots: dots(&numbers, 30, |v| format!("{} kcal", count(v.round() as i64))), bars: true, tone: "lamp", goal: usual.or(aim) }
                    if let Some(u) = usual { p { class: "fine", "The line is the goal of a usual day, {count(u as i64)} kcal." } }
                }
                Ahead {}
                section { class: "card",
                    h2 { "Energy goal" }
                    Stepper { label: "Energy for a day", text: format!("{} kcal", count(aim.unwrap_or(2000.0) as i64)),
                        onstep: move |d: i32| { let now = aim.unwrap_or(2000.0); daily.set(|s| s.kcal = Some(((now / 50.0).round() * 50.0 + f64::from(d) * 50.0).clamp(1200.0, 6000.0))) } }
                    if own { button { class: "text-button why", onclick: move |_| daily.set(|s| s.kcal = None), "Use the estimate again" } }
                    Switch { title: "More on training days", text: "Food goes with the training of a day. Over a week it stays the same.", on: by_training, onchange: move |on| daily.set(|s| s.food_by_training = on) }
                    p { class: "fine", "The page does not go under 1,200 kcal. If food is on your mind all the time, talk to somebody you trust or to a doctor." }
                }
                div { class: "rows",
                    Row { icon: Icon::Food, title: "Own foods and recipes", text: format!("{}, {}", counted(diary.foods.len(), "food", "foods"), counted(diary.recipes.len(), "recipe", "recipes")), onclick: move |()| open(app, Page::OwnFoods) }
                }
            }
        }
    }
}

/// Energy and carbohydrate of the coming days beside the training plan.
#[component]
fn Ahead() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let planned = try_consume_context::<Training>().is_some_and(|t| t.course.read().plan.is_some());
    let Some(k) = known.as_ref().filter(|_| planned && daily.settings.read().food_by_training) else {
        return rsx! {};
    };
    let (profile, activities) = (app.profile.read(), app.activities.read());
    let days: Vec<_> = (0..6)
        .map(|i| k.today + Days::new(i))
        .filter_map(|day| {
            let plan = plan(k, &profile, daily, &activities, day);
            let goals = plan.goals?;
            let name = if day == k.today { "Today".into() } else { day.format("%A").to_string() };
            let work = plan.work.filter(|w| !w.names.is_empty()).map_or("Rest".into(), |w| w.short());
            Some((name, work, count(goals.kcal? as i64), goals.carbs?))
        })
        .collect();
    if days.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "card",
            h2 { "The days ahead" }
            table { class: "plain",
                thead { tr { th { scope: "col", "Day" } th { scope: "col", "kcal" } th { scope: "col", "Carbohydrate" } } }
                tbody {
                    for (day, work, kcal, (low, high)) in days {
                        tr { key: "{day}", td { "{day}" br {} small { class: "muted", "{work}" } } td { "{kcal}" } td { "{low:.0} to {high:.0} g" } }
                    }
                }
            }
            p { class: "fine", "Long and hard days need more carbohydrate, before and during them too. An estimate for healthy adults." }
        }
    }
}

#[component]
fn MealCard(meal: Meal, kcal: Option<f64>, items: Vec<(String, String, String, String)>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    rsx! {
        section { class: "rows entries",
            div { class: "row meal-head",
                span { class: "row-text", h2 { "{meal.name()}" } }
                if let Some(k) = kcal { span { class: "row-value", "{k:.0} kcal" } }
                button { class: "icon-button", "aria-label": "Add to {meal.name()}", onclick: move |_| open(app, Page::AddFood(meal)), Glyph { icon: Icon::Plus } }
            }
            for (id, name, text, value) in items {
                div { key: "{id}", class: "row",
                    span { class: "row-text", b { "{name}" } span { "{text}" } }
                    span { class: "row-value muted", "{value}" }
                    button { class: "icon-button", "aria-label": "Delete {name}", onclick: move |_| daily.delete(&id), Glyph { icon: Icon::Trash, size: 20 } }
                }
            }
        }
    }
}

/// Every nutrient with its goal, as words and as a bar.
#[component]
pub fn Nutrition(total: [Option<f64>; 8], unknown: [usize; 8], #[props(default)] aims: Option<Goals>) -> Element {
    let aim = |i: usize| -> (Option<f64>, String) {
        let Some(g) = &aims else { return (None, String::new()) };
        let between =
            |r: Option<(f64, f64)>| r.map_or((None, String::new()), |(a, b)| (Some(b), format!("{a:.0} to {b:.0} g")));
        let most = |v: Option<f64>| v.map_or((None, String::new()), |v| (Some(v), format!("at most {v:.0} g")));
        match i {
            0 => g.kcal.map_or((None, String::new()), |v| {
                (Some(v), format!("about {} kcal", paceborne_core::units::count(v.round() as i64)))
            }),
            1 => between(g.protein),
            2 => between(g.fat),
            3 => most(g.saturated),
            4 => between(g.carbs),
            5 => most(g.sugar),
            6 => g.fibre.map_or((None, String::new()), |v| (Some(v), format!("at least {v:.0} g"))),
            _ => most(g.salt),
        }
    };
    rsx! {
        ul { class: "nutrition",
            for (i, (name, unit)) in NAMES.iter().enumerate() {
                li { key: "{name}", class: if name.starts_with("of it") { "inner" },
                    div {
                        span { "{name}" }
                        b { if let Some(v) = total[i] { if v >= 1000.0 { "{count(v.round() as i64)} {unit}" } else { "{amount(v)} {unit}" } } else { "–" } }
                    }
                    if let Some(most) = aim(i).0 {
                        div { class: "meter", "aria-hidden": "true", i { style: "width:{(total[i].unwrap_or(0.0) / most * 100.0).clamp(0.0, 100.0):.0}%" } }
                        small { "{aim(i).1}" }
                    }
                    if unknown[i] > 0 { small { if unknown[i] == 1 { "One food does not say. It is more than this." } else { "{unknown[i]} foods do not say. It is more than this." } } }
                }
            }
        }
    }
}
