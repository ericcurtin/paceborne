// SPDX-License-Identifier: Apache-2.0
//! Interval workouts: the ready ones, and those the user builds from steps and repeats.

use super::training::{
    session::{goal_text, length_text},
    Training,
};
use crate::{
    model::{App, Screen},
    ui::{
        icons::{sport as sport_icon, Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Sheet, Stepper},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    sport::Rate,
    units::duration,
    workout::{Goal, Length, Part, Step, StepKind, Workout},
    Sport, Units,
};
use serde::{Deserialize, Serialize};

const KEY: &str = "own-workouts";

/// (name, rounds, hard, easy) in seconds
pub const READY: [(&str, u32, f64, f64); 5] = [
    ("Short and quick", 10, 30.0, 60.0),
    ("One minute", 8, 60.0, 90.0),
    ("Three minutes", 5, 180.0, 120.0),
    ("Long blocks", 3, 480.0, 180.0),
    ("Run and walk", 10, 60.0, 60.0),
];

pub fn ready(i: usize) -> Workout {
    let (name, rounds, hard, easy) = READY[i.min(READY.len() - 1)];
    Workout::intervals(name, 300.0, rounds, Length::Seconds(hard), Length::Seconds(easy), 300.0)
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

fn keep(app: App, list: &[Own]) -> bool {
    let fine = app.store().borrow().put(KEY, &list).is_ok();
    if !fine {
        app.warn("This could not be saved. Is the storage full?");
    }
    fine
}

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    List,
    /// A new one, which begins as one of the ready ones.
    New(usize),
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
    for placed in workout.steps() {
        match placed.step.length {
            Length::Seconds(s) => seconds += s,
            Length::Meters(m) => meters += m,
            Length::Open => open = true,
        }
    }
    let mut parts = Vec::new();
    if seconds > 0.0 {
        parts.push(duration(seconds));
    }
    if meters > 0.0 {
        parts.push(units.distance_named(meters));
    }
    if open {
        parts.push("steps that you end yourself".into());
    }
    parts.join(" and ")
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
        h2 { "Begin a new one from" }
        div { class: "rows",
            for (i, (name, ..)) in READY.iter().enumerate() {
                Row { key: "{name}", title: *name, text: total(&ready(i), units), onclick: move |()| app.open(Screen::Workouts(Page::New(i))) }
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
    Step { kind, length: Length::Seconds(seconds), goal: None }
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
                for s in app.sports() {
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
                            Stepper { label: "Repeats", text: if times == 1 { "once".to_string() } else { format!("{times} times") }, onstep: move |d: i32| {
                                if let Some(Part::Repeat { times, .. }) = draft.write().workout.parts.get_mut(i) {
                                    *times = times.saturating_add_signed(d).clamp(1, 99);
                                }
                            } }
                            for (n, step) in steps.into_iter().enumerate() {
                                StepButton { key: "{n}", step, sport: now.sport, onclick: move |()| open.set(Some((i, Some(n)))) }
                            }
                            button { class: "text-button", onclick: move |_| {
                                if let Some(Part::Repeat { steps, .. }) = draft.write().workout.parts.get_mut(i) {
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
            button { class: "button second", disabled: !good, onclick: move |_| if save().is_some() { app.back(); app.say("Workout saved"); }, "Save" }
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
    let units = use_context::<App>().profile.read().units;
    rsx! {
        button { class: "workout-step own-step", onclick: move |_| onclick.call(()),
            span { "{step.kind.name()}" }
            b { "{length_text(step.length, units)}" }
            if let Some(goal) = step.goal { span { class: "fine", "{goal_text(goal, sport, units)}" } }
        }
    }
}

const KINDS: [StepKind; 5] = [StepKind::WarmUp, StepKind::Work, StepKind::Recover, StepKind::Walk, StepKind::CoolDown];

enum Change {
    Kind(StepKind),
    Length(Length),
    Goal(Option<Goal>),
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
                Change::Kind(kind) => step.kind = kind,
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
                    button { key: "{kind.name()}", class: "chip", "aria-pressed": "{step.kind == kind}", onclick: move |_| set.call(Change::Kind(kind)), "{kind.name()}" }
                }
            }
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
            button { class: "button full", onclick: move |_| onclose.call(()), "Done" }
            button { class: "text-button", onclick: move |_| ondelete.call(()), "Delete this step" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn totals_name_what_is_known() {
        let mut w = ready(1);
        assert_eq!(total(&w, Units::Metric), duration(600.0 + 8.0 * 150.0));
        w.parts.push(Part::Once(Step { kind: StepKind::Work, length: Length::Open, goal: None }));
        assert!(total(&w, Units::Metric).ends_with("you end yourself"));
    }
}
