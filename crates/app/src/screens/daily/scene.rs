// SPDX-License-Identifier: Apache-2.0
//! Slow scenes for quiet times, drawn by the app. Every layer moves as a whole, which costs next to nothing.

use dioxus::prelude::*;
use paceborne_words::rsx;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    Sea,
    Rain,
    Wind,
    Stars,
    Nothing,
}

impl View {
    pub const ALL: [View; 5] = [View::Sea, View::Rain, View::Wind, View::Stars, View::Nothing];

    pub fn name(self) -> &'static str {
        match self {
            View::Sea => "Sea",
            View::Rain => "Rain",
            View::Wind => "Wind",
            View::Stars => "Stars",
            View::Nothing => "Nothing",
        }
    }

    /// What suits a session of quiet time.
    pub fn of_session(key: &str) -> View {
        match key {
            "evening" | "scan" | "train" | "hut" => View::Stars,
            "greenhouse" => View::Rain,
            "before-run" | "after-run" | "walk" | "desk" => View::Wind,
            "silence" => View::Nothing,
            _ => View::Sea,
        }
    }

    pub fn of_sound(name: &str) -> View {
        match name {
            "Rain" => View::Rain,
            "Sea" => View::Sea,
            "Wind" => View::Wind,
            _ => View::Stars,
        }
    }

    fn class(self) -> &'static str {
        match self {
            View::Sea => "vista sea",
            View::Rain => "vista rain",
            View::Wind => "vista wind",
            View::Stars | View::Nothing => "vista starry",
        }
    }
}

const WIDE: f64 = 400.0;
const HIGH: f64 = 240.0;

/// Spreads numbers evenly without a pattern that the eye finds. The same number gives the same place.
fn spread(i: usize, of: f64) -> f64 {
    (i as f64 * of).fract()
}

/// Places and sizes of one of three groups of stars. None stands where the words are.
fn stars(group: usize) -> Vec<(f64, f64, f64)> {
    let chance = |i: usize, salt: f64| (((i + group * 40) as f64 * 12.9898 + salt).sin() * 43_758.545).rem_euclid(1.0);
    (0..34)
        .map(|i| (chance(i, 0.0) * WIDE, chance(i, 78.233) * 185.0, 0.35 + 0.65 * chance(i, 37.719).powi(2)))
        .filter(|(x, y, _)| (x - WIDE / 2.0).abs() > 80.0 || (y - 106.0).abs() > 22.0)
        .collect()
}

/// Two views wide and the same in both halves, so that it can start again unseen.
fn waves(top: f64, up: f64, long: f64) -> String {
    let half = long / 2.0;
    let mut d = format!("M0 {top}q{} {} {half} 0", half / 2.0, -up);
    for _ in 1..(WIDE * 2.0 / half) as usize {
        d += &format!("t{half} 0");
    }
    d + &format!("V{HIGH}H0z")
}

/// Two views high and the same in both halves.
fn drops(count: usize, long: f64, shift: usize) -> String {
    (0..count)
        .flat_map(|i| {
            let (x, y) = (spread(i + shift, 0.618_034) * (WIDE + 20.0), spread(i + shift, 0.754_878) * HIGH);
            [y, y + HIGH].map(|y| format!("M{x:.0} {y:.0}l{:.1} {long}", -long / 7.0))
        })
        .collect()
}

fn blades(count: usize, high: f64, shift: usize) -> String {
    (0..count)
        .map(|i| {
            let x = (i as f64 + spread(i + shift, 0.618_034)) * WIDE / count as f64;
            let (h, lean) =
                (high * (0.6 + 0.4 * spread(i + shift, 0.754_878)), 6.0 + 8.0 * spread(i + shift, 0.569_84));
            format!("M{x:.0} {HIGH}q0 {:.0} {lean:.0} {:.0}", -h * 0.6, -h)
        })
        .collect()
}

#[component]
fn Layer(class: String, d: String, #[props(default = WIDE)] wide: f64, #[props(default = HIGH)] high: f64) -> Element {
    rsx! { svg { class, view_box: "0 0 {wide} {high}", preserve_aspect_ratio: "none", path { d } } }
}

/// The moving picture. What is inside lies on top of it. It stands still while `runs` is false.
#[component]
pub fn Scene(view: View, runs: bool, #[props(default)] class: String, children: Element) -> Element {
    if view == View::Nothing {
        return rsx! { div { class: "scene-text", {children} } };
    }
    let two = WIDE * 2.0;
    rsx! {
        div { class: "{view.class()} {class}", "data-still": if runs { "false" } else { "true" },
            div { class: "scene-back", "aria-hidden": "true",
                match view {
                    View::Sea => rsx! {
                        i { class: "moon" }
                        Layer { class: "one", wide: two, d: waves(128.0, 5.0, 80.0) }
                        i { class: "shine" }
                        Layer { class: "two", wide: two, d: waves(152.0, 9.0, 133.333_333) }
                        Layer { class: "three", wide: two, d: waves(180.0, 13.0, 200.0) }
                        Layer { class: "four", wide: two, d: waves(212.0, 16.0, 400.0) }
                    },
                    View::Rain => rsx! {
                        Layer { class: "far", d: "M0 150q60-50 120-20t120-20 160 30V240H0z" }
                        Layer { class: "near", d: "M0 190q90-50 190-10t210-20V240H0z" }
                        Layer { class: "fall slow", high: HIGH * 2.0, d: drops(60, 9.0, 0) }
                        Layer { class: "fall fast", high: HIGH * 2.0, d: drops(34, 18.0, 70) }
                    },
                    View::Wind => rsx! {
                        i { class: "cloud a" } i { class: "cloud b" } i { class: "cloud c" }
                        Layer { class: "far", d: "M0 150q70-46 150-14t250-26V240H0z" }
                        Layer { class: "near", d: "M0 196q120-44 230-12t170-10V240H0z" }
                        Layer { class: "grass back", d: blades(70, 62.0, 0) }
                        Layer { class: "grass front", d: blades(46, 44.0, 90) }
                    },
                    _ => rsx! {
                        for (n, name) in ["a", "b", "c"].into_iter().enumerate() {
                            svg { key: "{name}", class: "sky {name}", view_box: "0 0 {WIDE} {HIGH}", preserve_aspect_ratio: "xMidYMid slice",
                                for (i, (x, y, r)) in stars(n).into_iter().enumerate() {
                                    circle { key: "{i}", cx: "{x:.0}", cy: "{y:.0}", r: "{r:.2}" }
                                }
                            }
                        }
                        Layer { class: "far", d: "M0 190q50-34 110-8t120-14 170 10V240H0z" }
                        Layer { class: "near", d: "M0 214q100-26 200-6t200-8V240H0z" }
                    },
                }
            }
            div { class: "scene-text", {children} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_starts_again_unseen() {
        for long in [80.0, 400.0 / 3.0, 200.0, 400.0] {
            assert!((WIDE / long).fract().min(1.0 - (WIDE / long).fract()) < 1e-6);
            assert_eq!(waves(100.0, 5.0, long).matches('t').count() + 1, (WIDE * 2.0 / (long / 2.0)).round() as usize);
        }
        let rain = drops(10, 9.0, 0);
        assert_eq!(rain.matches('M').count(), 20);
    }

    #[test]
    fn stars_leave_the_words_alone() {
        for group in 0..3 {
            let all = stars(group);
            assert!(all.len() > 24 && all.iter().all(|s| s.0 < WIDE && s.1 < 185.0 && s.2 <= 1.0));
        }
        assert_ne!(stars(0), stars(1));
    }

    #[test]
    fn every_session_and_sound_has_a_scene() {
        for s in paceborne_mind::sessions::SESSIONS {
            assert_ne!(View::of_session(s.key), View::Nothing, "{}", s.key);
        }
        for s in super::super::sounds::SOUNDS {
            assert_ne!(View::of_sound(s.name), View::Nothing, "{}", s.name);
        }
    }
}
