// SPDX-License-Identifier: Apache-2.0
//! Guided workouts: what there is, one of them, and what was done.

use super::{
    data::{day_inside, Daily},
    open,
    parts::Why,
    sleep::WeekdayPick,
    Page,
};
use crate::{
    model::{day_name, today, use_view, App},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Sheet, Stat},
    },
};
use chrono::{NaiveDate, Weekday};
use dioxus::prelude::*;
use figure::Figure;
use paceborne_core::units::{count, counted, Units};
use paceborne_gym::{
    log::{self, Log},
    moves::{instead_of, Filter},
    programme::{self, Taken},
    ready, Gear, Group, Workout, CARE,
};
use paceborne_words::{meant, rsx, say};

pub mod builder;
pub mod exercises;
pub mod figure;
pub mod play;
mod repeats;
pub mod wish;

pub fn weight(app: App) -> Option<f64> {
    app.profile.read().weight_kg.map(f64::from)
}

/// The unit of what is lifted.
pub fn weights(app: App) -> Units {
    app.profile.read().scales(false).weight
}

pub fn filter(daily: Daily) -> Filter {
    let mut gear: Vec<Gear> = daily.settings.read().gear.iter().copied().collect();
    if !gear.contains(&Gear::Chair) {
        gear.push(Gear::Chair);
    }
    Filter { gear: Some(gear), ..Filter::default() }
}

/// A workout by its id, or `day:DATE` for a day of the programme that runs.
pub fn find(app: App, daily: Daily, id: &str) -> Option<Workout> {
    let diary = daily.diary.read();
    if let Some(date) = id.strip_prefix("day:") {
        let date: NaiveDate = date.parse().ok()?;
        let days = diary.taken.last()?.days(&diary.workouts, &diary.logs);
        return days.into_iter().find(|d| d.date == date).map(|d| d.workout);
    }
    let w = diary.workouts.iter().find(|w| w.id == id).cloned().or_else(|| ready::find(id))?;
    Some(log::adapt(&w, &diary.logs, weights(app)))
}

pub fn gear_text(w: &Workout) -> String {
    let gear: Vec<String> = w.gear().iter().map(|g| g.name().to_lowercase()).collect();
    if gear.is_empty() {
        "no gear".into()
    } else {
        gear.join(", ")
    }
}

/// The gear as a value of its own, with a capital letter.
fn gear_title(w: &Workout) -> String {
    match w.gear().first() {
        Some(g) => g.name().to_string() + &gear_text(w)[g.name().len()..],
        None => "None".into(),
    }
}

fn line(w: &Workout) -> String {
    say!("{} min, {}", w.minutes(), gear_text(w))
}

/// The short routine that goes with a run: loosen the legs before it, stretch after it.
#[component]
pub fn BesideRun(after: bool) -> Element {
    let app = use_context::<App>();
    let id = if after { "after-run" } else { "before-run" };
    let Some(w) = paceborne_gym::ready::find(id) else { return rsx! {} };
    let (title, text) = if after {
        ("Stretch after the run", say!("{} minutes of quiet stretches", w.minutes()))
    } else {
        ("Loosen your legs first", say!("{} minutes before you set off", w.minutes()))
    };
    rsx! {
        div { class: "rows",
            Row { icon: Icon::Gym, title, text, onclick: move |()| open(app, Page::Workout(id.into())) }
        }
    }
}

#[component]
pub fn WorkoutsPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut group = use_view("group", || None::<Group>);
    let diary = daily.diary.read();
    let have = daily.settings.read().gear.clone();
    let fits = |w: &Workout| {
        let gear = w.gear();
        gear.iter().all(|g| *g == Gear::Chair || have.contains(g))
            && group.read().is_none_or(|g| w.groups().contains(&g))
    };
    // As they are on their own pages: with what fits after the last times.
    let all: Vec<Workout> = ready::all().iter().map(|w| log::adapt(w, &diary.logs, weights(app))).collect();
    let own: Vec<Workout> = diary.workouts.iter().map(|w| log::adapt(w, &diary.logs, weights(app))).collect();
    let shown: Vec<&Workout> = all.iter().filter(|w| fits(w)).collect();
    let hidden = all.iter().filter(|w| !w.gear().iter().all(|g| *g == Gear::Chair || have.contains(g))).count();
    let running = diary.taken.last().map(|t| (t.programme.name.clone(), t.days(&diary.workouts, &diary.logs)));
    let mut logs: Vec<&Log> = diary.logs.iter().collect();
    logs.sort_by_key(|l| std::cmp::Reverse(l.start_ms));
    rsx! {
        Head { title: "Workouts" }
        play::Left {}
        if let Some((name, days)) = &running {
            if let Some((day, text)) = programme::next(days, today()) {
                section { class: "card",
                    p { class: "over", "{name}, week {day.week}" }
                    h2 { "{day.workout.name}" }
                    p { "{text}" }
                    p { class: "muted", "{line(&day.workout)}" }
                    div { class: "actions",
                        button { class: "button lamp", onclick: { let date = day.date; move |_| open(app, Page::Workout(format!("day:{date}"))) }, if day.date == today() { "Look at it and start" } else { "Look at it" } }
                        button { class: "button second", onclick: move |_| open(app, Page::Programmes), "The programme" }
                    }
                }
            }
        }
        div { class: "chips scroll", role: "group", "aria-label": "Kind of workout",
            for g in Group::ALL { button { key: "{g.name()}", class: "chip plain", "aria-pressed": "{*group.read() == Some(g)}", onclick: move |_| { let new = if *group.peek() == Some(g) { None } else { Some(g) }; group.set(new); }, "{g.name()}" } }
        }
        div { class: "columns",
            div {
                if !diary.workouts.is_empty() {
                    section {
                        div { class: "section-head sub", h2 { "Your own" } }
                        div { class: "rows", for w in own { WorkoutRow { key: "{w.id}", workout: w } } }
                    }
                }
                section {
                    div { class: "section-head sub", h2 { "Ready to start" } }
                    if shown.is_empty() { p { class: "muted", "None of this kind fits the gear that you have." } }
                    div { class: "rows", for w in shown { WorkoutRow { key: "{w.id}", workout: w.clone() } } }
                    if hidden > 0 { p { class: "fine after", "{hidden} more need gear. Tick what you have." } }
                }
            }
            div {
                section { class: "card",
                    h2 { "What you have" }
                    div { class: "words", role: "group", "aria-label": "Gear",
                        for g in [Gear::Dumbbells, Gear::Band, Gear::Bar] {
                            button { key: "{g.name()}", class: "chip plain", "aria-pressed": "{have.contains(&g)}", onclick: move |_| daily.set(|s| if !s.gear.remove(&g) { s.gear.insert(g); }), "{g.name()}" }
                        }
                    }
                }
                div { class: "rows",
                    if running.is_none() { Row { icon: Icon::Flame, tone: "lamp", title: "Programmes", text: "Several weeks, one day after the other", onclick: move |()| open(app, Page::Programmes) } }
                    Row { icon: Icon::Gym, title: "All exercises", text: "Each with a moving figure", onclick: move |()| open(app, Page::Exercises) }
                    Row { icon: Icon::Edit, title: "From a sentence", text: "Say how long and what for", onclick: move |()| open(app, Page::Wish) }
                    Row { icon: Icon::Plus, title: "Put one together", text: "Your own exercises, rounds and breaks", onclick: move |()| open(app, Page::Builder(String::new())) }
                    Row { icon: Icon::Clock, title: "What you did", text: if logs.is_empty() { "Nothing yet".to_string() } else { say!("{} workouts, the last one {}", logs.len(), day_inside(logs[0].day)) }, onclick: move |()| open(app, Page::WorkoutLog) }
                }
                p { class: "fine", "{CARE}" }
            }
        }
    }
}

#[component]
fn WorkoutRow(workout: Workout) -> Element {
    let app = use_context::<App>();
    let id = workout.id.clone();
    let first = workout
        .blocks
        .iter()
        .find(|b| b.rounds > 1)
        .or(workout.blocks.last())
        .and_then(|b| b.steps.first())
        .and_then(|s| s.find());
    rsx! {
        button { class: "row gym", onclick: move |_| open(app, Page::Workout(id.clone())),
            if let Some(e) = first { Figure { exercise: e.key, still: true, height: 52 } }
            span { class: "row-text", b { "{workout.name}" } span { "{line(&workout)}" } }
            Glyph { icon: Icon::Next, size: 18 }
        }
    }
}

#[component]
pub fn WorkoutPage(id: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let given = find(app, daily, &id);
    let mut w = use_signal(|| given.clone());
    let mut swapping = use_signal(|| None::<&'static str>);
    let own = daily.diary.read().workouts.iter().any(|x| x.id == id);
    let Some(shown) = w.read().clone() else {
        return rsx! { Head { title: "Workout" } section { class: "card", Empty { icon: Icon::Gym, title: "It is not there any more", text: "Perhaps you deleted it." } } };
    };
    let energy = shown.energy(weight(app));
    let groups: Vec<&str> = shown.aims().iter().map(|g| g.name()).collect();
    let diary = daily.diary.read();
    let hints: Vec<(String, String)> = log::growing(&shown)
        .filter_map(|s| {
            Some((s.find()?.name.to_string(), log::next(&diary.logs, &s.exercise, s.amount, weights(app))?.why))
        })
        .take(3)
        .collect();
    let edit = id.clone();
    let start = shown.clone();
    rsx! {
        Head { title: shown.name.clone(), sub: groups.join(" \u{b7} "),
            button { class: "icon-button", "aria-label": if own { "Change this workout" } else { "Make a copy that you can change" }, onclick: move |_| open(app, Page::Builder(edit.clone())), Glyph { icon: Icon::Edit } }
        }
        div { class: "columns",
            div {
                super::talk::Careful {}
                section { class: "card",
                    p { "{shown.text}" }
                    dl { class: "stats",
                        Stat { name: "Time", value: "{shown.minutes()}", unit: "min" }
            if let Some(k) = energy.value { Stat { name: "Energy, an estimate", value: "{k:.0}", unit: "kcal" } }
                        Stat { name: "Gear", value: gear_title(&shown) }
                    }
                    button { class: "button lamp full", onclick: move |_| { let mut ready = daily.ready; ready.set(Some(start.clone())); open(app, Page::Play(start.id.clone())); }, Glyph { icon: Icon::Go, size: 22 } "Start" }
                }
                if !hints.is_empty() {
                    section { class: "card", h2 { "From last time" }
                        ul { class: "plain-list", for (name, why) in hints { li { key: "{name}", b { "{name}. " } "{why}" } } }
                    }
                }
                p { class: "fine", "{CARE}" }
            }
            div {
                for (i, b) in shown.blocks.iter().enumerate() {
                    section { key: "{i}",
                        div { class: "section-head sub", h2 { "{b.name}" } if b.rounds > 1 { span { class: "muted", "{b.rounds} rounds" } } }
                        div { class: "rows",
                            for (n, s) in b.steps.iter().enumerate() {
                                if let Some(e) = s.find() {
                                    div { key: "{n}{s.exercise}", class: "row gym",
                                        button { class: "gym-open", onclick: move |_| open(app, Page::Exercise(e.key.into())),
                                            Figure { exercise: e.key, still: true, height: 52 }
                                            span { class: "row-text", b { "{e.name}" } span { "{s.text(weights(app))}" } }
                                        }
                                        button { class: "icon-button", "aria-label": "Something else for {e.name}", onclick: move |_| swapping.set(Some(e.key)), Glyph { icon: Icon::Swap, size: 20 } }
                                    }
                                }
                            }
                        }
                        if b.rest > 0 { p { class: "fine after", "{b.rest} s of rest in between" if b.rounds > 1 { ", {b.round_rest} s between rounds" } "." } }
                    }
                }
            }
        }
        if let Some(key) = *swapping.read() {
            Sheet { title: say!("Instead of {}", paceborne_gym::find(key).map_or("it", |e| e.name).to_lowercase()), onclose: move |()| swapping.set(None),
                div { class: "rows",
                    for e in instead_of(key, &filter(daily)).into_iter().take(6) {
                        button { key: "{e.key}", class: "row gym", onclick: move |_| { w.with_mut(|w| if let Some(w) = w { w.swap(key, e.key) }); swapping.set(None); },
                            Figure { exercise: e.key, still: true, height: 52 }
                            span { class: "row-text", b { "{e.name}" } span { "{e.works}" } }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn ProgrammesPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut chosen = use_signal(|| None::<programme::Programme>);
    let mut days = use_signal(Vec::<Weekday>::new);
    let diary = daily.diary.read();
    let running = diary.taken.last().map(|t| (t.programme.clone(), t.days(&diary.workouts, &diary.logs)));
    let begin = move |_| {
        let Some(p) = chosen.peek().clone() else { return };
        match Taken::new(p, today(), &days.peek()) {
            Ok(t) => {
                if daily.keep(&t) {
                    chosen.set(None);
                }
            }
            Err(why) => app.warn(why),
        }
    };
    rsx! {
        Head { title: "Programmes" }
        if let Some((p, plan)) = running {
            section { class: "card",
                p { class: "over", "Running now" }
                h2 { "{p.name}" }
                p { class: "muted", "{plan.iter().filter(|d| d.done).count()} of {plan.len()} days done" }
                div { class: "plan-days",
                    for d in plan.iter() {
                        button { key: "{d.date}", class: if d.done { "done" } else if d.date < today() { "missed" } else if d.date == today() { "today" }, "aria-label": if d.done { "{day_name(d.date)}, {d.workout.name}, done" } else { "{day_name(d.date)}, {d.workout.name}" }, onclick: { let date = d.date; move |_| open(app, Page::Workout(format!("day:{date}"))) },
                            if d.done { Glyph { icon: Icon::Check, size: 16 } } else { "{d.date.format(\"%-d\")}" }
                        }
                    }
                }
                button { class: "button small bad", onclick: { let id = p.id.clone(); let name = p.name.clone(); move |_| daily.unkeep::<Taken>(&id, &name) }, "Stop this programme" }
            }
        }
        div { class: "rows",
            for p in programme::all() {
                Row { key: "{p.id}", icon: Icon::Gym, title: p.name.clone(), text: say!("{} {} weeks, {} days a week.", p.text, p.weeks, p.days.len()), onclick: { let p = p.clone(); move |()| {
                    let spread: &[Weekday] = match p.days.len() { 1 => &[Weekday::Tue], 2 => &[Weekday::Tue, Weekday::Fri], 3 => &[Weekday::Mon, Weekday::Wed, Weekday::Fri], 4 => &[Weekday::Mon, Weekday::Tue, Weekday::Thu, Weekday::Fri], _ => &[Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Fri, Weekday::Sat] };
                    days.set(spread.to_vec());
                    chosen.set(Some(p.clone()));
                } } }
            }
        }
        if let Some(p) = chosen.read().clone() {
            Sheet { title: p.name.clone(), onclose: move |()| chosen.set(None),
                p { "{p.text}" }
                p { class: "muted", "{p.weeks} weeks. Choose {p.days.len()} days, best with a day between them." }
                WeekdayPick { label: "Days of training", chosen: days.read().clone(), onchange: move |d| days.set(d) }
                button { class: "button lamp full", disabled: days.read().len() != p.days.len(), onclick: begin, "Start today" }
            }
        }
    }
}

#[component]
pub fn LogPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let diary = daily.diary.read();
    let mut logs: Vec<&Log> = diary.logs.iter().collect();
    logs.sort_by_key(|l| std::cmp::Reverse(l.start_ms));
    let mut open_one = use_view("open_one", || None::<String>);
    let one = open_one.read().as_ref().and_then(|id| logs.iter().find(|l| l.id == *id).copied().cloned());
    rsx! {
        Head { title: "What you did" }
        if logs.is_empty() {
            section { class: "card", Empty { icon: Icon::Gym, title: "No workout yet", text: "After a workout all sets are listed here.",
                button { class: "button lamp", onclick: move |_| open(app, Page::Workouts), "Choose a workout" } } }
        } else {
            if let Some(text) = log::recovery(&diary.logs, today()) {
                section { class: "card", h2 { {meant("Recovery (injury)")} } p { "{text}" } p { class: "fine", "Only what you wrote down. The app gives no advice about an injury." } }
            }
            div { class: "rows",
                for l in logs.iter().take(100) {
                    Row { key: "{l.id}", title: l.name.clone(), text: say!("{}, {:.0} min, {}", day_name(l.day), l.minutes(), counted(l.sets.len(), "set", "sets")), onclick: { let id = l.id.clone(); move |()| open_one.set(Some(id.clone())) } }
                }
            }
        }
        if let Some(l) = one {
            Sheet { title: l.name.clone(), onclose: move |()| open_one.set(None), Summary { log: l.clone() }
                button { class: "button bad full", onclick: move |_| { daily.unkeep::<Log>(&l.id, &l.name); open_one.set(None); }, "Delete it" }
            }
        }
    }
}

/// All sets of a workout, one line for each exercise.
#[component]
pub fn Summary(log: Log) -> Element {
    let app = use_context::<App>();
    let scales = app.profile.read().scales(false);
    let mut lines: Vec<(&'static str, Vec<String>)> = Vec::new();
    for s in &log.sets {
        let Some(e) = paceborne_gym::find(&s.exercise) else { continue };
        let amount = match s.amount {
            paceborne_gym::Amount::Reps(n) => format!("{n}"),
            paceborne_gym::Amount::Seconds(n) => say!("{n} s"),
        };
        let text = s.kg.map_or(amount.clone(), |k| say!("{amount} × {}", weights(app).load(k)));
        match lines.iter_mut().find(|l| l.0 == e.name) {
            Some(l) => l.1.push(text),
            None => lines.push((e.name, vec![text])),
        }
    }
    let energy = log.energy(weight(app));
    let parts = log.parts();
    let most = parts.first().map_or(1, |p| p.1);
    rsx! {
        dl { class: "stats",
            Stat { name: "Time", value: "{log.minutes():.0}", unit: "min" }
            Stat { name: "Sets", value: "{log.sets.len()}" }
            if log.volume() > 0.0 { Stat { name: "Lifted in all", value: count((log.volume() / scales.weight_factor()).round() as i64), unit: scales.weight_unit() } }
            if let Some(h) = log.heart { Stat { name: "Heart rate, average", value: "{h.average}", unit: "bpm" } Stat { name: "Highest heart rate", value: "{h.highest}", unit: "bpm" } }
            if let Some(k) = energy.value { Stat { name: "Energy, an estimate", value: "{k:.0}", unit: "kcal" } }
        }
        ul { class: "plain-list sets", for (name, sets) in lines { li { key: "{name}", b { "{name}" } span { "{sets.join(\", \")}" } } } }
        if !parts.is_empty() {
            h2 { "What worked" }
            crate::ui::body::Body { parts: parts.clone() }
            for (part, n) in parts.into_iter().take(8) {
                div { key: "{part}", class: "split worked",
                    span { "{part}" }
                    span { class: "meter", i { style: "width:{n * 100 / most}%" } }
                    b { {crate::ui::counted(n, "set", "sets")} }
                }
            }
        }
        if let Some(p) = log.pain { p { "Pain afterwards: {p} of 10" } }
        if !log.note.is_empty() { p { "{log.note}" } }
        Why { topic: "workout-energy" }
    }
}
