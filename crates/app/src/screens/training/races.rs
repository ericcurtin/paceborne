// SPDX-License-Identifier: Apache-2.0
use super::{
    curves::{ticks, Curves, Series},
    parts::{Nothing, Why, Working},
    Training,
};
use crate::{
    model::{day_name, today, App},
    screens::daily::data::day_inside,
    ui::{
        icons::Icon,
        parts::{Empty, Head, Stat},
    },
};
use chrono::Days;
use dioxus::prelude::*;
use paceborne_core::{units::clock, Sport};
use paceborne_train::{
    insight,
    race::{self, rough, Prediction},
};
use paceborne_words::{rsx, Dated};

pub const DISTANCES: [(f64, &str); 5] = [
    (5000.0, "5 km"),
    (10_000.0, "10 km"),
    (16_093.4, "10 miles"),
    (race::HALF, "Half marathon"),
    (race::MARATHON, "Marathon"),
];

#[component]
pub fn Races() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let units = app.profile.read().units;
    let shown = insight::shown(&training.all.read());
    let list: Vec<(Prediction, &str)> =
        DISTANCES.iter().filter_map(|(m, name)| Some((race::predict(&shown, *m, today())?, *name))).collect();
    let index = insight::running_index(&training.all.read(), today());
    let Some((first, _)) = list.first().copied() else {
        return rsx! {
            Head { title: "Race times" }
            Working {}
            Nothing { div { class: "card",
                Empty { icon: Icon::Clock, title: "One quicker run is needed", text: "From a run of at least 1.5 km in the last three months, this page says what you could reach over other distances." }
            } }
        };
    };
    let from = first.from;
    let entered = app.profile.read().threshold_speed.is_some();
    rsx! {
        Head { title: "Race times" }
        Working {}
        section { class: "rows",
            for (p, name) in list {
                div { key: "{name}", class: "race",
                    div { h3 { "{name}" } span { class: "muted", "{units.rate(Sport::Run, Some(p.meters / p.likely))} {units.rate_name(Sport::Run)}" } }
                    div { b { "{rough(p.likely)}" } span { class: "muted", "{rough(p.fast)} to {rough(p.slow)}" } }
                }
            }
        }
        Trend {}
        section { class: "card",
            h2 { "Where this comes from" }
            p { "Your 5 km estimate rests on {units.distance_named(from.meters)} in {clock(from.seconds)}, {day_inside(from.day)}"
                if from.race { ", a race." } else { ", in training. A race or a run at full effort makes it better." }
            }
            p { class: "muted", "The large number is the likely time on a flat course in good weather, the small ones a very good and a hard day. A distance far from what you have run is less certain, and no formula knows whether you did the long runs." }
            dl { class: "stats",
                if let Some(i) = index { Stat { name: "Running index", value: "{i:.1}" } }
                if let Some(v) = training.who.read().threshold_speed {
                    Stat { name: if entered { "Threshold pace, entered" } else { "Threshold pace, estimate" }, value: units.rate(Sport::Run, Some(v)), unit: units.rate_name(Sport::Run) }
                }
            }
            Why { topic: "race-times" }
        }
    }
}

const WEEKS: usize = 26;

/// What the page would have said on the last day of each week of half a year.
#[component]
fn Trend() -> Element {
    let training = use_context::<Training>();
    let weeks = use_memo(move || {
        let shown = insight::shown(&training.all.read());
        let day = |back: usize| today() - Days::new(back as u64 * 7);
        let of = |back| (day(back), race::predict(&shown, 10_000.0, day(back)).map(|p| p.likely));
        (0..WEEKS).rev().map(of).collect::<Vec<_>>()
    });
    let weeks = weeks.read();
    let values: Vec<Option<f64>> = weeks.iter().map(|w| w.1).collect();
    let known = || values.iter().flatten().copied();
    if known().count() < 4 {
        return rsx! {};
    }
    let (low, high) = (known().fold(f64::MAX, f64::min), known().fold(0.0, f64::max));
    // Whole minutes on the axis, and at least two of them.
    let (low, high) = ((low / 60.0).floor(), (high / 60.0).ceil());
    let mut grid: Vec<(f64, String)> =
        ticks(low, high).into_iter().filter(|m| m.fract() == 0.0).map(|m| (m * 60.0, clock(m * 60.0))).collect();
    if grid.len() < 2 {
        grid = [low, high].map(|m| (m * 60.0, clock(m * 60.0))).to_vec();
    }
    let series = Series {
        name: "10 km".into(),
        tone: "one",
        texts: values.iter().map(|v| v.map_or_else(String::new, rough)).collect(),
        values: values.clone(),
    };
    let marks = [0, WEEKS / 2, WEEKS - 1].map(|i| (i, weeks[i].0.said("%-d %b"))).to_vec();
    rsx! {
        section { class: "card",
            h2 { "Over half a year" }
            Curves { label: "Likely time for 10 km by week", series: vec![series], names: weeks.iter().map(|w| day_name(w.0)).collect::<Vec<_>>(), marks, grid }
            p { class: "fine", "The likely time for 10 km at the end of each week, from the runs of the three months before it. Lower is faster." }
        }
    }
}
