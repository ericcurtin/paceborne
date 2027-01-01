// SPDX-License-Identifier: Apache-2.0
use super::{parts::Why, Training};
use crate::{
    model::{day_name, local, today, App, Screen},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Sheet},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    units::duration,
    workout::{Goal, Length, Part, Step, Workout},
    Activity, Sport, Units,
};
use paceborne_train::plan::{Session, State};
use paceborne_words::{rsx, say};

pub fn length_text(length: Length, units: Units) -> String {
    match length {
        Length::Seconds(s) if s < 60.0 => say!("{s:.0} s"),
        Length::Seconds(s) if s % 60.0 >= 1.0 && s < 600.0 => {
            format!("{}:{:02} min", s as u32 / 60, s as u32 % 60)
        }
        Length::Seconds(s) => say!("{:.0} min", s / 60.0),
        Length::Meters(m) if m < 1000.0 => say!("{m:.0} m"),
        Length::Meters(m) => units.distance_named(m),
        Length::Open => "Until you press lap".into(),
    }
}

pub fn goal_text(goal: Goal, sport: Sport, units: Units) -> String {
    match goal {
        Goal::Speed(slow, fast) => {
            say!("{} to {} {}", units.rate(sport, Some(slow)), units.rate(sport, Some(fast)), units.rate_name(sport))
        }
        Goal::Heart(low, high) => say!("{low} to {high} bpm"),
        Goal::Power(low, high) => say!("{low} to {high} W"),
    }
}

/// The steps of a workout in words, one in a line.
pub fn steps_text(workout: &Workout, sport: Sport, units: Units, weights: Units) -> Vec<String> {
    let line = |s: &Step| {
        let what = s.station.as_ref().map_or_else(|| length_text(s.length, units), |s| s.load(weights));
        let goal = s.goal.map_or(String::new(), |g| format!(", {}", goal_text(g, sport, units)));
        format!("{}: {what}{goal}", s.name())
    };
    let part = |p: &Part| match p {
        Part::Once(s) => vec![line(s)],
        Part::Repeat { times, steps } => {
            let mut out = vec![say!("{times} times:")];
            out.extend(steps.iter().map(|s| format!("- {}", line(s))));
            out
        }
    };
    workout.parts.iter().flat_map(part).collect()
}

#[component]
fn StepRow(step: Step, sport: Sport) -> Element {
    let app = use_context::<App>();
    let (units, weights) = (app.profile.read().units, app.profile.read().scales(false).weight);
    rsx! {
        div { class: "workout-step",
            span { "{step.name()}" }
            b { "{step.station.as_ref().map_or_else(|| length_text(step.length, units), |s| s.load(weights))}" }
            if let Some(goal) = step.goal { span { class: "fine", "{goal_text(goal, sport, units)}" } }
        }
    }
}

/// The parts of a workout, repeats as one block.
#[component]
pub fn Steps(workout: Workout, sport: Sport) -> Element {
    rsx! {
        div { class: "workout",
            for (i, part) in workout.parts.into_iter().enumerate() {
                match part {
                    Part::Once(step) => rsx! { StepRow { key: "{i}", step, sport } },
                    Part::Repeat { times, steps } => rsx! {
                        div { key: "{i}", class: "workout-repeat",
                            b { "{times} times" }
                            for (n, step) in steps.into_iter().enumerate() { StepRow { key: "{n}", step, sport } }
                        }
                    },
                }
            }
        }
    }
}

#[component]
pub fn SessionPage(id: u32) -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let mut choosing = use_signal(|| false);
    let mut linking = use_signal(|| false);
    let course = training.course.read();
    let Some((session, setup)) =
        course.plan.as_ref().and_then(|p| Some((p.sessions.iter().find(|s| s.id == id)?.clone(), p.setup.clone())))
    else {
        return rsx! {
            Head { title: "Session" }
            Empty { icon: Icon::Info, title: "This session is gone", text: "The plan was changed or ended." }
        };
    };
    let day = session.day;
    let easy = session.easier(&setup.targets);
    let can_ease = session.kind.is_hard();
    // A fifth more or less, where that changes anything.
    let (longer, shorter) = (session.scaled(1.2), session.scaled(0.8));
    let longer = (longer.minutes > session.minutes + 1.0 && longer.minutes <= 300.0).then_some(longer);
    let shorter = (shorter.minutes < session.minutes - 1.0).then_some(shorter);
    let scaled = move |new: Session, word: &str| {
        let note = say!("Made {word} by you.");
        training.change(move |c| {
            if let Some(s) = c.plan.as_mut().and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)) {
                *s = new;
                s.changed = Some(note);
            }
        });
    };
    let others = session.others();
    let of_plan = setup.aim.sport();
    let targets = setup.targets;
    let swapped = session.clone();
    let exchange = move |sport: Sport| {
        let new = swapped.with_sport(sport, &targets);
        let note = if sport == of_plan {
            "Back to the sport of the plan.".to_string()
        } else {
            say!("{} instead, chosen by you. The time stays the same.", sport.name())
        };
        training.change(move |c| {
            if let Some(s) = c.plan.as_mut().and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)) {
                *s = new;
                s.changed = Some(note);
            }
        });
        choosing.set(false);
    };
    // What was done around that day could have been this session.
    let near: Vec<_> = app
        .activities
        .read()
        .iter()
        .filter(|a| {
            let on = local(a.start_ms, a.offset_min).date_naive();
            (on - day).num_days().abs() <= 3 && session.activity.as_deref() != Some(a.id.as_str())
        })
        .cloned()
        .collect();
    let link = move |to: Option<String>| {
        let mut linking = linking;
        linking.set(false);
        training.change(move |c| {
            if let Some(p) = &mut c.plan {
                p.link(id, to.as_deref(), today());
            }
        });
    };
    let can_link = !near.is_empty();
    let ready = (session.sport, session.workout.clone());
    let file = ready.clone();
    let start = move |_| {
        let mut next = training.next;
        next.set(Some(ready.clone()));
        app.open(Screen::Start(None));
    };
    rsx! {
        Head { title: session.kind.name(), sub: "{day_name(day)} \u{b7} about {duration(session.minutes * 60.0)}" }
        if let Some(changed) = &session.changed { p { class: "plan-note", Glyph { icon: Icon::Info, size: 18 } "{changed}" } }
        section { class: "card",
            p { "{session.purpose}" }
            Steps { workout: session.workout.clone(), sport: session.sport }
            if !session.reason.is_empty() { p { class: "fine", "Why now: {session.reason}" } }
        }
        match session.state {
            State::Done => rsx! {
                if let Some(a) = session.activity.clone().and_then(|id| app.activity(&id)) {
                    h2 { "Done" }
                    div { class: "rows", crate::screens::train::ActivityRow { activity: a } }
                }
                div { class: "actions",
                    if can_link { button { class: "button second small", onclick: move |_| linking.set(true), "It was another one" } }
                    button { class: "button second small", onclick: move |_| link(None), "It was not this one" }
                }
            },
            State::Missed => rsx! {
                p { class: "muted", "This day has passed. Nothing has to be made up; the plan goes on from here." }
                if can_link { div { class: "actions", button { class: "button second small", onclick: move |_| linking.set(true), "I did it" } } }
            },
            State::Dropped => rsx! { p { class: "muted", "The plan has left this session out." } },
            State::Planned => rsx! {
                div { class: "rows",
                    if can_ease {
                        Row { icon: Icon::Minus, title: "Make it easier", text: "The same time, all of it easy",
                            onclick: move |()| {
                                let easy = easy.clone();
                                training.change(move |c| if let Some(s) = c.plan.as_mut().and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)) {
                                    *s = easy;
                                    s.changed = Some("Made easier by you.".into());
                                });
                            }
                        }
                    }
                    if let Some(new) = shorter {
                        Row { icon: Icon::Minus, title: "Make it shorter", text: "About {duration(new.minutes * 60.0)}", onclick: move |()| scaled(new.clone(), "shorter") }
                    }
                    if let Some(new) = longer {
                        Row { icon: Icon::Plus, title: "Make it longer", text: "About {duration(new.minutes * 60.0)}", onclick: move |()| scaled(new.clone(), "longer") }
                    }
                    if !others.is_empty() {
                        Row { icon: Icon::Swap, title: "With other equipment", text: "The same time on a bike, in the pool or on a machine",
                            onclick: move |()| choosing.set(true)
                        }
                    }
                    Row { icon: Icon::Share, title: "Give it to a watch or bike computer", text: "A workout file (FIT) with all steps",
                        onclick: move |()| crate::ways::share_workout(app, &file.1, file.0)
                    }
                    if can_link {
                        Row { icon: Icon::Check, title: "I did it already", text: "Choose the activity that it was", onclick: move |()| linking.set(true) }
                    }
                    if day >= today() {
                        Row { icon: Icon::Close, title: "I cannot train on this day", text: "The plan looks for another one, or leaves it out",
                            onclick: move |()| {
                                training.change(|c| if !c.status.busy.contains(&day) { c.status.busy.push(day) });
                                app.back();
                                app.say("The plan has been fitted.");
                            }
                        }
                    }
                }
                if *choosing.read() {
                    Sheet { title: "With other equipment", onclose: move |()| choosing.set(false),
                        div { class: "rows",
                            for sport in others {
                                Row { key: "{sport.key()}", icon: crate::ui::icons::sport(sport), title: sport.name(),
                                    onclick: { let exchange = exchange.clone(); move |()| exchange.clone()(sport) }
                                }
                            }
                        }
                    }
                }
                Why { topic: "plan-changes", text: "How the plan changes" }
                div { class: "dock",
                    button { class: "button lamp full", style: "min-height:4rem;font-size:1.1875rem", onclick: start, Glyph { icon: Icon::Go } if day == today() { "Get ready" } else { "Do it today" } }
                }
            },
        }
        if *linking.read() {
            Sheet { title: "Which one was it?", onclose: move |()| linking.set(false),
                div { class: "rows",
                    for a in near {
                        Row { key: "{a.id}", icon: crate::ui::icons::sport(a.sport), title: a.title(), text: done_text(&a, app.profile.read().units),
                            onclick: { let id = a.id.clone(); move |()| link(Some(id.clone())) }
                        }
                    }
                }
            }
        }
    }
}

fn done_text(a: &Activity, units: Units) -> String {
    let when = local(a.start_ms, a.offset_min);
    let s = &a.summary;
    let much = if s.meters >= 10.0 { units.distance_named(s.meters) } else { duration(s.moving_s) };
    format!("{}, {} \u{b7} {much}", day_name(when.date_naive()), when.format("%H:%M"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_read_like_a_coach_says_them() {
        let text = |l| length_text(l, Units::Metric);
        assert_eq!(text(Length::Seconds(30.0)), "30 s");
        assert_eq!(text(Length::Seconds(90.0)), "1:30 min");
        assert_eq!(text(Length::Seconds(480.0)), "8 min");
        assert_eq!(text(Length::Meters(400.0)), "400 m");
        assert_eq!(goal_text(Goal::Heart(140, 152), Sport::Run, Units::Metric), "140 to 152 bpm");
    }
}
