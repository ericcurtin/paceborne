// SPDX-License-Identifier: Apache-2.0
//! Interval workouts: the ready ones, and those the user builds from steps and repeats.

use super::training::{
    session::{goal_text, length_text},
    Training,
};
use crate::{
    model::{App, Screen},
    system,
    ui::{
        icons::{sport as sport_icon, Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Sheet, Stepper},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    sport::Rate,
    units::{duration, POUND},
    workout::{Goal, Length, Part, Station, Step, StepKind, Workout},
    Sport, Units,
};
use paceborne_formats::planned::{self, Threshold};
use paceborne_words::{rsx, say};
use serde::{Deserialize, Serialize};

const KEY: &str = "own-workouts";
/// A workout file is never longer than this, in bytes.
const LONGEST: u64 = 2_000_000;

/// (name, rounds, hard, easy) in seconds
const READY: [(&str, u32, f64, f64); 5] = [
    ("Short and quick", 10, 30.0, 60.0),
    ("One minute", 8, 60.0, 90.0),
    ("Three minutes", 5, 180.0, 120.0),
    ("Long blocks", 3, 480.0, 180.0),
    ("Run and walk", 10, 60.0, 60.0),
];

fn ready(i: usize) -> Workout {
    let (name, rounds, hard, easy) = READY[i.min(READY.len() - 1)];
    Workout::intervals(name, 300.0, rounds, Length::Seconds(hard), Length::Seconds(easy), 300.0)
}

/// (exercise, metres, times, kg)
type Task = (&'static str, u32, u32, f32);

/// Exercises between runs of so many metres, or without runs when that is 0, for so many rounds.
/// The loads are common ones for the open class and only a start.
const CIRCUITS: [(&str, u32, u32, &[Task]); 3] = [
    ("Eight runs, eight stations", 1000, 1, &EIGHT),
    ("Half of eight and eight", 500, 1, &HALF),
    (
        "Circuit of five",
        0,
        4,
        &[
            ("Kettlebell swings", 0, 15, 16.0),
            ("Push-ups", 0, 10, 0.0),
            ("Goblet squats", 0, 12, 16.0),
            ("Rowing machine", 250, 0, 0.0),
            ("Burpees", 0, 10, 0.0),
        ],
    ),
];

const EIGHT: [Task; 8] = [
    ("Ski machine", 1000, 0, 0.0),
    ("Sled push", 50, 0, 100.0),
    ("Sled pull", 50, 0, 75.0),
    ("Burpee broad jumps", 80, 0, 0.0),
    ("Rowing machine", 1000, 0, 0.0),
    ("Farmer's carry", 200, 0, 40.0),
    ("Sandbag lunges", 100, 0, 15.0),
    ("Wall balls", 0, 100, 6.0),
];

const HALF: [Task; 8] = [
    ("Ski machine", 500, 0, 0.0),
    ("Sled push", 25, 0, 100.0),
    ("Sled pull", 25, 0, 75.0),
    ("Burpee broad jumps", 40, 0, 0.0),
    ("Rowing machine", 500, 0, 0.0),
    ("Farmer's carry", 100, 0, 40.0),
    ("Sandbag lunges", 50, 0, 15.0),
    ("Wall balls", 0, 50, 6.0),
];

fn circuit(i: usize) -> Workout {
    let (name, run, times, tasks) = CIRCUITS[i.min(CIRCUITS.len() - 1)];
    let mut steps = Vec::new();
    for &(name, meters, times, kg) in tasks {
        if run > 0 {
            steps.push(Step::at(Station { name: "Run".into(), meters: Some(run), ..Station::default() }));
        }
        steps.push(Step::at(Station {
            name: name.into(),
            meters: (meters > 0).then_some(meters),
            times: (times > 0).then_some(times),
            kg: (kg > 0.0).then_some(kg),
        }));
    }
    let parts =
        if times > 1 { vec![Part::Repeat { times, steps }] } else { steps.into_iter().map(Part::Once).collect() };
    Workout { name: name.into(), about: String::new(), parts }
}

/// The workouts to choose from before a start: the ready ones for the sport, then those of the user.
pub fn choices(sport: Sport, mine: &[Own]) -> Vec<Workout> {
    let ready: Vec<Workout> = match sport {
        Sport::Hybrid => (0..CIRCUITS.len()).map(circuit).collect(),
        _ => (0..READY.len()).map(ready).collect(),
    };
    ready.into_iter().chain(mine.iter().map(|o| o.workout.clone())).collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub id: String,
    pub sport: Sport,
    pub workout: Workout,
}

pub fn own(app: App) -> Vec<Own> {
    app.store().borrow().get(KEY).unwrap_or_default()
}

fn minutes(seconds: f64) -> String {
    let s = seconds as u32;
    match (s / 60, s % 60) {
        (0, s) => say!("{s} s"),
        (m, 0) => say!("{m} min"),
        (m, s) => format!("{m}:{s:02}"),
    }
}

/// What is in it, in a few words.
pub fn sums_up(workout: &Workout, units: Units) -> String {
    match READY.iter().enumerate().find(|(i, _)| ready(*i) == *workout) {
        Some((_, (_, rounds, hard, easy))) => {
            say!("{rounds} \u{d7} {}, with {} easy between", minutes(*hard), minutes(*easy))
        }
        None => total(workout, units),
    }
}

fn keep(app: App, list: &[Own]) -> bool {
    let fine = app.store().borrow().put(KEY, &list).is_ok();
    if !fine {
        app.warn("This could not be saved. Is the storage full?");
    }
    fine
}

/// Takes the files that hold workouts to do, and gives back the others.
pub fn take(app: App, training: Training, files: Vec<Option<String>>) -> Vec<Option<String>> {
    let who = *training.who.peek();
    let own_values = Threshold { watts: who.threshold_power, speed: who.threshold_speed };
    let (mut rest, mut new, mut left_out) = (Vec::new(), Vec::new(), false);
    for file in files {
        let small = file.as_ref().filter(|f| std::fs::metadata(f).is_ok_and(|m| m.len() < LONGEST));
        let Some(found) = small.and_then(|f| planned::read(&std::fs::read(f).ok()?, own_values)) else {
            rest.push(file);
            continue;
        };
        if let Some(copy) = file.as_ref().filter(|_| system::IS_ANDROID) {
            let _ = std::fs::remove_file(copy);
        }
        match found {
            Ok(p) => {
                left_out |= p.left_out;
                let id = (paceborne_tracker::link::now_ms() + new.len() as i64).to_string();
                new.push(Own { id, sport: p.sport, workout: p.workout });
            }
            Err(e) => app.warn(say!("This workout could not be read: {e}.")),
        }
    }
    let mut list = own(app);
    list.extend(new.iter().cloned());
    if new.is_empty() || !keep(app, &list) {
        return rest;
    }
    let page = if let [one] = &new[..] { Page::Edit(one.id.clone()) } else { Page::List };
    app.open(Screen::Workouts(page));
    app.say(match new.len() {
        _ if left_out => {
            "Added without its aims, as they are shares of your threshold. Set it in Zones and add the file again"
                .to_string()
        }
        1 => "Workout added".to_string(),
        n => say!("{n} workouts added"),
    });
    rest
}

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    List,
    /// A new one, which begins as one of the ready ones.
    New(usize),
    /// The same with exercises.
    Circuit(usize),
    Edit(String),
}

impl Page {
    pub fn name(&self) -> &'static str {
        match self {
            Page::List => "workouts",
            _ => "workout",
        }
    }

    pub fn from_name(name: &str) -> Page {
        match name {
            "" => Page::List,
            "new" => Page::New(1),
            id => Page::Edit(id.into()),
        }
    }
}

/// What a workout asks for, such as `25 min and 3.20 km`.
pub fn total(workout: &Workout, units: Units) -> String {
    let (mut seconds, mut meters, mut open) = (0.0, 0.0, false);
    let (mut runs, mut ran, mut stations) = (0, 0, 0);
    for placed in workout.steps() {
        if let Some(station) = &placed.step.station {
            if station.is_run() {
                runs += 1;
                ran += station.meters.unwrap_or(0);
            } else {
                stations += 1;
            }
            continue;
        }
        match placed.step.length {
            Length::Seconds(s) => seconds += s,
            Length::Meters(m) => meters += m,
            Length::Open => open = true,
        }
    }
    let mut parts = Vec::new();
    if runs > 0 {
        let far = if ran > 0 { format!(" ({})", units.distance_named(f64::from(ran))) } else { String::new() };
        parts.push(say!("{runs} {}{far}", if runs == 1 { "run" } else { "runs" }));
    }
    if stations > 0 {
        parts.push(say!("{stations} {}", if stations == 1 { "station" } else { "stations" }));
    }
    if seconds > 0.0 {
        parts.push(duration(seconds));
    }
    if meters > 0.0 {
        parts.push(units.distance_named(meters));
    }
    if open {
        parts.push(say!("steps that you end yourself"));
    }
    parts.join(&say!(" and "))
}

/// One more or one less, in steps that fit the size.
fn longer(length: Length, by: i32, units: Units) -> Length {
    let up = by > 0;
    let step = |now: f64, sizes: [(f64, f64); 3]| {
        // On the way down the step below the edge counts.
        let near = |edge: f64| if up { now < edge - 0.01 } else { now <= edge + 0.01 };
        sizes.iter().find(|(edge, _)| near(*edge)).map_or(sizes[2].1, |s| s.1) * f64::from(by)
    };
    match length {
        Length::Seconds(s) => {
            Length::Seconds((s + step(s, [(60.0, 5.0), (300.0, 15.0), (f64::MAX, 60.0)])).clamp(5.0, 14_400.0))
        }
        Length::Meters(m) => {
            let long = units.long();
            let (first, second) = if units == Units::Metric { (100.0, 500.0) } else { (long / 8.0, long / 2.0) };
            let sizes = [(long, first), (long * 5.0, second), (f64::MAX, long)];
            Length::Meters((m + step(m, sizes)).clamp(first, 100_000.0))
        }
        Length::Open => Length::Open,
    }
}

/// A range of three hundredths to both sides of a speed.
fn around(speed: f64) -> Goal {
    Goal::Speed(speed * 0.97, speed * 1.03)
}

fn faster(sport: Sport, goal: Goal, by: i32, units: Units) -> Goal {
    match goal {
        Goal::Speed(slow, fast) => {
            let middle = f64::midpoint(slow, fast);
            // Five seconds in pace, or half a kilometre an hour.
            around(if sport.rate() == Rate::Speed {
                let per = units.long() / 3_600.0;
                (((middle / per * 2.0).round() + f64::from(by)) / 2.0).clamp(1.0, 80.0) * per
            } else {
                let base = if sport.rate() == Rate::SwimPace { units.long() / 10.0 } else { units.long() };
                let pace = (base / middle / 5.0).round() * 5.0 - f64::from(by) * 5.0;
                base / pace.clamp(40.0, 1_800.0)
            })
        }
        Goal::Heart(low, _) => {
            let low = (i32::from(low) + by * 5).clamp(60, 200) as u8;
            Goal::Heart(low, low + 10)
        }
        Goal::Power(low, _) => {
            let low = (i32::from(low) + by * 10).clamp(30, 1_000) as u16;
            Goal::Power(low, low + 20)
        }
    }
}

#[component]
pub fn Workouts(page: Page) -> Element {
    match page {
        Page::List => rsx! { List {} },
        Page::New(i) => {
            let workout = Workout { name: "My workout".into(), ..ready(i) };
            let sport = use_context::<App>().profile.peek().last_sport;
            rsx! { Editor { first: Own { id: String::new(), sport, workout } } }
        }
        Page::Circuit(i) => {
            rsx! { Editor { first: Own { id: String::new(), sport: Sport::Hybrid, workout: circuit(i) } } }
        }
        Page::Edit(id) => match own(use_context::<App>()).into_iter().find(|o| o.id == id) {
            Some(first) => rsx! { Editor { key: "{first.id}", first } },
            None => rsx! {
                Head { title: "Workout" }
                Empty { icon: Icon::Info, title: "This workout is gone", text: "It was deleted." }
            },
        },
    }
}

#[component]
fn List() -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let mine = own(app);
    rsx! {
        Head { title: "Your workouts" }
        if mine.is_empty() {
            Empty { icon: Icon::Lap, title: "Build your own intervals", text: "Put steps and repeats in a row, by time, by distance or until you press lap, with a pace or a heart rate if you like. The voice leads you through." }
        } else {
            div { class: "rows",
                for o in mine {
                    Row {
                        key: "{o.id}",
                        icon: sport_icon(o.sport),
                        title: o.workout.name.clone(),
                        text: total(&o.workout, units),
                        onclick: move |()| app.open(Screen::Workouts(Page::Edit(o.id.clone()))),
                    }
                }
            }
        }
        div { class: "rows",
            Row { icon: Icon::Download, title: "Bring in a workout file", text: "FIT, or a file of an indoor cycling program", onclick: move |()| system::act("pick") }
        }
        h2 { "Begin a new one from" }
        div { class: "rows",
            for (i, (name, ..)) in READY.iter().enumerate() {
                Row { key: "{name}", title: *name, text: total(&ready(i), units), onclick: move |()| app.open(Screen::Workouts(Page::New(i))) }
            }
        }
        h2 { "With exercises" }
        p { class: "muted", "For a hybrid race or a circuit. Press lap when you leave a station, and every one gets its own time." }
        div { class: "rows",
            for (i, (name, ..)) in CIRCUITS.iter().enumerate() {
                Row { key: "{name}", icon: Icon::Gym, title: *name, text: total(&circuit(i), units), onclick: move |()| app.open(Screen::Workouts(Page::Circuit(i))) }
            }
        }
    }
}

/// Where a step is: the part, and the place in a repeat.
type Place = (usize, Option<usize>);

fn step_at(workout: &Workout, place: Place) -> Option<Step> {
    match (workout.parts.get(place.0)?, place.1) {
        (Part::Once(step), None) => Some(step.clone()),
        (Part::Repeat { steps, .. }, Some(n)) => steps.get(n).cloned(),
        _ => None,
    }
}

fn put_step(workout: &mut Workout, place: Place, new: Step) {
    match (workout.parts.get_mut(place.0), place.1) {
        (Some(Part::Once(step)), None) => *step = new,
        (Some(Part::Repeat { steps, .. }), Some(n)) => {
            if let Some(step) = steps.get_mut(n) {
                *step = new;
            }
        }
        _ => {}
    }
}

/// Takes a step away, and a repeat that has none left.
fn remove_step(workout: &mut Workout, place: Place) {
    if let (Some(Part::Repeat { steps, .. }), Some(n)) = (workout.parts.get_mut(place.0), place.1) {
        if n < steps.len() {
            steps.remove(n);
        }
        if !steps.is_empty() {
            return;
        }
    }
    if place.0 < workout.parts.len() {
        workout.parts.remove(place.0);
    }
}

fn plain(kind: StepKind, seconds: f64) -> Step {
    Step::new(kind, Length::Seconds(seconds))
}

#[component]
fn Editor(first: Own) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let training = use_context::<Training>();
    let is_new = first.id.is_empty();
    let mut draft = use_signal(|| first.clone());
    let mut open = use_signal(|| None::<Place>);
    let now = draft.read().clone();
    let mut sports = app.sports();
    if !sports.contains(&first.sport) {
        sports.insert(0, first.sport);
    }
    let last = now.workout.parts.len().saturating_sub(1);
    let good = !now.workout.parts.is_empty() && !now.workout.name.trim().is_empty();
    let save = move || {
        let mut new = draft.peek().clone();
        new.workout.name = new.workout.name.trim().to_string();
        let mut list = own(app);
        match list.iter_mut().find(|o| o.id == new.id) {
            Some(old) => *old = new.clone(),
            None => {
                new.id = paceborne_tracker::link::now_ms().to_string();
                list.push(new.clone());
            }
        }
        keep(app, &list).then_some(new)
    };
    let delete = move |_| {
        let id = draft.peek().id.clone();
        let mut list = own(app);
        list.retain(|o| o.id != id);
        if keep(app, &list) {
            app.back();
            app.say("Workout deleted");
        }
    };
    rsx! {
        Head { title: if is_new { "New workout" } else { "Workout" }, sub: total(&now.workout, units),
            if !is_new { button { class: "icon-button", "aria-label": "Delete", onclick: delete, Glyph { icon: Icon::Trash } } }
        }
        section { class: "card form",
            label { class: "field",
                span { "Name" }
                input { initial_value: "{now.workout.name}", maxlength: 60, oninput: move |e| draft.write().workout.name = e.value() }
            }
            div { class: "chips", role: "group", "aria-label": "Sport",
                for s in sports {
                    button { key: "{s.key()}", class: "chip", "aria-pressed": "{now.sport == s}", onclick: move |_| draft.write().sport = s,
                        Glyph { icon: sport_icon(s), size: 20 } "{s.name()}"
                    }
                }
            }
        }
        for (i, part) in now.workout.parts.iter().cloned().enumerate() {
            div { key: "{i}", class: "own-part",
                match part {
                    Part::Once(step) => rsx! { StepButton { step, sport: now.sport, onclick: move |()| open.set(Some((i, None))) } },
                    Part::Repeat { times, steps } => rsx! {
                        div { class: "workout-repeat",
                            Stepper { label: "Repeats", text: if times == 1 { "once".to_string() } else { say!("{times} times") }, onstep: move |d: i32| {
                                if let Some(Part::Repeat { times, .. }) = draft.write().workout.parts.get_mut(i) {
                                    *times = times.saturating_add_signed(d).clamp(1, 99);
                                }
                            } }
                            for (n, step) in steps.into_iter().enumerate() {
                                StepButton { key: "{n}", step, sport: now.sport, onclick: move |()| open.set(Some((i, Some(n)))) }
                            }
                            button { class: "text-button", onclick: move |_| {
                                if let Some(Part::Repeat { steps, .. }) = draft.write().workout.parts.get_mut(i) {
                                    if steps.last().is_some_and(|s| s.station.is_some()) {
                                        steps.push(Step::at(some_station()));
                                        return;
                                    }
                                    let kind = if steps.last().is_some_and(|s| s.kind == StepKind::Work) { StepKind::Recover } else { StepKind::Work };
                                    steps.push(plain(kind, 60.0));
                                }
                            }, "Add a step to the repeat" }
                        }
                    },
                }
                div { class: "own-order",
                    button { class: "icon-button", "aria-label": "Move up", disabled: i == 0, onclick: move |_| draft.write().workout.parts.swap(i, i - 1),
                        Glyph { icon: Icon::Raise, size: 20 }
                    }
                    button { class: "icon-button", "aria-label": "Move down", disabled: i == last, onclick: move |_| draft.write().workout.parts.swap(i, i + 1),
                        Glyph { icon: Icon::Lower, size: 20 }
                    }
                }
            }
        }
        div { class: "own-add",
            button { class: "button second", onclick: move |_| draft.write().workout.parts.push(Part::Once(plain(StepKind::Work, 300.0))), Glyph { icon: Icon::Plus } "Step" }
            button { class: "button second", onclick: move |_| draft.write().workout.parts.push(Part::Repeat {
                times: 4,
                steps: vec![plain(StepKind::Work, 60.0), plain(StepKind::Recover, 60.0)],
            }), Glyph { icon: Icon::Plus } "Repeat" }
        }
        if good {
            div { class: "rows",
                Row { icon: Icon::Share, title: "Give it to a watch or bike computer", text: "A workout file (FIT) with all steps",
                    onclick: move |()| { let own = draft.peek(); crate::ways::share_workout(app, &own.workout, own.sport) }
                }
            }
        }
        div { class: "dock own-dock",
            button { class: "button second", disabled: !good, onclick: move |_| if save().is_some() { app.back(); crate::model::scroll_up(); app.say("Workout saved"); }, "Save" }
            button { class: "button lamp", disabled: !good, onclick: move |_| if let Some(o) = save() {
                let mut next = training.next;
                next.set(Some((o.sport, o.workout.clone())));
                app.replace(Screen::Workouts(Page::Edit(o.id)));
                app.open(Screen::Start(None));
            }, Glyph { icon: Icon::Go } "Start" }
        }
        if let Some((place, step)) = open.read().and_then(|p| Some((p, step_at(&now.workout, p)?))) {
            StepSheet {
                step,
                sport: now.sport,
                onchange: move |new| put_step(&mut draft.write().workout, place, new),
                ondelete: move |()| { open.set(None); remove_step(&mut draft.write().workout, place); },
                onclose: move |()| open.set(None),
            }
        }
    }
}

#[component]
fn StepButton(step: Step, sport: Sport, onclick: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let (units, weights) = (app.profile.read().units, app.profile.read().scales(false).weight);
    rsx! {
        button { class: "workout-step own-step", onclick: move |_| onclick.call(()),
            span { "{step.name()}" }
            b { "{step.station.as_ref().map_or_else(|| length_text(step.length, units), |s| s.load(weights))}" }
            if let Some(goal) = step.goal { span { class: "fine", "{goal_text(goal, sport, units)}" } }
        }
    }
}

const KINDS: [StepKind; 5] = [StepKind::WarmUp, StepKind::Work, StepKind::Recover, StepKind::Walk, StepKind::CoolDown];

enum Change {
    Kind(StepKind),
    Length(Length),
    Goal(Option<Goal>),
    Station(Option<Station>),
}

fn some_station() -> Station {
    Station { name: "Burpees".into(), times: Some(10), ..Station::default() }
}

/// What a station asks for, one more or one less. Below the smallest there is none.
fn more(now: Option<u32>, by: i32, sizes: [(u32, u32); 2]) -> Option<u32> {
    let old = now.unwrap_or(0);
    let near = |edge: u32| if by > 0 { old < edge } else { old <= edge };
    let step = sizes.iter().find(|s| near(s.0)).map_or(100, |s| s.1);
    Some(old.saturating_add_signed(by * step as i32).min(20_000)).filter(|n| *n > 0)
}

#[component]
fn StationFields(station: Station, onchange: EventHandler<Station>) -> Element {
    let now = use_memo(use_reactive!(|station| station));
    let weights = use_context::<App>().profile.read().scales(false).weight;
    rsx! {
        label { class: "field",
            span { "Exercise" }
            input { initial_value: "{now.peek().name}", maxlength: 40, oninput: move |e| onchange.call(Station { name: e.value(), ..now() }) }
        }
        Stepper { label: "Repeats", text: now().times.map_or_else(|| "No repeats".into(), |n| say!("{n} times")),
            onstep: move |d: i32| onchange.call(Station { times: more(now().times, d, [(30, 1), (100, 5)]), ..now() }) }
        Stepper { label: "Distance", text: now().meters.map_or_else(|| "No distance".into(), |m| say!("{m} m")),
            onstep: move |d: i32| onchange.call(Station { meters: more(now().meters, d, [(100, 10), (500, 50)]), ..now() }) }
        Stepper { label: "Weight", text: now().kg.map_or_else(|| "No weight".into(), |kg| weights.load(f64::from(kg))),
            onstep: move |d: i32| {
                // Plates come in 2.5 kg or 5 lb.
                let by = if weights == Units::Metric { 2.5 } else { (5.0 * POUND) as f32 };
                let kg = ((now().kg.unwrap_or(0.0) / by).round() * by + d as f32 * by).clamp(0.0, 400.0);
                onchange.call(Station { kg: Some(kg).filter(|k| *k > 0.0), ..now() });
            } }
        p { class: "muted", "The step lasts until you press the lap button." }
    }
}

#[component]
fn StepSheet(
    step: Step,
    sport: Sport,
    onchange: EventHandler<Step>,
    ondelete: EventHandler<()>,
    onclose: EventHandler<()>,
) -> Element {
    let units = use_context::<App>().profile.read().units;
    let set = {
        let step = step.clone();
        use_callback(move |new: Change| {
            let mut step = step.clone();
            match new {
                Change::Kind(kind) => (step.kind, step.station) = (kind, None),
                Change::Station(station) => {
                    (step.kind, step.length, step.goal) = (StepKind::Work, Length::Open, None);
                    step.station = station;
                }
                Change::Length(length) => step.length = length,
                Change::Goal(goal) => step.goal = goal,
            }
            onchange.call(step);
        })
    };
    // Where a new goal begins: a common speed of the sport, or an easy heart rate.
    let speed = if sport.rate() == Rate::Speed {
        7.0
    } else if sport.rate() == Rate::SwimPace {
        0.85
    } else {
        3.0
    };
    let (length, goal) = (step.length, step.goal);
    rsx! {
        Sheet { title: "Step", onclose,
            div { class: "sheet-list", role: "group", "aria-label": "Kind of step",
                for kind in KINDS {
                    button { key: "{kind.name()}", class: "chip", "aria-pressed": "{step.kind == kind && step.station.is_none()}", onclick: move |_| set.call(Change::Kind(kind)), "{kind.name()}" }
                }
                button { class: "chip", "aria-pressed": "{step.station.is_some()}", onclick: move |_| set.call(Change::Station(Some(some_station()))), "Exercise" }
            }
            if let Some(station) = step.station.clone() {
                StationFields { station, onchange: move |new| set.call(Change::Station(Some(new))) }
            } else {
            Segments {
                label: "Length",
                options: vec!["Time".into(), "Distance".into(), "Until lap".into()],
                chosen: match length { Length::Seconds(_) => 0, Length::Meters(_) => 1, Length::Open => 2 },
                onchange: move |i: usize| set.call(Change::Length([Length::Seconds(60.0), Length::Meters(units.long() / 2.0), Length::Open][i])),
            }
            if length == Length::Open {
                p { class: "muted", "The step lasts until you press the lap button." }
            } else {
                Stepper { label: "Length", text: length_text(length, units), onstep: move |d: i32| set.call(Change::Length(longer(length, d, units))) }
            }
            Segments {
                label: "Goal",
                options: vec!["No goal".into(), if sport.rate() == Rate::Speed { "Speed".into() } else { "Pace".into() }, "Heart rate".into()],
                chosen: match goal { None | Some(Goal::Power(..)) => 0, Some(Goal::Speed(..)) => 1, Some(Goal::Heart(..)) => 2 },
                onchange: move |i: usize| set.call(Change::Goal([None, Some(around(speed)), Some(Goal::Heart(130, 140))][i])),
            }
            if let Some(goal) = goal {
                Stepper { label: "Goal", text: goal_text(goal, sport, units), onstep: move |d: i32| set.call(Change::Goal(Some(faster(sport, goal, d, units)))) }
            }
            }
            button { class: "button full", onclick: move |_| onclose.call(()), "Done" }
            button { class: "text-button", onclick: move |_| ondelete.call(()), "Delete this step" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sport_has_fitting_choices() {
        let mine = Own { id: "a".into(), sport: Sport::Run, workout: Workout { name: "Mine".into(), ..ready(1) } };
        let run = choices(Sport::Run, std::slice::from_ref(&mine));
        assert_eq!(run.len(), READY.len() + 1);
        assert_eq!(sums_up(&run[1], Units::Metric), "8 \u{d7} 1 min, with 1:30 easy between");
        assert_ne!(sums_up(&run[READY.len()], Units::Metric), sums_up(&run[1], Units::Metric));
        let hybrid = choices(Sport::Hybrid, &[mine]);
        assert_eq!(hybrid.len(), CIRCUITS.len() + 1);
        assert_eq!(hybrid[0].name, CIRCUITS[0].0);
    }

    #[test]
    fn lengths_go_up_and_down_the_same_way() {
        for units in [Units::Metric, Units::Imperial] {
            for first in [Length::Seconds(30.0), Length::Meters(units.long() / 2.0)] {
                let mut now = first;
                for _ in 0..40 {
                    now = longer(now, 1, units);
                }
                for _ in 0..40 {
                    now = longer(now, -1, units);
                }
                let far = match (first, now) {
                    (Length::Seconds(a), Length::Seconds(b)) | (Length::Meters(a), Length::Meters(b)) => (a - b).abs(),
                    _ => f64::MAX,
                };
                assert!(far < 0.5, "{first:?} became {now:?}");
            }
        }
        assert_eq!(longer(Length::Seconds(5.0), -1, Units::Metric), Length::Seconds(5.0));
    }

    #[test]
    fn goals_move_in_even_steps() {
        let Goal::Speed(slow, fast) = faster(Sport::Run, around(1000.0 / 300.0), 1, Units::Metric) else { panic!() };
        assert!((1000.0 / f64::midpoint(slow, fast) - 295.0).abs() < 0.01);
        assert_eq!(faster(Sport::Run, Goal::Heart(130, 140), -1, Units::Metric), Goal::Heart(125, 135));
    }

    #[test]
    fn a_repeat_without_steps_goes_away() {
        let mut w = ready(1);
        remove_step(&mut w, (1, Some(0)));
        assert_eq!(w.parts.len(), 3);
        remove_step(&mut w, (1, Some(0)));
        assert_eq!(w.parts.len(), 2);
        remove_step(&mut w, (9, None));
        remove_step(&mut w, (0, None));
        assert_eq!(w.parts.len(), 1);
    }

    #[test]
    fn a_circuit_has_all_its_stations() {
        assert_eq!(total(&circuit(0), Units::Metric), "8 runs (8.00 km) and 8 stations");
        assert_eq!(total(&circuit(2), Units::Metric), "20 stations");
        assert_eq!(more(Some(1), -1, [(30, 1), (100, 5)]), None);
        assert_eq!(more(more(Some(100), 1, [(100, 10), (500, 50)]), -1, [(100, 10), (500, 50)]), Some(100));
    }

    #[test]
    fn totals_name_what_is_known() {
        let mut w = ready(1);
        assert_eq!(total(&w, Units::Metric), duration(600.0 + 8.0 * 150.0));
        w.parts.push(Part::Once(Step::new(StepKind::Work, Length::Open)));
        assert!(total(&w, Units::Metric).ends_with("you end yourself"));
    }
}
