// SPDX-License-Identifier: Apache-2.0
use super::training::{self, home};
use crate::{
    model::{date_of, day_name, local, today, use_view, week_of, App, Screen},
    ui::{
        icons::{sport, Glyph, Icon},
        parts::{Empty, Row, TabHead},
    },
};
use dioxus::prelude::*;
use paceborne_core::{sport::Rate, units::duration, Activity};
use paceborne_words::{rsx, say};

/// One activity in a list.
#[component]
pub fn ActivityRow(activity: Activity) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let s = &activity.summary;
    let when = local(activity.start_ms, activity.offset_min);
    let mut text = format!("{}, {}", day_name(when.date_naive()), when.format("%H:%M"));
    if activity.sport.rate() != Rate::None && s.avg_speed.is_some() {
        text += &say!(" \u{b7} {}\u{a0}{}", units.rate(activity.sport, s.avg_speed), units.rate_name(activity.sport));
    }
    let story = activity.extra.contains_key("mission");
    let id = activity.id.clone();
    rsx! {
        button { class: "row", onclick: move |_| app.open(Screen::Activity(id.clone())),
            span { class: if story { "badge lamp" } else { "badge" }, Glyph { icon: if story { Icon::Story } else { sport(activity.sport) }, size: 22 } }
            span { class: "row-text", b { "{activity.title()}" } span { "{text}" } }
            span { class: "row-value",
                if s.meters >= 10.0 { "{units.distance_named(s.meters)}" } else { "{duration(s.moving_s)}" }
            }
        }
    }
}

/// The page before the first activity: all that can be done without one.
#[component]
fn Begin() -> Element {
    let app = use_context::<App>();
    let deleted = use_hook(|| app.store().borrow().bin().is_ok_and(|b| !b.is_empty()));
    rsx! {
        div { class: "columns",
            div {
                div { class: "card",
                    Empty { icon: Icon::Run, title: "Nothing recorded yet", text: "Your runs, walks and rides will be listed here, week by week.",
                        button { class: "button lamp", onclick: move |_| app.open(Screen::Start(None)), "Record something" }
                        button { class: "button second", onclick: move |_| app.open(Screen::NewActivity), "Add one by hand" }
                    }
                }
                div { class: "rows",
                    Row { icon: Icon::Download, title: "Bring your activities along", text: "From the files of another app or a watch", onclick: move |()| app.open(Screen::Data) }
                    if deleted {
                        Row { icon: Icon::Trash, title: "Deleted activities", text: "They can be brought back", onclick: move |()| app.open(Screen::Bin) }
                    }
                }
            }
            div { home::PlanCard {} home::Links { first: true } }
        }
    }
}

#[component]
pub fn Train() -> Element {
    let app = use_context::<App>();
    let activities = app.activities.read();
    let units = app.profile.read().units;
    let mut shown = use_view("shown", || 40usize);
    if activities.is_empty() {
        return rsx! {
            TabHead { title: "Train" }
            training::found::FoundCard {}
            Begin {}
        };
    }
    let monday = week_of(today());
    let mut groups: Vec<(String, f64, Vec<Activity>)> = Vec::new();
    let mut last = None;
    for a in activities.iter().take(*shown.read()) {
        let week = week_of(date_of(a));
        if last != Some(week) {
            last = Some(week);
            let name = match (monday - week).num_days() / 7 {
                0 => "This week".to_string(),
                1 => "Last week".to_string(),
                _ => say!("Week of {}", day_name(week)),
            };
            groups.push((name, 0.0, Vec::new()));
        }
        if let Some(group) = groups.last_mut() {
            group.1 += a.summary.meters;
            group.2.push(a.clone());
        }
    }
    let more = activities.len() > *shown.read();
    rsx! {
        TabHead { title: "Train" }
        training::parts::Working {}
        training::found::FoundCard {}
        for g in super::edit::gear::worn_out(app) {
            Row { key: "{g.id}", icon: Icon::Alert, tone: "lamp", title: "{g.name} has reached its distance", text: "You asked to be reminded of it.", onclick: move |()| app.open(Screen::Gear) }
        }
        div { class: "columns",
            div { home::PlanCard {} training::advice::AdviceCard {} home::WeekCard {} }
            div { home::Tiles {} home::Links {} }
        }
        if activities.len() > 5 { training::find::FindButton {} }
        for (name, meters, list) in groups {
            section { key: "{name}",
                div { class: "section-head", style: "margin-bottom:.5rem",
                    h2 { "{name}" }
                    span { class: "muted", "{units.distance_named(meters)}" }
                }
                div { class: "rows",
                    for a in list { ActivityRow { key: "{a.id}", activity: a } }
                }
            }
        }
        if more {
            button { class: "button second full", onclick: move |_| shown += 60, "Show older ones" }
        }
        div { class: "actions",
            button { class: "button small second", onclick: move |_| app.open(Screen::NewActivity), "Add an activity" }
            button { class: "button small second", onclick: move |_| app.open(Screen::Bin), "Deleted activities" }
        }
    }
}
