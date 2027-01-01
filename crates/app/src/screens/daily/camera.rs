// SPDX-License-Identifier: Apache-2.0
//! Pulse from a fingertip on the camera, breathing from the chest in front of it. Pictures are
//! turned into a few numbers at once and never kept.

use super::{
    data::{now, Daily},
    parts::Why,
    voice,
};
use crate::{
    model::{App, Screen},
    system::{self, Frame},
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Ring, Row},
    },
};
use base64::{engine::general_purpose::STANDARD, Engine};
use dioxus::prelude::*;
use paceborne_diary::{record::Vital, Item};
use paceborne_health::{camera, Kind};
use paceborne_words::rsx;
use serde_json::json;
use std::time::Duration;

/// The seconds in which the camera gets used to the light, or the phone comes to rest.
const CALM_PULSE: f64 = 1.5;
const CALM_BREATH: f64 = 6.0;

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Ready,
    Runs,
    Found(f64),
    Nothing(&'static str),
}

/// What has been seen since the start.
#[derive(Default)]
struct Seen {
    points: Vec<(f64, f64)>,
    first: Option<f64>,
    last: f64,
    grid: Vec<u8>,
    width: usize,
    /// Since when there is no finger, or no chest.
    lost: Option<f64>,
    locked: bool,
    tried: f64,
}

impl Seen {
    fn seconds(&self) -> f64 {
        self.points.first().map_or(0.0, |p| self.last - p.0)
    }

    fn empty(&mut self) {
        self.points.clear();
        self.first = None;
        self.tried = 0.0;
        if self.locked {
            hold(false);
            self.locked = false;
        }
    }

    fn finger(&mut self, f: &Frame, grid: &[u8]) {
        self.last = f.t;
        if !camera::is_finger(f.red, f.blue, grid) {
            // One dark picture is not a finger that went away.
            if self.lost.get_or_insert(f.t).max(0.0) + 0.4 < f.t {
                self.empty();
            }
            return;
        }
        self.lost = None;
        let first = *self.first.get_or_insert(f.t);
        if f.t - first > CALM_PULSE * 0.6 && !self.locked {
            hold(true);
            self.locked = true;
        }
        if f.t - first > CALM_PULSE {
            self.points.push((f.t, f.light));
        }
    }

    fn chest(&mut self, f: &Frame, grid: Vec<u8>) {
        self.last = f.t;
        let first = *self.first.get_or_insert(f.t);
        if f.t - first > CALM_BREATH {
            match camera::shift(&self.grid, &grid, f.width) {
                Some(moved) => {
                    self.lost = None;
                    self.points.push((f.t, moved));
                }
                None => {
                    if self.lost.get_or_insert(f.t).max(0.0) + 3.0 < f.t {
                        self.points.clear();
                    }
                }
            }
        }
        (self.grid, self.width) = (grid, f.width);
    }
}

fn hold(on: bool) {
    system::ask(json!({ "do": "camera-hold", "on": on }));
}

fn stop() {
    system::ask(json!({ "do": "camera", "on": false }));
    voice::awake(false);
}

fn bytes(hex: &str) -> Vec<u8> {
    let digit = |c: u8| (c as char).to_digit(16).unwrap_or(0) as u8;
    hex.as_bytes().as_chunks::<2>().0.iter().map(|&[high, low]| digit(high) * 16 + digit(low)).collect()
}

/// A grey picture that a page can show.
fn picture(grid: &[u8], width: usize) -> Option<String> {
    let high = grid.len().checked_div(width).filter(|h| *h > 0)?;
    let line = width.next_multiple_of(4);
    let begin = 54 + 1024;
    let mut out = b"BM".to_vec();
    let mut word = |v: usize| out.extend((v as u32).to_le_bytes());
    [begin + line * high, 0, begin, 40, width, high, 1 | 8 << 16, 0, line * high, 2835, 2835, 256, 0]
        .into_iter()
        .for_each(&mut word);
    (0..=255).for_each(|i| out.extend([i, i, i, 0]));
    for row in grid.chunks_exact(width).rev() {
        out.extend(row);
        out.resize(out.len() + line - width, 0);
    }
    Some(format!("data:image/bmp;base64,{}", STANDARD.encode(out)))
}

/// The last seconds of the wave as a line in a box of 300 to 60.
fn line(values: &[f64]) -> String {
    let (low, high) = values.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    let wide = 300.0 / (values.len().max(2) - 1) as f64;
    let tall = 52.0 / (high - low).max(1e-6);
    let points = values.iter().enumerate();
    points.map(|(i, v)| format!("{:.1},{:.1}", i as f64 * wide, 4.0 + (high - v) * tall)).collect::<Vec<_>>().join(" ")
}

pub fn has(kind: Kind) -> bool {
    let phone = system::phone();
    if kind == Kind::Breathing {
        phone.front_camera
    } else {
        phone.lamp
    }
}

#[component]
pub fn CameraPage(kind: Kind) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let is_pulse = kind != Kind::Breathing;
    let (needs, most) = if is_pulse { (camera::PULSE_S, 60.0) } else { (camera::BREATH_S, 100.0) };
    let mut step = use_signal(|| Step::Ready);
    let mut asked = use_signal(|| false);
    let mut seen = use_signal(Seen::default);
    let mut early = use_signal(|| None::<f64>);
    let mut view = use_signal(|| None::<String>);

    let start = move || {
        let (mut step, mut seen, mut early, mut view) = (step, seen, early, view);
        drop(system::frames());
        seen.set(Seen::default());
        early.set(None);
        view.set(None);
        system::ask(json!({ "do": "camera", "on": true, "front": !is_pulse }));
        voice::awake(true);
        step.set(Step::Runs);
    };
    let mut end = move |to: Step| {
        stop();
        if matches!(to, Step::Found(_)) {
            voice::buzz(true);
        }
        step.set(to);
    };
    // The answer to the question of the phone.
    use_effect(move || {
        let _ = app.asked.read();
        if !*asked.peek() {
            return;
        }
        asked.set(false);
        if system::has(system::CAMERA) {
            start();
        } else {
            step.set(Step::Nothing(
                "The phone did not let Paceborne use the camera. You can allow it in the settings of the phone.",
            ));
        }
    });
    use_effect(move || {
        if !*app.awake.read() && *step.peek() == Step::Runs {
            end(Step::Ready);
        }
    });
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let frames = system::frames();
            if *step.peek() != Step::Runs || frames.is_empty() {
                continue;
            }
            if frames.iter().any(|f| f.failed) {
                end(Step::Nothing("The camera did not start. Another app may be using it."));
                continue;
            }
            let mut s = seen.write();
            for f in &frames {
                let grid = bytes(&f.grid);
                if is_pulse {
                    s.finger(f, &grid);
                } else {
                    s.chest(f, grid);
                }
            }
            if !is_pulse {
                view.set(picture(&s.grid, s.width));
            }
            let spent = s.seconds();
            if spent - s.tried < 2.0 {
                continue;
            }
            s.tried = spent;
            let from = s.last - needs;
            let part: Vec<_> = s.points.iter().copied().filter(|p| p.0 >= from).collect();
            drop(s);
            let value = if is_pulse { camera::pulse(&part) } else { camera::breaths(&part) };
            if spent < needs {
                early.set(value);
            } else if let Some(v) = value {
                end(Step::Found(v.round()));
            } else if spent > most {
                end(Step::Nothing(if is_pulse {
                    "No steady beat was found. Rest your hand on a table, press less, and keep still. Cold fingers make it harder."
                } else {
                    "No steady breathing was found. The chest has to be large in the picture, with light on it and nothing moving behind you."
                }));
            }
        }
    });
    use_drop(move || {
        if *step.peek() == Step::Runs {
            stop();
        }
    });

    let begin = move |_| {
        if system::has(system::CAMERA) {
            start();
        } else {
            asked.set(true);
            system::request(&[system::CAMERA]);
        }
    };
    let save = move |value: f64| {
        if daily.add(Item::Vital(Vital { vital: kind, value }), now().0, "Estimate with the camera") {
            app.back();
        }
    };
    let (title, topic) =
        if is_pulse { ("Pulse by camera", "camera-pulse") } else { ("Breathing by camera", "camera-breathing") };
    let now_step = step.read().clone();
    rsx! {
        Head { title }
        section { class: "card breathe",
            match now_step {
                Step::Ready => rsx! {
                    span { class: "empty-icon", Glyph { icon: Icon::Camera, size: 32 } }
                    if is_pulse {
                        ol { class: "how",
                            li { "Sit down and rest for a few minutes." }
                            li { "Lay a fingertip over the camera on the back and its lamp. Do not press." }
                            li { "Keep still for half a minute." }
                        }
                        p { class: "fine", "The lamp gets warm. Lift the finger if it is too warm." }
                    } else {
                        ol { class: "how",
                            li { "Lean the phone against something, a step away, with the screen towards you." }
                            li { "Your chest should fill the picture." }
                            li { "Sit still and breathe as always. It takes a little more than a minute." }
                        }
                    }
                    button { class: "button lamp", onclick: begin, "Start" }
                    p { class: "fine", "The camera is only used while you measure. No picture is kept or sent." }
                },
                Step::Runs => {
                    let s = seen.read();
                    let spent = s.seconds();
                    let part = (spent / needs).min(1.0);
                    let left = (needs - spent).max(0.0).ceil();
                    let word = match (is_pulse, s.first.is_some(), spent > 0.0) {
                        (true, false, _) => "Finger on the lens",
                        (_, _, false) => "Hold still",
                        _ if early.read().is_none() => "Looking",
                        _ => kind.unit(),
                    };
                    rsx! {
                        if is_pulse {
                            Ring { part, size: 208, tone: "heart",
                                if let Some(v) = *early.read() { b { "{v:.0}" } }
                                span { "{word}" }
                            }
                            svg { class: "wave", view_box: "0 0 300 60", preserve_aspect_ratio: "none", "aria-hidden": "true",
                                polyline { points: line(&camera::wave(&s.points, 5.0)) }
                            }
                        } else {
                            if let Some(src) = view.read().clone() { img { class: "small-view", src, alt: "What the camera sees" } }
                            svg { class: "wave", view_box: "0 0 300 60", preserve_aspect_ratio: "none", "aria-hidden": "true",
                                polyline { points: line(&camera::rise(&s.points, 20.0)) }
                            }
                            if let Some(v) = *early.read() { b { class: "beats", "{v:.0}" } }
                            span { "{word}" }
                        }
                        p { class: "breath-left", if spent > needs { "Still looking. Keep still." } else if spent > 0.0 { "{left:.0} seconds left" } else if is_pulse { "Cover the lens and the lamp." } else { "The phone has to stand still." } }
                        button { class: "button second", onclick: move |_| end(Step::Ready), "Stop" }
                    }
                },
                Step::Found(v) => rsx! {
                    span { class: "empty-icon", Glyph { icon: Icon::Check, size: 32 } }
                    p { class: "result", role: "status", b { "{v:.0}" } span { " {kind.unit()}" } }
                    p { class: "muted", if is_pulse { "An estimate. It counts as a resting pulse if you sat still before." } else { "An estimate." } }
                    div { class: "actions center",
                        button { class: "button second", onclick: move |_| start(), "Again" }
                        button { class: "button lamp", onclick: move |_| save(v), "Save" }
                    }
                },
                Step::Nothing(why) => rsx! {
                    span { class: "empty-icon", Glyph { icon: Icon::Alert, size: 32 } }
                    p { role: "status", "{why}" }
                    button { class: "button lamp", onclick: begin, "Try again" }
                },
            }
        }
        div { class: "rows",
            Row { icon: Icon::Pulse, tone: "heart", title: "{kind.name()} over time", onclick: move |()| app.open(Screen::Kind(kind)) }
        }
        Why { topic }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_becomes_a_picture() {
        assert_eq!(bytes("00ff7f"), [0, 255, 127]);
        let src = picture(&[1, 2, 3, 4, 5, 6], 3).unwrap();
        let file = STANDARD.decode(src.split_once(',').unwrap().1).unwrap();
        assert_eq!(file.len(), 54 + 1024 + 8);
        assert_eq!(file[2..6], (file.len() as u32).to_le_bytes());
        // The lowest row comes first.
        assert_eq!(file[1078..], [4, 5, 6, 0, 1, 2, 3, 0]);
        assert_eq!(picture(&[], 0), None);
    }

    #[test]
    fn a_finger_that_goes_away_starts_over() {
        let mut s = Seen::default();
        let frame = |t: f64, red: f64| Frame { t, red, blue: 90.0, light: 80.0, ..Frame::default() };
        (0..90).for_each(|i| s.finger(&frame(f64::from(i) / 30.0, 200.0), &[90; 48]));
        assert!(s.locked && s.seconds() > 1.3, "{}", s.seconds());
        s.finger(&frame(3.0, 128.0), &[90; 48]);
        assert!(s.seconds() > 1.3);
        (0..20).for_each(|i| s.finger(&frame(3.0 + f64::from(i) / 30.0, 128.0), &[90; 48]));
        assert_eq!((s.points.len(), s.first, s.locked), (0, None, false));
    }
}
