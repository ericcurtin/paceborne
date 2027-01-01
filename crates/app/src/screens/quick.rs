// SPDX-License-Identifier: Apache-2.0
//! The shortest way to a recording: one touch and a countdown that another touch stops.

use super::start::Permissions;
use crate::{
    model::{App, Screen},
    run::{self, Choice},
    system,
    ui::icons::{sport as sport_icon, Glyph, Icon},
};
use dioxus::prelude::*;
use paceborne_core::Sport;
use paceborne_words::{rsx, say};
use serde_json::json;
use std::time::{Duration, Instant};

/// Seconds between the touch and the start.
const COUNT: u8 = 3;
/// A start that had to wait for the lock of the app is forgotten after this.
const FRESH: Duration = Duration::from_secs(60);
/// So long a finger rests on the round button until it counts as held.
const HOLD: Duration = Duration::from_millis(550);

/// The key under which the store remembers that the reasons for the permissions were shown.
const ASKED: &str = "start-asked";

/// The large button of the first page.
#[component]
pub fn Go() -> Element {
    let app = use_context::<App>();
    let sport = app.profile.read().last_sport;
    if run::is_on(&app.live.read()) {
        return rsx! {
            button { class: "button start-now is-on", onclick: move |_| app.open(Screen::Live),
                Glyph { icon: Icon::Pulse, size: 28 }
                span { "Back to the recording" }
            }
        };
    }
    rsx! {
        div { class: "start-row",
            button {
                class: "button lamp start-now",
                "aria-label": "Start now: {sport.name()}. There are {COUNT} seconds to stop it.",
                onclick: move |_| run::quick(app),
                Glyph { icon: sport_icon(sport), size: 28 }
                span { "Start" small { "{sport.name()}" } }
            }
            button { class: "button second start-other", onclick: move |_| app.open(Screen::Start(None)), "Choose" }
        }
    }
}

/// What a touch on a start button brings: the countdown, or once in a lifetime the question for permissions.
#[component]
pub fn Quick() -> Element {
    let mut app = use_context::<App>();
    let sport = app.profile.peek().last_sport;
    let ask = use_hook(|| {
        let asked: bool = app.store().borrow().get(ASKED).unwrap_or_default();
        !asked && !run::missing(app, sport).is_empty()
    });
    let fresh = use_hook(|| app.starting.peek().is_some_and(|at| is_fresh(at, Instant::now())));
    use_effect(move || {
        if !fresh {
            app.starting.set(None);
        } else if ask {
            let _ = app.store().borrow().put(ASKED, &true);
        }
    });
    if !fresh {
        rsx! {}
    } else if ask {
        rsx! { Permissions { choice: Choice::free(sport), onclose: move |()| app.starting.set(None) } }
    } else {
        rsx! { Countdown { sport } }
    }
}

fn is_fresh(asked: Instant, now: Instant) -> bool {
    now.saturating_duration_since(asked) < FRESH
}

#[component]
fn Countdown(sport: Sport) -> Element {
    let mut app = use_context::<App>();
    let mut left = use_signal(|| COUNT);
    let pauses = use_hook(system::pauses);
    use_future(move || async move {
        while *left.peek() > 0 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            // Somebody who leaves the app has changed their mind.
            if system::pauses() != pauses || !*app.awake.peek() {
                return app.starting.set(None);
            }
            if app.starting.peek().is_none() {
                return;
            }
            left -= 1;
        }
        run::begin(app, &Choice::free(sport));
        app.starting.set(None);
    });
    rsx! {
        div { class: "countdown", role: "dialog", "aria-modal": "true", "aria-label": "{sport.name()} starts",
            button {
                "aria-label": "Stop the start",
                onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                onclick: move |_| app.starting.set(None),
                span { class: "countdown-sport", Glyph { icon: sport_icon(sport), size: 28 } "{sport.name()}" }
                span { key: "{left}", class: "countdown-number", "aria-hidden": "true", "{(*left.read()).max(1)}" }
                span { class: "countdown-hint", "Touch to cancel" }
            }
            p { class: "unseen", role: "status", "{sport.name()} starts in {left}" }
        }
    }
}

/// Looks for the position while the start page or the countdown is open, and at no other time.
pub fn use_place(app: App) {
    let wanted = use_memo(move || {
        let _ = (app.asked.read(), app.phone.read());
        let sport = app.profile.read().last_sport;
        let quick = app.starting.read().is_some() && run::uses_gps(app, sport);
        let page = *app.seeking.read() && matches!(app.screen(), Screen::Start(_));
        (quick || page) && *app.awake.read() && !*app.sample.read() && system::has(system::LOCATION)
    });
    let mut on = use_signal(|| false);
    use_effect(move || {
        let want = wanted();
        if want == *on.peek() {
            return;
        }
        on.set(want);
        let mut located = app.located;
        located.set(None);
        system::ask(json!({ "do": "locate", "on": want }));
    });
}

/// What the start page says about the position.
fn position(meters: Option<f64>) -> (&'static str, String) {
    match meters {
        None => ("", "Looking for your position".into()),
        Some(m) if m <= 12.0 => ("good", say!("Position found, to about {} m", m.ceil().max(1.0))),
        Some(m) => ("", say!("Position still rough, to about {} m", m.ceil())),
    }
}

#[component]
pub fn Position() -> Element {
    let app = use_context::<App>();
    let phone = app.phone.read();
    if !system::IS_ANDROID || !phone.gps || !phone.location_on || !system::has(system::LOCATION) {
        return rsx! {};
    }
    let (tone, text) = position(*app.located.read());
    rsx! {
        p { class: "signal {tone}", role: "status", Glyph { icon: Icon::Signal, size: 16 } "{text}" }
    }
}

/// Tells a held button from a touched one.
#[derive(Clone, Copy)]
pub struct Hold {
    /// Changes with every touch and its end, so that only the present one counts.
    turn: Signal<u32>,
    held: Signal<bool>,
    act: Callback<()>,
}

pub fn use_hold(act: impl FnMut() + 'static) -> Hold {
    let mut act = act;
    Hold { turn: use_signal(|| 0), held: use_signal(|| false), act: use_callback(move |()| act()) }
}

impl Hold {
    pub fn down(&mut self) {
        let mut all = *self;
        let mine = *all.turn.peek() + 1;
        all.turn.set(mine);
        all.held.set(false);
        spawn(async move {
            tokio::time::sleep(HOLD).await;
            if *all.turn.peek() == mine {
                all.held.set(true);
                document::eval("navigator.vibrate?.(30)");
                all.act.call(());
            }
        });
    }

    pub fn up(&mut self) {
        let mut all = *self;
        all.turn += 1;
        if *all.held.peek() {
            // The click comes right after the finger, or not at all.
            spawn(async move {
                tokio::time::sleep(Duration::from_millis(300)).await;
                all.held.set(false);
            });
        }
    }

    /// True for the click that ends a long touch.
    pub fn was_held(&mut self) -> bool {
        std::mem::take(&mut *self.held.write())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_does_not_wait_for_long() {
        let now = Instant::now();
        assert!(is_fresh(now, now + Duration::from_secs(20)));
        assert!(!is_fresh(now, now + Duration::from_secs(61)));
    }

    #[test]
    fn the_position_is_told_as_good_as_it_is() {
        assert_eq!(position(None).1, "Looking for your position");
        assert_eq!(position(Some(4.2)), ("good", "Position found, to about 5 m".into()));
        assert_eq!(position(Some(60.0)), ("", "Position still rough, to about 60 m".into()));
    }
}
