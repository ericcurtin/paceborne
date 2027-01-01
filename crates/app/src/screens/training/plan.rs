// SPDX-License-Identifier: Apache-2.0
use super::{
    parts::{Why, Working},
    session::steps_text,
    Page, Training,
};
use crate::{
    model::{today, use_view, week_of, App, Screen},
    ui::{
        icons::{sport as sport_icon, Glyph, Icon},
        parts::{Head, Row, Segments, Sheet, Stat, Stepper, Switch},
    },
    ways::share_file,
};
use chrono::{Datelike as _, Days, NaiveDate, Weekday};
use dioxus::prelude::*;
use paceborne_core::units::duration;
use paceborne_train::{
    insight,
    plan::{build, calendar, Aim, Level, Plan, Session, Setup, State, Targets, Trip},
};
use paceborne_words::{rsx, say, Dated};

const DAYS: [(Weekday, &str); 7] = [
    (Weekday::Mon, "Mon"),
    (Weekday::Tue, "Tue"),
    (Weekday::Wed, "Wed"),
    (Weekday::Thu, "Thu"),
    (Weekday::Fri, "Fri"),
    (Weekday::Sat, "Sat"),
    (Weekday::Sun, "Sun"),
];

#[component]
pub fn PlanPage() -> Element {
    let training = use_context::<Training>();
    let has = use_memo(move || training.course.read().plan.is_some());
    if *has.read() {
        rsx! { Running {} }
    } else {
        rsx! { Choose {} }
    }
}

#[component]
fn Choose() -> Element {
    let app = use_context::<App>();
    rsx! {
        Head { title: "Training plan" }
        p { class: "muted", "A plan starts from what you have done in the last four weeks. It changes when you miss a day, when you are tired and when you are ill, and it says why." }
        div { class: "rows",
            for aim in Aim::ALL {
                Row { key: "{aim.name()}", icon: sport_icon(aim.sport()), title: aim.name(), text: aim.about(), onclick: move |()| app.open(Screen::Training(Page::New(aim))) }
            }
        }
        Why { topic: "plans", text: "How a plan is made" }
    }
}

/// The best start: this Monday when the week is young, otherwise the next one.
fn first_monday(today: NaiveDate) -> NaiveDate {
    let monday = week_of(today);
    if today.weekday().num_days_from_monday() <= 1 {
        monday
    } else {
        monday + Days::new(7)
    }
}

/// Puts a plan in its third week in place, for the tour.
pub fn begin_earlier(training: Training, aim: Aim) {
    let now = today();
    let start = week_of(now) - Days::new(14);
    let plan = build(&Setup {
        aim,
        start,
        race_day: Some(start + Days::new(u64::from(aim.weeks().1) * 7 - 1)),
        days_per_week: 4,
        long_day: Weekday::Sun,
        free_days: Vec::new(),
        level: Level::from_log(&training.entries(), aim.sport(), start),
        targets: Targets { index: insight::running_index(&training.all.peek(), now), athlete: *training.who.peek() },
    });
    training.change(move |c| c.plan = Some(plan));
}

#[component]
pub fn New(aim: Aim) -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let (least, usual, most) = aim.weeks();
    let start = first_monday(today());
    let mut weeks = use_signal(move || usual);
    let mut days = use_signal(move || if aim == Aim::FirstFive || aim == Aim::GetBack { 3u8 } else { 4 });
    let mut long = use_signal(|| Weekday::Sun);
    let mut free = use_signal(Vec::<Weekday>::new);
    let mut dated = use_signal(|| false);
    let mut race = use_signal(move || start + Days::new(u64::from(usual) * 7 - 1));
    let with_event = aim.event().is_some();
    let end = if *dated.read() { *race.read() } else { start + Days::new(u64::from(*weeks.read()) * 7 - 1) };
    let level = Level::from_log(&training.entries(), aim.sport(), today());
    let plan = build(&Setup {
        aim,
        start,
        race_day: Some(end),
        days_per_week: *days.read(),
        long_day: *long.read(),
        free_days: free.read().clone(),
        level,
        targets: Targets {
            index: insight::running_index(&training.all.read(), today()),
            athlete: *training.who.read(),
        },
    });
    let hours = plan.weeks.iter().map(|w| w.minutes).fold(0.0, f64::max) * 60.0;
    let range = (start + Days::new(u64::from(least) * 7 - 1), start + Days::new(u64::from(most) * 7 - 1));
    let ready = plan.clone();
    rsx! {
        Head { title: aim.name() }
        Working {}
        p { class: "muted", "{aim.about()}" }
        section { class: "card",
            h2 { "Length" }
            if with_event {
                Segments { label: "Length", options: vec!["By weeks".into(), "To a day".into()], chosen: usize::from(*dated.read()), onchange: move |i| dated.set(i == 1) }
            }
            if *dated.read() {
                label { class: "field", span { "The day of the event" }
                    input { r#type: "date", value: "{race}", min: "{range.0}", max: "{range.1}",
                        onchange: move |e| match e.value().parse::<NaiveDate>() {
                            Ok(d) if (range.0..=range.1).contains(&d) => race.set(d),
                            _ => app.warn(say!("This plan needs {least} to {most} weeks: a day from {} to {}.", range.0.said("%-d %B"), range.1.said("%-d %B %Y"))),
                        }
                    }
                }
            } else {
                Stepper { label: "Weeks", text: "{weeks} weeks", onstep: move |d: i32| weeks.with_mut(|w| *w = w.saturating_add_signed(d).clamp(least, most)) }
            }
            p { class: "fine", "From {start.said(\"%A, %-d %B\")} to {end.said(\"%-d %B %Y\")}." }
        }
        section { class: "card",
            h2 { "Your week" }
            Stepper { label: "Training days", text: "{days} days", onstep: move |d: i32| days.with_mut(|n| *n = n.saturating_add_signed(d as i8).clamp(3, 6)) }
            div { class: "field", span { "The long one" }
                div { class: "words weekdays",
                    for (day, name) in DAYS {
                        button { key: "{name}", class: "chip", "aria-pressed": "{*long.read() == day}", onclick: move |_| { long.set(day); free.with_mut(|f| f.retain(|d| *d != day)); }, "{name}" }
                    }
                }
            }
            div { class: "field", span { "Never on" }
                div { class: "words weekdays",
                    for (day, name) in DAYS {
                        button { key: "{name}", class: "chip", disabled: *long.read() == day, "aria-pressed": "{free.read().contains(&day)}",
                            onclick: move |_| {
                                let mut list = free.read().clone();
                                if let Some(i) = list.iter().position(|d| *d == day) { list.remove(i); } else { list.push(day); }
                                if 7 - list.len() < usize::from(*days.read()) {
                                    app.warn("Fewer training days are needed for that.");
                                } else {
                                    free.set(list);
                                }
                            }, "{name}" }
                    }
                }
            }
        }
        section { class: "card",
            h2 { "What you get" }
            dl { class: "stats",
                Stat { name: "Sessions", value: "{plan.sessions.len()}" }
                Stat { name: "Longest week", value: duration(hours) }
                Stat { name: "Your last four weeks", value: duration(level.weekly * 60.0), unit: "a week" }
            }
            for text in &plan.advice { p { key: "{text}", class: "plan-note", Glyph { icon: Icon::Alert, size: 18 } "{text}" } }
            Why { topic: "plans", text: "How a plan is made" }
        }
        div { class: "dock",
            button { class: "button lamp full",
                onclick: move |_| {
                    let plan = ready.clone();
                    training.change(move |c| {
                        c.plan = Some(plan);
                        c.changes.clear();
                        c.changed = None;
                    });
                    app.replace(Screen::Training(Page::Plan));
                },
                "Begin this plan"
            }
        }
    }
}

#[component]
pub fn SessionRow(session: Session) -> Element {
    let app = use_context::<App>();
    let s = session;
    let id = s.id;
    let (icon, class) = match s.state {
        State::Done => (Icon::Check, "badge move"),
        State::Missed | State::Dropped => (Icon::Minus, "badge"),
        State::Planned if s.day == today() => (sport_icon(s.sport), "badge lamp"),
        State::Planned => (sport_icon(s.sport), "badge"),
    };
    let text = match s.state {
        State::Done => "Done",
        State::Missed => "Missed",
        State::Dropped => "Left out",
        State::Planned if s.changed.is_some() => "Changed",
        State::Planned => "",
    };
    rsx! {
        button { class: if matches!(s.state, State::Missed | State::Dropped) { "row locked" } else { "row" }, onclick: move |_| app.open(Screen::Training(Page::Session(id))),
            span { class, Glyph { icon, size: 22 } }
            span { class: "row-text", b { "{s.kind.name()}" } span { "{s.day.said(\"%A, %-d %B\")}" if !text.is_empty() { " \u{b7} {text}" } } }
            span { class: "row-value", "{duration(s.minutes * 60.0)}" }
        }
    }
}

#[component]
fn Running() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let mut ending = use_signal(|| false);
    let mut opened = use_view("opened", || None::<u32>);
    let course = training.course.read();
    let Some(plan): Option<&Plan> = course.plan.as_ref() else { return rsx! {} };
    let now = today();
    let current = plan.week_of(now).map_or(if now < plan.setup.start { 1 } else { u32::MAX }, |w| w.number);
    let (kept, passed) = plan.kept(now);
    let show = opened.read().unwrap_or(if current == u32::MAX { plan.weeks.len() as u32 } else { current });
    let over = now > plan.end();
    let give = move |()| {
        let (units, weights) = (app.profile.read().units, app.profile.read().scales(false).weight);
        let steps = |s: &Session| steps_text(&s.workout, s.sport, units, weights);
        let course = training.course.read();
        let Some(plan) = &course.plan else { return };
        share_file(app, "training-plan.ics", "text/calendar", calendar(plan, today(), chrono::Utc::now(), steps));
    };
    let fresh = course.changed.is_some_and(|d| (now - d).num_days() < 3) && !course.changes.is_empty();
    rsx! {
        Head { title: plan.setup.aim.name(),
            sub: if over { "Finished".to_string() } else if now < plan.setup.start { say!("Begins on {}", plan.setup.start.said("%-d %B")) } else { say!("Week {current} of {}", plan.weeks.len()) },
            button { class: "icon-button", "aria-label": "End this plan", onclick: move |_| ending.set(true), Glyph { icon: Icon::Trash, size: 22 } }
        }
        section { class: "card",
            div { class: "plan-weeks", role: "group", "aria-label": "Weeks",
                for w in &plan.weeks {
                    {
                        let n = w.number;
                        let most = plan.weeks.iter().map(|w| w.minutes).fold(1.0, f64::max);
                        rsx! {
                            button { key: "{n}", class: if n < current { "past" } else if n == current { "now" }, "aria-pressed": "{n == show}", "aria-label": "Week {n}, {w.phase.name()}, {duration(w.minutes * 60.0)}", onclick: move |_| opened.set(Some(n)),
                                i { style: "height:{(w.minutes / most * 100.0).max(6.0):.0}%" }
                            }
                        }
                    }
                }
            }
            dl { class: "stats",
                if passed > 0 { Stat { name: "Sessions done", value: "{kept} of {passed}" } }
                Stat { name: if plan.setup.aim.event().is_some() { "The day" } else { "Ends" }, value: plan.end().said("%-d %b") }
            }
        }
        if fresh {
            section { class: "card",
                h2 { "What changed" }
                for (i, c) in course.changes.iter().enumerate().filter(|(i, c)| course.changes[..*i].iter().all(|o| o.text != c.text)) {
                    p { key: "{i}", "{c.text}" }
                }
                Why { topic: "plan-changes", text: "How the plan changes" }
            }
        }
        for w in plan.weeks.iter().filter(|w| w.number == show) {
            div { key: "{w.number}", class: "section-head",
                h2 { "Week {w.number}: {w.phase.name()}" }
                span { class: "muted", "{duration(plan.sessions.iter().filter(|s| s.week == show && s.state != State::Dropped).map(|s| s.minutes * 60.0).sum())}" }
            }
        }
        div { class: "rows",
            for s in plan.sessions.iter().filter(|s| s.week == show) { SessionRow { key: "{s.id}", session: s.clone() } }
        }
        if !over {
            How {}
            div { class: "rows",
                Row { icon: Icon::Calendar, title: "Put it into your calendar", text: "A file with every session to come. A newer one moves what has changed", onclick: give }
            }
        }
        for text in &plan.advice { p { key: "{text}", class: "plan-note", Glyph { icon: Icon::Alert, size: 18 } "{text}" } }
        if *ending.read() {
            Sheet { title: "End this plan?", onclose: move |()| ending.set(false),
                p { class: "muted", "Your activities stay. The sessions that are still planned go." }
                button { class: "button bad full", onclick: move |_| { ending.set(false); training.change(|c| { c.plan = None; c.changes.clear(); c.changed = None; }); app.say("The plan has ended."); }, "End it" }
            }
        }
    }
}

/// What the person says about today.
#[component]
fn How() -> Element {
    let training = use_context::<Training>();
    let mut packing = use_signal(|| false);
    let status = training.course.read().status.clone();
    rsx! {
        section { class: "card",
            h2 { "How are your legs today?" }
            Segments { label: "Soreness", options: vec!["Fine".into(), "A little sore".into(), "Sore".into(), "Very sore".into()], chosen: usize::from(status.soreness.min(3)),
                onchange: move |i| training.feels(move |s| s.soreness = i as u8) }
        }
        div { class: "rows",
            Switch { title: "I am ill", text: "The plan waits until you switch this off", on: status.ill, onchange: move |on| training.feels(move |s| s.ill = on) }
            Switch { title: "I am going away", text: "Long and hard days go around the trip", on: status.trip.is_some() || *packing.read(),
                onchange: move |on: bool| {
                    packing.set(on);
                    if !on && status.trip.is_some() { training.feels(|s| s.trip = None); }
                } }
        }
        if status.trip.is_some() || *packing.read() { Away { trip: status.trip } }
    }
}

/// The days of a trip, and what is possible there.
#[component]
fn Away(trip: Option<Trip>) -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let mut draft = use_signal(|| trip.unwrap_or(Trip { from: today(), to: today() + Days::new(3), trains: true }));
    let new = *draft.read();
    let save = move |_| {
        if new.from > new.to || new.to < today() || (new.to - new.from).num_days() > 60 {
            app.warn("A trip ends after it begins, and lasts two months at most.");
            return;
        }
        training.feels(move |s| s.trip = Some(new));
        app.say("The plan goes around your trip.");
    };
    rsx! {
        section { class: "card",
            div { class: "pair",
                label { class: "field", span { "Away from" }
                    input { r#type: "date", value: "{new.from}", onchange: move |e| if let Ok(from) = e.value().parse() {
                        draft.with_mut(|t| { t.from = from; t.to = t.to.max(from); });
                    } }
                }
                label { class: "field", span { "Until" }
                    input { r#type: "date", value: "{new.to}", min: "{new.from}", onchange: move |e| if let Ok(to) = e.value().parse() { draft.write().to = to; } }
                }
            }
            Segments { label: "Training there", options: vec!["A little training".into(), "No training".into()], chosen: usize::from(!new.trains), onchange: move |i| draft.write().trains = i == 0 }
            if trip != Some(new) { button { class: "button lamp full", onclick: save, "Plan around it" } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_begins_on_a_near_monday() {
        let day = |s: &str| s.parse::<NaiveDate>().unwrap();
        assert_eq!(first_monday(day("2026-06-01")), day("2026-06-01"));
        assert_eq!(first_monday(day("2026-06-02")), day("2026-06-01"));
        assert_eq!(first_monday(day("2026-06-03")), day("2026-06-08"));
    }
}
