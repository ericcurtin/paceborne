// SPDX-License-Identifier: Apache-2.0
//! Even sounds for falling asleep, made on the device while they play.

use super::{
    data::now,
    scene::{Scene, View},
    voice,
};
use crate::{
    model::App,
    screens::listen::tell,
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Segments},
    },
};
use dioxus::prelude::*;
use paceborne_words::rsx;
use std::time::Duration;

/// Noise through two filters, with slow waves in how loud it is.
pub struct Sound {
    pub name: &'static str,
    pub text: &'static str,
    /// Each step follows the one before, which makes the noise deep.
    pub deep: bool,
    /// What lies outside of these two tones is taken away, in hertz.
    pub from: u32,
    pub to: u32,
    /// Seconds of one wave, and how much quieter it gets, from 0 to 1. No waves with 0.
    pub wave: f64,
    pub depth: f64,
}

pub const SOUNDS: [Sound; 5] = [
    Sound { name: "Rain", text: "Steady and bright", deep: false, from: 700, to: 6000, wave: 0.0, depth: 0.0 },
    Sound { name: "Sea", text: "Slow waves", deep: true, from: 40, to: 1100, wave: 11.0, depth: 0.75 },
    Sound { name: "Wind", text: "Comes and goes", deep: false, from: 160, to: 520, wave: 17.0, depth: 0.6 },
    Sound {
        name: "Soft noise",
        text: "Covers voices and traffic",
        deep: false,
        from: 60,
        to: 1400,
        wave: 0.0,
        depth: 0.0,
    },
    Sound { name: "Deep noise", text: "Like a far engine", deep: true, from: 30, to: 320, wave: 0.0, depth: 0.0 },
];

const TIMES: [u32; 4] = [15, 30, 60, 480];
/// Seconds in which it becomes silent at the end.
const FADE: u32 = 40;

#[component]
pub fn SoundsPage() -> Element {
    let app = use_context::<App>();
    let mut plays = use_signal(|| None::<usize>);
    let mut end = use_signal(|| 0i64);
    let mut time = use_signal(|| 1usize);
    let mut left = use_signal(|| 0i64);
    let _ = use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if plays.peek().is_none() {
                continue;
            }
            let rest = (*end.peek() - now().0) / 60_000 + 1;
            if now().0 >= *end.peek() {
                plays.set(None);
                system::silent();
            } else if *left.peek() != rest {
                left.set(rest);
            }
        }
    });
    let stop = || {
        voice::quiet();
        system::silent();
    };
    use_drop(stop);
    let mut start = move |i: usize| {
        let minutes = TIMES[*time.peek()];
        voice::noise(&SOUNDS[i], minutes * 60, FADE);
        end.set(now().0 + i64::from(minutes) * 60_000);
        left.set(i64::from(minutes));
        plays.set(Some(i));
        tell(app, SOUNDS[i].name, "Sounds for the night", true, false);
        // Outside of the app there is only an end.
        document::eval("window.player=b=>{if(b!='play')document.querySelector('.row[aria-pressed=true]')?.click()}");
    };
    let on = *plays.read();
    rsx! {
        Head { title: "Sounds for the night" }
        section { class: "card form",
            Segments { label: "How long", options: ["15 min", "30 min", "1 h", "8 h"].map(String::from).to_vec(), chosen: *time.read(), onchange: move |i| { time.set(i); let now = *plays.peek(); if let Some(i) = now { start(i); } } }
            p { class: "muted", role: "status", if let Some(i) = on { "{SOUNDS[i].name}, {left} min left" } else { "Nothing plays." } }
        }
        if let Some(i) = on { Scene { view: View::of_sound(SOUNDS[i].name), runs: true, class: "alone" } }
        div { class: "rows",
            for (i, s) in SOUNDS.iter().enumerate() {
                button { key: "{s.name}", class: "row", "aria-pressed": "{on == Some(i)}", onclick: move |_| if *plays.peek() == Some(i) { stop(); plays.set(None); } else { start(i); },
                    span { class: "badge sleep", Glyph { icon: Icon::Voice, size: 22 } }
                    span { class: "row-text", b { "{s.name}" } span { "{s.text}" } }
                    span { class: "row-value", if on == Some(i) { "Stop" } else { "Play" } }
                }
            }
        }
        p { class: "fine", "The sounds are made on this device and become silent slowly at the end. They go on while the screen is dark and stop when you leave this page. Keep them quiet, and the phone away from your head." }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_can_be_heard() {
        for s in SOUNDS {
            assert!(s.from >= 20 && s.from * 2 <= s.to && s.to <= 12_000, "{}", s.name);
            assert!((0.0..1.0).contains(&s.depth) && (s.wave > 0.0) == (s.depth > 0.0), "{}", s.name);
        }
        assert!(TIMES.iter().all(|t| t * 60 > FADE * 2));
    }
}
