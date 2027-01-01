// SPDX-License-Identifier: Apache-2.0
use super::{
    curves::{ticks, Curves, Series},
    parts::{Nothing, Why, Working},
    Training,
};
use crate::{
    model::{day_name, midnight, today, App, Screen},
    screens::daily::data::day_inside,
    ui::{
        icons::Icon,
        parts::{Empty, Head},
    },
};
use chrono::{Days, Local, NaiveDate, TimeZone as _};
use dioxus::prelude::*;
use paceborne_health::{Kind, Reading};
use paceborne_train::{
    insight::Insight,
    vo2::{current, standing, Estimate},
};

/// The estimates of single runs, oldest first.
pub fn of(all: &[Insight]) -> Vec<(NaiveDate, Estimate)> {
    let mut out: Vec<_> = all.iter().filter_map(|i| Some((i.entry.day, i.vo2?))).collect();
    out.sort_by_key(|v| v.0);
    out
}

/// A value that a tracker or a test gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Given {
    pub day: NaiveDate,
    pub value: f64,
    pub origin: String,
}

/// The values of trackers in the last year, oldest first.
pub fn given(app: App) -> Vec<Given> {
    let _ = app.origins.read();
    let now = midnight(today() + Days::new(1));
    let list = app.store().borrow().readings_of(Kind::Vo2Max, now - 365 * 86_400_000, now).unwrap_or_default();
    let given = |r: &Reading| {
        Some(Given {
            day: Local.timestamp_millis_opt(r.start_ms).earliest()?.date_naive(),
            value: r.value,
            origin: crate::system::origin_name(&r.origin),
        })
    };
    let mut out: Vec<Given> = list.iter().filter(|r| (10.0..=100.0).contains(&r.value)).filter_map(given).collect();
    out.sort_by_key(|g| g.day);
    out
}

/// The last value of a tracker that still says something about today.
pub fn latest(given: &[Given]) -> Option<&Given> {
    given.last().filter(|g| (today() - g.day).num_days() <= 90)
}

#[component]
pub fn Vo2() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let who = *training.who.read();
    let runs = of(&training.all.read());
    let now = today();
    let tracked = given(app);
    let last = latest(&tracked).cloned();
    let own = current(&runs, now);
    let missing = if who.max_heart().is_none() {
        "Your year of birth or your highest heart rate is needed. You can enter it in the settings."
    } else if who.rest_heart().is_none() {
        "Your resting heart rate is needed. It can come from a tracker, or you enter it under Zones."
    } else {
        "It takes two steady runs of ten minutes or more, outdoors and with a heart-rate sensor, within six weeks."
    };
    let Some(value) = own.or(last.as_ref().map(|g| g.value)) else {
        return rsx! {
            Head { title: "VO₂ max" }
            Working {}
            Nothing { div { class: "card",
                Empty { icon: Icon::Lungs, title: "Not enough to go by", text: missing,
                    if who.max_heart().is_none() { button { class: "button second", onclick: move |_| app.open(Screen::Settings), "Open settings" } }
                }
            } }
            Why { topic: "vo2-max" }
        };
    };
    // One value a week, each from the six weeks before it. A tracker's value counts for its week.
    let first = runs.first().map(|r| r.0).into_iter().chain(tracked.first().map(|g| g.day)).min().unwrap_or(now);
    let weeks = ((now - first).num_days() / 7).clamp(1, 52) as u64;
    let days: Vec<NaiveDate> = (0..=weeks).rev().map(|w| now - Days::new(w * 7)).collect();
    let values: Vec<Option<f64>> = days.iter().map(|d| current(&runs, *d)).collect();
    let in_week =
        |d: NaiveDate| tracked.iter().rev().find(|g| (0..7).contains(&(d - g.day).num_days())).map(|g| g.value);
    let theirs: Vec<Option<f64>> = days.iter().map(|d| in_week(*d)).collect();
    let known: Vec<f64> = values.iter().chain(&theirs).flatten().copied().collect();
    let (low, high) = known.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let grid: Vec<_> = ticks(low - 2.0, high + 2.0).into_iter().map(|v| (v, format!("{v:.0}"))).collect();
    let names: Vec<String> = days.iter().map(|d| d.format("Week to %-d %B %Y").to_string()).collect();
    let each = days.len().div_ceil(4).max(1);
    let marks: Vec<_> =
        days.iter().enumerate().step_by(each).map(|(i, d)| (i, d.format("%-d %b").to_string())).collect();
    let mut series = Vec::new();
    for (name, tone, values) in [("Your runs", "one", values), ("Tracker", "two", theirs)] {
        if values.iter().flatten().count() > 0 {
            let texts = values.iter().map(|v| v.map_or_else(String::new, |v| format!("{v:.1}"))).collect();
            series.push(Series { name: name.into(), tone, values, texts });
        }
    }
    let stands = standing(&who, value);
    let source = match &last {
        Some(g) if own.is_none() => format!("From {}, {}", g.origin, day_inside(g.day)),
        _ => "Estimate from your runs of the last six weeks".into(),
    };
    rsx! {
        Head { title: "VO₂ max" }
        Working {}
        section { class: "card",
            div {
                p { class: "muted", "{source}" }
                p { class: "big", "{value:.0}" small { " ml per kg and minute" } }
            }
            if let Some(s) = stands {
                div { class: "scale", role: "img", "aria-label": "{s.band()} of your age group", i { style: "left:{s.percent.clamp(3.0, 97.0):.0}%" } }
                p { b { "{s.band()}" } " of people of your sex from {s.from_age} to {s.from_age + 9} years. The middle is {s.middle:.0}." }
            } else {
                p { class: "fine", "With your year of birth and your sex in the settings, it can be compared with others of your age." }
            }
            p { class: "fine", "A laboratory test can differ by several points in either direction. The direction over months says more than a single number." }
            if let Some(g) = last.as_ref().filter(|_| own.is_some()) {
                p { class: "fine", "{g.origin} says {g.value:.0} ({day_inside(g.day)}). Both are estimates, each made in its own way." }
            }
            if own.is_none() { p { class: "fine", "For an estimate of our own: {missing}" } }
            Why { topic: "vo2-max" }
            if stands.is_some() { Why { topic: "vo2-standing", text: "Where the comparison comes from" } }
        }
        if known.len() > 1 {
            section { class: "card",
                h2 { "Over time" }
                Curves { label: "VO₂ max by week", series, names, marks, grid }
            }
        }
        if !runs.is_empty() {
            section { class: "card",
                h2 { "Single runs" }
                table { class: "plain",
                    thead { tr { th { "Day" } th { "Estimate" } th { "Steady time" } } }
                    tbody {
                        for (day, e) in runs.iter().rev().take(10) {
                            tr { td { "{day_name(*day)}" } td { "{e.value:.0}" } td { "{e.minutes:.0} min" } }
                        }
                    }
                }
            }
        }
    }
}
