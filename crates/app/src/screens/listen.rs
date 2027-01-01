// SPDX-License-Identifier: Apache-2.0
//! Hearing a mission again, or a programme of the radio, without a run.

use crate::{
    model::App,
    run, system,
    ui::icons::{Glyph, Icon},
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use dioxus::desktop as shell;
#[cfg(any(target_os = "android", target_os = "ios"))]
use dioxus::mobile as shell;
use dioxus::{core::Task, prelude::*};
use paceborne_audio::{record, record_coach};
use paceborne_session::Coach;
use paceborne_story::{
    director::Sound,
    format::{Kind, Mission},
    listen::listen,
};
use paceborne_words::{rsx, say, value};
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
        let piece = tokio::task::spawn_blocking(make).await.ok().flatten();
        if let Some(piece) = piece.filter(|_| WANTED.load(Ordering::Relaxed) == turn) {
            *made() = piece;
            document::eval(&with_address(ONCE));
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

fn with_address(script: &str) -> String {
    ADDRESS.replace("IN_URL", if cfg!(target_os = "linux") { "true" } else { "false" }) + script
}

/// Plays the piece in place of the one before.
const ONCE: &str = "
    const sound = await (await fetch('/listen/' + Date.now())).blob();
    window.sample?.pause();
    window.sample = new Audio(await address(sound));
    window.sample.onended = () => drop(window.sample.src);
    window.sample.play();
";

/// Plays the piece and says what it does: "on", "off", and at last "ended" or "broken".
const PLAY: &str = "
    const it = document.getElementById('listen');
    try {
        const sound = await (await fetch('/listen/' + Date.now())).blob();
        drop(it.src);
        it.src = await address(sound);
        it.onended = () => dioxus.send('ended');
        it.onerror = () => dioxus.send('broken');
        it.onplay = () => dioxus.send('on');
        it.onpause = () => { if (!it.ended) dioxus.send('off'); };
        window.player = button => {
            if (button === 'play') it.play();
            else if (button === 'next') document.querySelector('#listen ~ .chips [aria-pressed=true] + button')?.click();
            else it.pause();
        };
        await it.play();
    } catch (e) {
        // Not allowed to begin by itself: the button of the player still does it.
        if (e.name !== 'NotAllowedError' && e.name !== 'AbortError') dioxus.send('broken');
    }
    await new Promise(() => {});
";

#[derive(Clone, Copy, PartialEq)]
enum Now {
    Quiet,
    Making(usize),
    Playing(usize),
    Over,
    Broken,
}

impl Now {
    fn part(self) -> Option<usize> {
        match self {
            Now::Making(n) | Now::Playing(n) => Some(n),
            _ => None,
        }
    }
}

/// A player for a programme of the radio, and for every mission that was heard on a run.
/// With `only` it plays that one scene.
#[component]
pub fn Listen(mission: Mission, #[props(default)] only: Option<usize>) -> Element {
    let app = use_context::<App>();
    let mut now = use_signal(|| Now::Quiet);
    let mut work = use_signal(|| None::<Task>);
    use_drop(|| {
        WANTED.fetch_add(1, Ordering::Relaxed);
        system::silent();
    });
    let (mut scenes, _) = listen(&mission, &run::marks(app));
    if let Some(n) = only {
        scenes = scenes.into_iter().skip(n).take(1).collect();
    }
    let titles: Vec<String> = (1..=scenes.len()).map(|n| say!("Part {n}")).collect();
    let mute = {
        let voices = paceborne_tracker::voices(&app.dir());
        let dumb = |s: &&Sound| matches!(s, Sound::Voice { clip, .. } if !voices.can_say(clip));
        scenes.iter().flatten().filter(dumb).count()
    };
    let play = {
        let mission = mission.clone();
        move |from: usize| {
            let mission = mission.clone();
            if let Some(old) = work.write().take() {
                old.cancel();
            }
            work.set(Some(spawn(async move {
                let (scenes, outcome) = listen(&mission, &run::marks(app));
                let count = scenes.len();
                let says = |n: usize, on| {
                    let more = only.is_none() && n + 1 < count;
                    tell(app, &mission.title, &say!("Part {} of {count}", n + 1), on, more);
                };
                let mut broken = move || {
                    system::silent();
                    now.set(Now::Broken);
                };
                for (n, sounds) in scenes.into_iter().enumerate().skip(from).take(only.map_or(usize::MAX, |_| 1)) {
                    now.set(Now::Making(n));
                    let turn = WANTED.fetch_add(1, Ordering::Relaxed) + 1;
                    let dir = app.dir();
                    let make = move || {
                        record(paceborne_tracker::voices(&dir), sounds, || WANTED.load(Ordering::Relaxed) == turn)
                    };
                    let Some(piece) = tokio::task::spawn_blocking(make).await.ok().flatten() else {
                        return broken();
                    };
                    *made() = piece;
                    now.set(Now::Playing(n));
                    says(n, true);
                    let mut player = document::eval(&with_address(PLAY));
                    loop {
                        match player.recv::<String>().await.as_deref() {
                            Ok("ended") => break,
                            Ok("on") => says(n, true),
                            Ok("off") => says(n, false),
                            _ => return broken(),
                        }
                    }
                }
                system::silent();
                now.set(Now::Over);
                // What a programme leaves behind counts once. A mission is only won on a run.
                if only.is_none() && mission.kind == Kind::Radio && !app.story.peek().is_done(&mission.id) {
                    app.set_story(|s| s.add(&outcome, chrono::Utc::now().timestamp_millis()));
                }
            })));
        }
    };
    let state = *now.read();
    let part = state.part();
    let first = play.clone();
    rsx! {
        section { class: "card",
            h2 { if only.is_some() { "{mission.title}" } else { "Listen" } }
            p { class: "muted",
                {if let Some(n) = only { say!("Part {} of {}, where you found it.", n + 1, mission.scenes.len()) } else if mission.kind == Kind::Radio { "Without a run, wherever you are.".into() } else { "Hear it again without a run. Every chase is won, and your choices stay as they were.".into() }}
            }
            if mute > 0 { p { class: "muted", {if mute == 1 { "One line has no voice on this device and stays silent.".to_string() } else { say!("{mute} lines have no voice on this device and stay silent.") }} } }
            audio { id: "listen", controls: true, hidden: !matches!(state, Now::Playing(_)), style: "width:100%", "aria-label": mission.title.clone() }
            div { role: "status",
                match state {
                    Now::Making(_) => rsx! { p { "One moment, the sound is being put together." } },
                    Now::Over => rsx! { p { "That was all of it." } },
                    Now::Broken => rsx! { p { "This device could not play it." } },
                    _ => rsx! {},
                }
            }
            if part.is_none() {
                button { class: "button second", onclick: move |_| first.clone()(only.unwrap_or(0)), Glyph { icon: Icon::Go, size: 20 } if state == Now::Over { "From the beginning" } else { "Listen" } }
            } else if titles.len() > 1 {
                div { class: "chips",
                    for (n, title) in titles.into_iter().enumerate() {
                        button { key: "{n}", class: "chip", "aria-pressed": "{part == Some(n)}", onclick: { let play = play.clone(); move |_| play.clone()(n) }, "{title}" }
                    }
                }
            }
        }
    }
}
