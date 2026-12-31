// SPDX-License-Identifier: Apache-2.0
use super::{
    curves::{ticks, Curves, Series},
    parts::{Nothing, Why, Working},
    Training,
};
use crate::{
    model::{day_name, today, App, Screen},
    ui::{
        icons::Icon,
        parts::{Empty, Head},
    },
};
use chrono::{Days, NaiveDate};
use dioxus::prelude::*;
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

#[component]
pub fn Vo2() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let who = *training.who.read();
    let runs = of(&training.all.read());
    let now = today();
    let Some(value) = current(&runs, now) else {
        let missing = if who.max_heart().is_none() {
            "Your year of birth or your highest heart rate is needed. You can enter it in the settings."
        } else if who.rest_heart().is_none() {
            "Your resting heart rate is needed. It can come from a tracker, or you enter it under Zones."
        } else {
            "It takes two steady runs of ten minutes or more, outdoors and with a heart-rate sensor, within six weeks."
        };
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
    // One value a week, each from the six weeks before it.
    let first = runs.first().map_or(now, |r| r.0);
    let weeks = ((now - first).num_days() / 7).clamp(1, 52) as u64;
    let days: Vec<NaiveDate> = (0..=weeks).rev().map(|w| now - Days::new(w * 7)).collect();
    let values: Vec<Option<f64>> = days.iter().map(|d| current(&runs, *d)).collect();
    let known: Vec<f64> = values.iter().flatten().copied().collect();
    let (low, high) = known.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let grid: Vec<_> = ticks(low - 2.0, high + 2.0).into_iter().map(|v| (v, format!("{v:.0}"))).collect();
    let names: Vec<String> = days.iter().map(|d| d.format("Week to %-d %B %Y").to_string()).collect();
    let each = days.len().div_ceil(4).max(1);
    let marks: Vec<_> =
        days.iter().enumerate().step_by(each).map(|(i, d)| (i, d.format("%-d %b").to_string())).collect();
    let texts = values.iter().map(|v| v.map_or_else(String::new, |v| format!("{v:.1}"))).collect();
    let stands = standing(&who, value);
    rsx! {
        Head { title: "VO₂ max" }
        Working {}
        section { class: "card",
            div {
                p { class: "muted", "Estimate from your runs of the last six weeks" }
                p { class: "big", "{value:.0}" small { " ml per kg and minute" } }
            }
            if let Some(s) = stands {
                div { class: "scale", role: "img", "aria-label": "{s.band()} of your age group", i { style: "left:{s.percent.clamp(3.0, 97.0):.0}%" } }
                p { b { "{s.band()}" } " of people of your sex from {s.from_age} to {s.from_age + 9} years. The middle is {s.middle:.0}." }
            } else {
                p { class: "fine", "With your year of birth and your sex in the settings, it can be compared with others of your age." }
            }
            p { class: "fine", "A laboratory test can differ by several points in either direction. The direction over months says more than a single number." }
            Why { topic: "vo2-max" }
            if stands.is_some() { Why { topic: "vo2-standing", text: "Where the comparison comes from" } }
        }
        if known.len() > 1 {
            section { class: "card",
                h2 { "Over time" }
                Curves { label: "VO₂ max by week", series: vec![Series { name: "VO₂ max".into(), tone: "one", values, texts }], names, marks, grid }
            }
        }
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
