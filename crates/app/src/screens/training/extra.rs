// SPDX-License-Identifier: Apache-2.0
//! What the page of an activity says beyond what was recorded.

use super::{
    fitness::signed,
    parts::Why,
    records::text_of,
    zones::{ranges, ZoneBars},
    Page, Training,
};
use crate::{
    model::{day_name, App, Screen},
    ui::{
        charts::Dots,
        icons::Icon,
        parts::{Row, Stat},
    },
};
use chrono::Datelike;
use dioxus::prelude::*;
use paceborne_core::{
    sport::Rate,
    units::{clock, count},
    Point, Sport,
};
use paceborne_train::{
    best::power_by_second,
    courses,
    drift::Drift,
    effort::{weighted_power, work_kj, Method},
    facts, insight,
    repeats::Repeats,
    rest::{self, Fall},
    ride,
    zones::Zones,
};
use paceborne_words::{rsx, say};

/// The outing in a few sentences, and the best three things about it.
#[component]
pub fn InShort(id: String, points: Memo<Vec<Point>>, found: Memo<Option<Repeats>>) -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let words = use_memo(move || {
        let units = app.profile.read().units;
        let all = training.all.read();
        let this = all.iter().find(|i| i.id == id)?;
        let fast = found.read().as_ref().map(|r| r.name(units));
        Some((facts::summary(this, &all, &points.read(), units, fast.as_deref()), facts::top(this, &all)))
    });
    let Some((text, top)) = words.read().clone() else { return rsx! {} };
    if text.is_empty() && top.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "card",
            h2 { "In short" }
            p { class: "prose", {text.join(" ")} }
            if !top.is_empty() {
                ul { class: "facts", for fact in top { li { key: "{fact}", "{fact}" } } }
            }
        }
    }
}

/// Heart rates were measured, but nothing is known to hold them against.
#[component]
pub fn AgeRow() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    if training.who.read().max_heart().is_some() {
        return rsx! {};
    }
    rsx! {
        div { class: "rows",
            Row { icon: Icon::Heart, title: "Make your heart rate count", text: "Your year of birth or your highest heart rate is needed for zones and effort", onclick: move |()| app.open(Screen::Settings) }
        }
    }
}

/// Power from a meter, or a rough estimate for a ride without one.
#[component]
pub fn PowerCard(sport: Sport, points: Memo<Vec<Point>>) -> Element {
    let training = use_context::<Training>();
    let numbers = use_memo(move || {
        let points = points.read();
        let who = training.who.read();
        if points.iter().all(|p| p.power.is_none()) {
            let mean = ride::estimate(sport, who.weight_kg, &points)?;
            return Some((mean, None, None, None));
        }
        let watts = power_by_second(&points);
        let mean = watts.iter().sum::<f64>() / watts.len().max(1) as f64;
        let weighted = weighted_power(&points);
        let share = weighted.zip(who.threshold_power.filter(|_| sport.is_ride())).map(|(w, t)| w / t);
        Some((mean, weighted, share, Some(work_kj(&points))))
    });
    let Some((mean, weighted, share, work)) = *numbers.read() else { return rsx! {} };
    rsx! {
        section { class: "card",
            h2 { "Power" }
            dl { class: "stats",
                Stat { name: if work.is_some() { "Average" } else { "Average, estimate" }, value: "{mean.round()}", unit: "W" }
                if let Some(w) = weighted { Stat { name: "Weighted", value: "{w.round()}", unit: "W" } }
                if let Some(s) = share { Stat { name: "Of your threshold", value: "{(s * 100.0).round()}", unit: "%" } }
                if let Some(k) = work { Stat { name: "Work", value: count(k.round() as i64), unit: "kJ" } }
            }
            if work.is_some() {
                p { class: "fine", "In the weighted power hard parts count more, as they do for the body: the mean over 30 seconds, to the fourth power, averaged." }
            } else {
                p { class: "fine", "From your weight, your speed and the slopes, as if there were no wind." }
                Why { topic: "ride-power" }
            }
        }
    }
}

#[component]
pub fn Extra(id: String) -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let units = app.profile.read().units;
    let all = training.all.read();
    let Some(i) = all.iter().find(|i| i.id == id) else { return rsx! {} };
    let sport = i.entry.sport;
    let records = insight::records(&all);
    let reached: Vec<(String, String, usize)> =
        records.of(&id).into_iter().map(|(place, m)| (m.kind.name(), text_of(m, units), place)).collect();
    let zones = Zones::heart(&training.who.read(), sport).filter(|z| z.zones.len() == i.heart_zones.len());
    let timed: f64 = i.heart_zones.iter().sum();
    let same = insight::matched(&all, &id);
    let speeds: Vec<_> = same
        .iter()
        .filter(|i| i.entry.moving_s > 0.0)
        .map(|i| (i.entry.day, i.entry.meters / i.entry.moving_s))
        .collect();
    let trend = courses::trend(&speeds);
    let quickest = same.iter().map(|i| i.entry.moving_s.round()).fold(f64::MAX, f64::min);
    let first = same.iter().find(|i| i.entry.moving_s.round() <= quickest).map(|i| i.id.clone());
    let flat = i.flat_speed.filter(|_| sport.rate() == Rate::Pace && i.entry.ascent > 30.0);
    let course = training.course.read();
    let planned = course.plan.iter().flat_map(|p| &p.sessions).find(|s| s.activity.as_deref() == Some(id.as_str()));
    let planned = planned.map(|s| (s.id, format!("{} \u{b7} {}", s.kind.name(), day_name(s.day))));
    rsx! {
        if let Some((session, text)) = planned {
            div { class: "rows",
                Row { icon: Icon::Check, title: "Part of your plan", text, onclick: move |()| app.open(Screen::Training(Page::Session(session))) }
            }
        }
        if !reached.is_empty() {
            section { class: "card",
                h2 { if reached.iter().any(|r| r.2 == 1) { "A record" } else { "Among your best" } }
                for (name, value, place) in reached {
                    div { key: "{name}", class: "reached",
                        span { "{name}" }
                        b { "{value}" }
                        span { match place { 1 => "best ever", 2 => "2nd best", _ => "3rd best" } }
                    }
                }
            }
        }
        if app.activity(&id).is_some_and(|a| a.summary.avg_heart.is_some()) { AgeRow {} }
        if i.effort.is_some() || i.intensity.total() >= 1.0 || i.vo2.is_some() || flat.is_some() {
            section { class: "card",
                h2 { "Training effect" }
                dl { class: "stats",
                    if let Some(e) = &i.effort { Stat { name: "Effort", value: "{e.score:.0}" } }
                    if i.intensity.total() >= 1.0 { Stat { name: "Intensity", value: "{i.intensity.total():.0}", unit: "min" } }
                    if let Some(v) = i.vo2 { Stat { name: "VO₂ max, est.", value: "{v.value:.0}" } }
                    if let Some(v) = flat { Stat { name: "Pace on level ground", value: units.rate(sport, Some(v)), unit: units.rate_name(sport) } }
                }
                if let Some(e) = &i.effort { p { class: "fine",
                    "Effort {e.method.name()}. An hour as hard as you can is 100."
                    if e.method == Method::Sport { " Say how it felt, and it gets closer." }
                } }
                Why { topic: "effort" }
            }
        }
        if let Some(d) = i.drift { Heart { id: id.clone(), drift: d } }
        if let Some(f) = i.rest { Calmed { id: id.clone(), fall: f } }
        if let Some(z) = zones.filter(|_| timed > 60.0) {
            section { class: "card",
                h2 { "Heart-rate zones" }
                ZoneBars { names: z.zones.iter().map(|z| z.name.clone()).collect::<Vec<_>>(), ranges: ranges(&z, |v| format!("{v:.0}"), "bpm"), seconds: i.heart_zones.clone() }
                Why { topic: "heart-zones" }
            }
        }
        if same.len() > 1 {
            section { class: "card",
                h2 { "The same course, {same.len()} times" }
                if speeds.len() == same.len() && speeds.len() > 2 {
                    Dots { points: speeds.iter().map(|(day, v)| (f64::from(day.num_days_from_ce()), *v)).collect::<Vec<_>>(), chosen: same.iter().position(|i| i.id == id).unwrap_or(0), label: "Your speed here over time" }
                    p { class: "dots-days", span { "{day_name(speeds[0].0)}" } span { "higher is quicker" } span { "{day_name(speeds[speeds.len() - 1].0)}" } }
                }
                for other in same.iter().rev().take(6) {
                    {
                        let (key, here) = (other.id.clone(), other.id == id);
                        let behind = other.entry.moving_s.round() - quickest;
                        let place = match behind {
                            _ if first.as_ref() == Some(&key) => "quickest".into(),
                            0.0 => "the same".into(),
                            _ => format!("+{}", clock(behind)),
                        };
                        rsx! {
                            button { key: "{key}", class: if here { "reached here" } else { "reached" }, disabled: here, onclick: move |_| app.open(Screen::Activity(key.clone())),
                                span { "{day_name(other.entry.day)}" }
                                b { "{clock(other.entry.moving_s)}" }
                                span { "{place}" }
                            }
                        }
                    }
                }
                if let Some(t) = trend {
                    p { class: "fine", if t.fit < 0.2 { "Your pace here stays about the same." } else if t.per_month > 0.0 { "You are getting quicker here." } else { "You have been slower here lately." } }
                }
                Why { topic: "same-course" }
            }
        }
    }
}

/// How the heart kept up in a long even session, beside the ones before.
#[component]
fn Heart(id: String, drift: Drift) -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let units = app.profile.read().units;
    let all = training.all.read();
    let sport = all.iter().find(|i| i.id == id).map_or(Sport::Run, |i| i.entry.sport);
    let each = |d: Drift| if sport.is_ride() { say!("{:.0} J", d.mean() * 1000.0) } else { units.step(d.mean()) };
    let percent = |d: Drift| signed(d.percent());
    let before = insight::before(&all, &id, |i| i.drift);
    rsx! {
        section { class: "card",
            h2 { "Heart against " if sport.is_ride() { "power" } else { "pace" } }
            dl { class: "stats",
                Stat { name: "Drift", value: percent(drift), unit: "%" }
                Stat { name: "Each heartbeat", value: each(drift) }
            }
            p { "{drift.words()}" }
            for (i, d) in before.into_iter().take(4) {
                button { key: "{i.id}", class: "reached", onclick: { let id = i.id.clone(); move |_| app.open(Screen::Activity(id.clone())) },
                    span { "{day_name(i.entry.day)}" }
                    b { "{percent(d)} %" }
                    span { "{each(d)}" }
                }
            }
            Why { topic: "drift" }
        }
    }
}

/// How quickly the heart calmed down after an effort, beside the ones before.
#[component]
fn Calmed(id: String, fall: Fall) -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let all = training.all.read();
    let before = insight::before(&all, &id, |i| i.rest);
    let words = rest::words(fall, &before.iter().map(|b| b.1).collect::<Vec<_>>());
    rsx! {
        section { class: "card",
            h2 { "Heart after the effort" }
            dl { class: "stats",
                Stat { name: "In the first minute", value: signed(f64::from(-fall.beats())), unit: "bpm" }
                Stat { name: "From and to", value: "{fall.from} \u{2192} {fall.to}", unit: "bpm" }
            }
            if let Some(words) = words { p { "{words}" } }
            for (i, f) in before.into_iter().take(4) {
                button { key: "{i.id}", class: "reached", onclick: { let id = i.id.clone(); move |_| app.open(Screen::Activity(id.clone())) },
                    span { "{day_name(i.entry.day)}" }
                    b { "{signed(f64::from(-f.beats()))} bpm" }
                    span { "{f.from} \u{2192} {f.to}" }
                }
            }
            Why { topic: "heart-rest" }
        }
    }
}
