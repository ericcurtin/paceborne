// SPDX-License-Identifier: Apache-2.0
//! The fast parts of an interval session that was recorded without laps.

use super::parts::Why;
use crate::model::App;
use dioxus::prelude::*;
use paceborne_core::{units::clock, Point, Sport};
use paceborne_train::repeats::{repeats, Repeat};

#[component]
pub fn RepeatsCard(sport: Sport, points: Memo<Vec<Point>>) -> Element {
    let units = use_context::<App>().profile.read().units;
    let found = use_memo(use_reactive!(|sport| repeats(sport, &points.read())));
    let found = found.read();
    let Some(r) = found.as_ref() else { return rsx! {} };
    let rides = sport.is_ride();
    let hearts = r.parts.iter().any(|p| p.heart.is_some());
    let rate = |p: &Repeat| if rides { p.watts.unwrap_or(0.0) } else { p.meters / p.seconds };
    let best = r.parts.iter().map(rate).fold(0.1, f64::max);
    rsx! {
        section { class: "card",
            h2 { "{r.name(units)}" }
            p { "{r.words()}" }
            table { class: "plain",
                thead { tr {
                    th { scope: "col", "Fast part" }
                    th { scope: "col", "Time" }
                    if !rides { th { scope: "col", "{units.long_name()}" } }
                    th { scope: "col", if rides { "W" } else { "{units.rate_name(sport)}" } }
                    if hearts { th { scope: "col", "bpm" } }
                } }
                tbody {
                    for (i, p) in r.parts.iter().enumerate() {
                        tr { key: "{i}",
                            th { scope: "row",
                                "{i + 1}"
                                span { class: "meter lap", i { style: "width:{(rate(p) / best * 100.0):.0}%" } }
                                if let Some(rest) = p.rest { small { "{clock(rest)} rest" } }
                            }
                            td { "{clock(p.seconds)}" }
                            if !rides { td { "{units.distance(p.meters)}" } }
                            td { if rides { "{rate(p):.0}" } else { "{units.rate(sport, Some(rate(p)))}" } }
                            if hearts { td { {p.heart.map_or_else(|| "\u{2013}".to_string(), |h| format!("{h:.0}"))} } }
                        }
                    }
                }
            }
            p { class: "fine", if rides { "Found from your power, as there were no laps." } else { "Found from your pace, as there were no laps." } }
            Why { topic: "repeats" }
        }
    }
}
