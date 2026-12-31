// SPDX-License-Identifier: Apache-2.0
use super::{parts::Why, Training};
use crate::{
    model::{day_name, today, App, Screen},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    units::duration,
    workout::{Goal, Length, Part, Step, Workout},
    Sport, Units,
};
use paceborne_train::plan::{Session, State};

pub fn length_text(length: Length, units: Units) -> String {
    match length {
        Length::Seconds(s) if s < 60.0 => format!("{s:.0} s"),
        Length::Seconds(s) if s % 60.0 >= 1.0 && s < 600.0 => {
            format!("{}:{:02} min", s as u32 / 60, s as u32 % 60)
        }
        Length::Seconds(s) => format!("{:.0} min", s / 60.0),
        Length::Meters(m) if m < 1000.0 => format!("{m:.0} m"),
        Length::Meters(m) => units.distance_named(m),
        Length::Open => "Until you press lap".into(),
    }
}

pub fn goal_text(goal: Goal, sport: Sport, units: Units) -> String {
    match goal {
        Goal::Speed(slow, fast) => {
            format!("{} to {} {}", units.rate(sport, Some(slow)), units.rate(sport, Some(fast)), units.rate_name(sport))
        }
        Goal::Heart(low, high) => format!("{low} to {high} bpm"),
        Goal::Power(low, high) => format!("{low} to {high} W"),
    }
}

#[component]
fn StepRow(step: Step, sport: Sport) -> Element {
    let units = use_context::<App>().profile.read().units;
    rsx! {
        div { class: "workout-step",
            span { "{step.kind.name()}" }
            b { "{length_text(step.length, units)}" }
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
        let note = format!("Made {word} by you.");
        training.change(move |c| {
            if let Some(s) = c.plan.as_mut().and_then(|p| p.sessions.iter_mut().find(|s| s.id == id)) {
                *s = new;
                s.changed = Some(note);
            }
        });
    };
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
            },
            State::Missed => rsx! { p { class: "muted", "This day has passed. Nothing has to be made up; the plan goes on from here." } },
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
                    Row { icon: Icon::Share, title: "Give it to a watch or bike computer", text: "A workout file (FIT) with all steps",
                        onclick: move |()| crate::ways::share_workout(app, &file.1, file.0)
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
                Why { topic: "plan-changes", text: "How the plan changes" }
                div { class: "dock",
                    button { class: "button lamp full", style: "min-height:4rem;font-size:1.1875rem", onclick: start, Glyph { icon: Icon::Go } if day == today() { "Get ready" } else { "Do it today" } }
                }
            },
        }
    }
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
