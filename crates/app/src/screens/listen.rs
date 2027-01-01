// SPDX-License-Identifier: Apache-2.0
//! Hearing a few words of the coach, and telling the system what plays.

use crate::{model::App, system};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use dioxus::desktop as shell;
#[cfg(any(target_os = "android", target_os = "ios"))]
use dioxus::mobile as shell;
use dioxus::prelude::*;
use paceborne_audio::record_coach;
use paceborne_session::Coach;
use paceborne_words::value;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex, MutexGuard, PoisonError,
};

/// The number of the piece that is wanted now. Whoever makes another one gives up.
static WANTED: AtomicU64 = AtomicU64::new(0);
static MADE: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn made() -> MutexGuard<'static, Vec<u8>> {
    MADE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Gives the page the piece that was made. Belongs in the first component, once.
pub fn use_listen() {
    shell::use_asset_handler("listen", |_, responder| {
        let body = std::mem::take(&mut *made());
        let response = shell::wry::http::Response::builder()
            .status(if body.is_empty() { 404 } else { 200 })
            .header("Content-Type", "audio/wav")
            .header("Cache-Control", "no-store")
            .body(body);
        if let Ok(response) = response {
            responder.respond(response);
        }
    });
}

/// A few words of the coach, to choose a voice by ear.
pub fn coach(app: App, coach: Coach) {
    if coach == Coach::Phone {
        return super::daily::voice::say("Three kilometres. Good pace.");
    }
    let dir = app.dir();
    let turn = WANTED.fetch_add(1, Ordering::Relaxed) + 1;
    spawn(async move {
        let words = ["n-3", "kilometres", "good-pace", "keep-going"];
        let make = move || record_coach(paceborne_tracker::voices(&dir), &words, coach.pitch());
        let piece = tokio::task::spawn_blocking(make).await.ok();
        if let Some(piece) = piece.filter(|_| WANTED.load(Ordering::Relaxed) == turn) {
            *made() = piece;
            document::eval(&script());
        }
    });
}

/// Shows outside of the app what plays.
pub fn tell(app: App, title: &str, text: &str, on: bool, more: bool) {
    let (title, text) = if app.profile.peek().plain_notices { ("Paceborne", "") } else { (title, text) };
    system::plays(&value(title), &value(text), on, more);
}

/// Gives a page script the address of a piece. The player on Linux now and then reads only zeros
/// from a blob of some megabytes, so there the piece itself is the address.
const ADDRESS: &str = "
    const address = sound => IN_URL ? new Promise((ok, no) => {
        const r = new FileReader();
        r.onload = () => ok(r.result); r.onerror = no;
        r.readAsDataURL(sound);
    }) : URL.createObjectURL(sound);
    const drop = src => { if (src.startsWith('blob:')) URL.revokeObjectURL(src); };
";

fn script() -> String {
    ADDRESS.replace("IN_URL", if cfg!(target_os = "linux") { "true" } else { "false" }) + ONCE
}

/// Plays the piece in place of the one before.
const ONCE: &str = "
    const sound = await (await fetch('/listen/' + Date.now())).blob();
    window.sample?.pause();
    window.sample = new Audio(await address(sound));
    window.sample.onended = () => drop(window.sample.src);
    window.sample.play();
";
