// SPDX-License-Identifier: Apache-2.0
//! What happens by itself during a recording: pauses, laps and the screen.

use crate::{
    model::App,
    ui::{
        icons::{sport as sport_icon, Glyph},
        parts::{Head, Segments, Stepper, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::{units::Units, Sport};
use paceborne_session::cues::Every;

const LONG: [f64; 7] = [0.2, 0.4, 0.5, 1.0, 2.0, 5.0, 10.0];
const MINUTES: [f64; 7] = [1.0, 2.0, 3.0, 5.0, 10.0, 15.0, 30.0];

fn step(among: &[f64], now: f64, by: i32) -> f64 {
    let at = among.iter().position(|v| *v >= now - 1e-6).unwrap_or(among.len() - 1);
    among[at.saturating_add_signed(by as isize).min(among.len() - 1)]
}

#[component]
pub fn Recording() -> Element {
    let app = use_context::<App>();
    let p = app.profile.read();
    let mut sports: Vec<Sport> = app.sports().into_iter().filter(|s| s.is_outdoor()).collect();
    for s in [Sport::Run, Sport::Walk, Sport::Ride] {
        if !sports.contains(&s) {
            sports.push(s);
        }
    }
    let every = p.lap_every;
    let kind = match every {
        _ if !p.auto_lap => 0,
        Every::Minutes(_) => 2,
        _ => 1,
    };
    let long = if p.units == Units::Metric { "km" } else { "miles" };
    rsx! {
        Head { title: "Pauses, laps and the screen" }
        div { class: "columns",
            div {
                div { class: "rows",
                    Switch { title: "Pause by itself", text: "When you stand still. It goes on when you do.", on: p.auto_pause, onchange: move |on| app.set(|p| p.auto_pause = on) }
                }
                if p.auto_pause {
                    section { class: "card",
                        h2 { "For these sports" }
                        div { class: "chips wrap", role: "group", "aria-label": "Sports that pause by themselves",
                            for s in sports {
                                button { key: "{s.key()}", class: "chip", "aria-pressed": "{!p.no_auto_pause.contains(&s)}",
                                    onclick: move |_| app.set(|p| if !p.no_auto_pause.remove(&s) { p.no_auto_pause.insert(s); }),
                                    Glyph { icon: sport_icon(s), size: 20 } "{s.name()}"
                                }
                            }
                        }
                        p { class: "fine", "A step or a speed above standing still counts as moving. Time at rest is not part of your pace." }
                    }
                }
            }
            div {
                section { class: "card",
                    h2 { "Laps by themselves" }
                    Segments { label: "Laps", options: vec!["Off".into(), "Distance".into(), "Time".into()], chosen: kind,
                        onchange: move |i: usize| app.set(|p| {
                            p.auto_lap = i > 0;
                            match i {
                                1 => p.lap_every = Every::Long(1.0),
                                2 => p.lap_every = Every::Minutes(5.0),
                                _ => {}
                            }
                        }) }
                    match every {
                        _ if kind == 0 => rsx! {},
                        Every::Minutes(m) => rsx! {
                            Stepper { label: "A lap every", text: "{m} min", onstep: move |d: i32| app.set(|p| p.lap_every = Every::Minutes(step(&MINUTES, m, d))) }
                        },
                        Every::Long(n) => rsx! {
                            Stepper { label: "A lap every", text: "{n} {long}", onstep: move |d: i32| app.set(|p| p.lap_every = Every::Long(step(&LONG, n, d))) }
                        },
                        Every::Never => rsx! {},
                    }
                    p { class: "fine", "The lap button works as well. In a workout with steps, the steps are the laps." }
                }
                div { class: "rows",
                    Switch { title: "Keep the screen on", text: "While the page of a recording is open. It uses more battery.", on: p.keep_screen, onchange: move |on| app.set(|p| p.keep_screen = on) }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stay_inside_the_list() {
        assert_eq!(step(&LONG, 1.0, 1), 2.0);
        assert_eq!(step(&LONG, 0.2, -1), 0.2);
        assert_eq!(step(&MINUTES, 30.0, 1), 30.0);
        assert_eq!(step(&MINUTES, 4.0, 0), 5.0);
    }
}
