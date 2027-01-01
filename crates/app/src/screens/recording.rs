// SPDX-License-Identifier: Apache-2.0
//! What happens by itself: pauses, laps and the screen during a recording, and what is found when
//! nobody recorded.

use crate::{
    model::App,
    system,
    ui::{
        icons::{sport as sport_icon, Glyph},
        parts::{Head, Segments, Stepper, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::{units::Units, Sport};
use paceborne_session::cues::Every;
use paceborne_store::profile::Headset;
use paceborne_words::rsx;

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
    let phone = use_hook(system::phone);
    let share = move |on: bool| {
        if on && phone.android >= 31 && !system::has(system::ADVERTISE) {
            system::request(&[system::CONNECT, system::ADVERTISE]);
        }
        app.set(|p| p.share_heart = on);
    };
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
            }
            div {
                div { class: "rows",
                    if system::IS_ANDROID && phone.bluetooth {
                        Switch { title: "Send heart rate to gym machines", text: "During a recording, a treadmill or bike nearby can show the pulse of your strap or watch. So can any other receiver in the room.", on: p.share_heart, onchange: share }
                    }
                    Switch { title: "Keep the screen on", text: "While the page of a recording is open. It uses more battery.", on: p.keep_screen, onchange: move |on| app.set(|p| p.keep_screen = on) }
                }
                if system::IS_ANDROID || *app.sample.read() {
                    section { class: "card",
                        h2 { "Button of the headset" }
                        Segments { label: "Button of the headset", options: vec!["Music".into(), "Lap".into(), "Pause".into()],
                            chosen: match p.headset { Headset::Music => 0, Headset::Lap => 1, Headset::Pause => 2 },
                            onchange: move |i: usize| app.set(|p| p.headset = [Headset::Music, Headset::Lap, Headset::Pause][i]) }
                        p { class: "fine",
                            match p.headset {
                                Headset::Music => "It stays with your music player. With music from this app, one press stops it or lets it go on, and two take the next song.",
                                Headset::Lap => "One press ends the lap, two pause the recording or let it go on. Your music player does not get the button meanwhile.",
                                Headset::Pause => "One press pauses the recording or lets it go on, two end the lap. Your music player does not get the button meanwhile.",
                            }
                            " When the story asks you to choose, one press is the first answer and two are the second."
                        }
                    }
                }
                super::training::found::LeastCard {}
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
