// SPDX-License-Identifier: Apache-2.0
//! The sensors of the user while the Start page is open: the heart rate shows before the start, and
//! our app on a watch can begin the recording.

use super::meters::listen;
use crate::{
    model::App,
    system::{self, Sent},
};
use dioxus::prelude::*;
use paceborne_device::{wrist, Reading, Wish};
use serde_json::json;
use std::time::Duration;

/// What the sensors of the Start page sent.
#[derive(Clone, Copy, PartialEq)]
pub struct Early {
    pub beat: Signal<Option<u8>>,
    /// The watches, by their addresses.
    watches: Signal<Vec<String>>,
    /// Somebody touched Start on the watch.
    start: Signal<bool>,
}

impl Early {
    pub fn new() -> Early {
        Early { beat: Signal::new(None), watches: Signal::new(Vec::new()), start: Signal::new(false) }
    }
}

/// Something came from a device.
pub fn take(app: App, sent: &Sent) {
    let Early { mut beat, mut watches, mut start } = app.early;
    if !app.profile.peek().sensors.iter().any(|s| s.address == sent.address) {
        return;
    }
    for reading in paceborne_device::Sensor::default().value(sent.number, &sent.bytes) {
        match reading {
            Reading::Heart(bpm) => beat.set(Some(bpm)),
            Reading::NoContact => beat.set(None),
            Reading::Wish(Wish::Hello) => {
                watches.with_mut(|w| {
                    w.retain(|a| *a != sent.address);
                    w.push(sent.address.clone());
                });
            }
            Reading::Wish(Wish::Start) => start.set(true),
            _ => {}
        }
    }
}

/// The pulse of this moment for a page that needs it, from the sensors of the user.
pub fn use_beat(app: App, wanted: bool) -> Signal<Option<u8>> {
    let mut beat = app.early.beat;
    use_effect(move || {
        beat.set(None);
        let sensors = app.profile.peek().sensors.clone();
        if wanted && !sensors.is_empty() && !*app.sample.peek() {
            listen(&sensors);
        }
    });
    use_drop(move || {
        if wanted {
            listen(&[]);
            beat.set(None);
        }
    });
    use_future(move || async move {
        // The made-up person calms down a little.
        let mut second = 0.0f64;
        while wanted && *app.sample.peek() {
            tokio::time::sleep(Duration::from_secs(1)).await;
            second += 1.0;
            beat.set(Some((61.0 + 9.0 * (-second / 90.0).exp() + 2.0 * (second * 0.6).sin()).round() as u8));
        }
    });
    beat
}

fn tell(app: App, lines: &[&str]) {
    for address in app.early.watches.peek().iter() {
        system::ask(json!({ "do": "tell", "address": address, "number": wrist::TELL, "bytes": wrist::message(lines) }));
    }
}

/// Listens while the page is open. `go` does what the button Start does, and says whether the
/// recording began; `title` is what would begin.
pub fn use_early(app: App, title: String, mut go: impl FnMut() -> bool + 'static) {
    let Early { mut beat, mut watches, mut start } = app.early;
    use_effect(move || {
        beat.set(None);
        watches.set(Vec::new());
        start.set(false);
        let sensors = app.profile.peek().sensors.clone();
        if !sensors.is_empty() && !*app.sample.peek() {
            listen(&sensors);
        }
    });
    use_drop(move || {
        listen(&[]);
        beat.set(None);
    });
    // The watch believes that the phone is away when it hears nothing for a while.
    let mut shown = use_signal(String::new);
    if *shown.peek() != title {
        shown.set(title);
    }
    use_future(move || async move {
        loop {
            if *app.awake.peek() {
                tell(app, &["ready", "0", &shown.peek()]);
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    });
    use_effect(move || {
        // A watch that has just come wants to know at once.
        if !watches.read().is_empty() && *app.awake.peek() {
            tell(app, &["ready", "0", &shown.read()]);
        }
    });
    use_effect(move || {
        if !*start.read() {
            return;
        }
        start.set(false);
        // Android lets a recording begin only when the app is in front.
        if !*app.awake.peek() || !go() {
            tell(app, &["!short", "Look at your phone"]);
        }
    });
}
