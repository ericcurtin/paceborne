// SPDX-License-Identifier: Apache-2.0
//! The lock of the app. A phone asks with its own fingerprint, face or code. Computers have no such
//! question for apps, so there the app has a code of its own.

use crate::{
    app::Mark,
    model::App,
    run, system,
    ui::parts::{Sheet, Switch},
};
use dioxus::prelude::*;
use paceborne_files::code;
use paceborne_words::rsx;
use serde_json::json;
use std::time::{Duration, Instant};

const CODE: &str = "lock-code";
/// The page of the cycle has a lock of its own, with a code on every device.
const CYCLE: &str = "cycle-code";
/// Somebody who only looks at a message does not have to unlock again.
const AWAY: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq)]
pub struct Lock {
    app: App,
    pub closed: Signal<bool>,
    left: Signal<Option<Instant>>,
}

impl Lock {
    pub fn provide(app: App) -> Lock {
        let lock = use_context_provider(|| Lock {
            app,
            closed: Signal::new(!*app.sample.peek() && is_set(app)),
            left: Signal::new(None),
        });
        if system::IS_PHONE {
            // The list of recent apps shows a picture of the screen.
            let on = use_memo(move || app.profile.read().lock);
            use_effect(move || {
                system::ask(json!({ "do": "secure", "on": on() }));
            });
        }
        lock
    }

    /// The app came to the front or left it.
    pub fn seen(mut self, in_front: bool) {
        if !in_front {
            if self.left.peek().is_none() {
                self.left.set(Some(Instant::now()));
            }
            return;
        }
        let away = self.left.take().is_some_and(|t| t.elapsed() > AWAY);
        // Nobody should search for a finger while running.
        if away && is_set(self.app) && !run::is_on(&self.app.live.peek()) {
            self.closed.set(true);
        }
    }

    /// The phone has asked.
    pub fn answered(mut self, good: bool) {
        self.left.set(None);
        if good {
            self.closed.set(false);
        }
    }
}

fn kept(app: App, key: &str) -> Option<Vec<u8>> {
    app.store().borrow().get::<Option<Vec<u8>>>(key).ok().flatten()
}

/// Whether what was noted about the cycle stays out of lists and archives. Without a single note
/// there is nothing to hide: whoever forgot the code can delete the diary and begin again.
pub fn hides_cycle(app: App, diary: &[paceborne_diary::Entry]) -> bool {
    diary.iter().any(|e| matches!(e.item, paceborne_diary::Item::Cycle(_))) && kept(app, CYCLE).is_some()
}

fn is_set(app: App) -> bool {
    // A backup of a phone may say that there is a lock, but it brings no code for a computer.
    app.profile.peek().lock && (system::IS_PHONE || kept(app, CODE).is_some())
}

/// What is there instead of the app until somebody has unlocked it.
#[component]
pub fn Closed() -> Element {
    let lock = use_context::<Lock>();
    let ask = move || system::act("unlock");
    // Asks by itself, once each time.
    use_effect(move || {
        if system::IS_PHONE && *lock.app.awake.peek() {
            ask();
        }
    });
    rsx! {
        main { class: "page welcome",
            div { class: "screen locked",
                Mark { size: 64 }
                h1 { "Paceborne is locked" }
                if system::IS_PHONE {
                    button { class: "button", onclick: move |_| ask(), "Unlock" }
                } else {
                    Code { of: CODE, onopen: move |()| lock.answered(true) }
                }
                crate::screens::people::Others {}
            }
        }
    }
}

/// Asks for the code of the cycle.
#[component]
pub fn CycleClosed(onopen: EventHandler<()>) -> Element {
    rsx! {
        section { class: "card",
            h2 { "This page is locked" }
            Code { of: CYCLE, onopen }
            p { class: "fine", "Nobody can tell you a forgotten code. Then only deleting the whole diary, under Your data, opens this page again." }
        }
    }
}

/// The switch of the lock for the cycle.
#[component]
pub fn CycleSetting(onset: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let mut choosing = use_signal(|| false);
    let mut on = use_signal(|| kept(app, CYCLE).is_some());
    let turn = move |new: bool| {
        if new {
            choosing.set(true);
        } else if app.store().borrow().put(CYCLE, &None::<Vec<u8>>).is_ok() {
            on.set(false);
        } else {
            app.warn("This could not be saved. Is the storage full?");
        }
    };
    rsx! {
        Switch { title: "Lock this page", text: "With a code of its own. The diary, the report and the archive of your data then leave the cycle out", on: *on.read(), onchange: turn }
        if *choosing.read() {
            NewCode { of: CYCLE, title: "A code for the cycle", button: "Lock the page with it",
                text: "It is asked for each time this page opens. It does not encrypt your data: whoever can copy the files of your account can read them.",
                onclose: move |()| {
                    choosing.set(false);
                    on.set(kept(app, CYCLE).is_some());
                    if *on.peek() {
                        onset.call(());
                    }
                } }
        }
    }
}

#[component]
fn Code(of: &'static str, onopen: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let mut typed = use_signal(String::new);
    let mut wrong = use_signal(|| 0u32);
    let mut busy = use_signal(|| false);
    let check = move |e: FormEvent| {
        e.prevent_default();
        if *busy.peek() || typed.peek().is_empty() {
            return;
        }
        busy.set(true);
        spawn(async move {
            // Trying many takes longer and longer.
            tokio::time::sleep(Duration::from_secs(u64::from(wrong.peek().saturating_sub(3)).min(30))).await;
            let good = kept(app, of).is_some_and(|k| code::fits(&typed.peek(), &k));
            busy.set(false);
            if good {
                onopen.call(());
            } else {
                *wrong.write() += 1;
                typed.set(String::new());
                crate::ui::put("lock-code", "");
            }
        });
    };
    rsx! {
        form { class: "form", onsubmit: check,
            label { class: "field", span { "Your code" }
                input { id: "lock-code", r#type: "password", autocomplete: "off", initial_value: "", oninput: move |e| typed.set(e.value()),
                    onmounted: move |e| async move { let _ = e.set_focus(true).await; } }
            }
            p { class: "fine", role: "status", if *busy.read() { "One moment." } else if *wrong.read() > 0 { "That is not the code." } }
            button { class: "button", r#type: "submit", disabled: *busy.read(), "Unlock" }
        }
    }
}

/// The switch in the settings.
#[component]
pub fn Setting() -> Element {
    let app = use_context::<App>();
    let mut lock = use_context::<Lock>();
    let mut choosing = use_signal(|| false);
    let on = app.profile.read().lock;
    let turn = move |on: bool| {
        if !on {
            if !system::IS_PHONE && app.store().borrow().put(CODE, &None::<Vec<u8>>).is_err() {
                return app.warn("This could not be saved. Is the storage full?");
            }
            app.set(|p| p.lock = false);
        } else if !system::IS_PHONE {
            choosing.set(true);
        } else if system::ask(json!({ "do": "lock-state" }))["secure"].as_bool() == Some(true) {
            app.set(|p| p.lock = true);
        } else {
            app.warn("This phone has no screen lock. Set one in its settings first.");
        }
    };
    let text = if system::IS_PHONE {
        "With the fingerprint, face or code of this phone. Widgets show no values then"
    } else {
        "With a code, each time it starts"
    };
    rsx! {
        Switch { title: "Lock the app", text, on, onchange: turn }
        if on && !system::IS_PHONE && !*app.sample.read() {
            crate::ui::parts::Row { title: "Lock it now", onclick: move |()| if is_set(app) { lock.closed.set(true) } }
        }
        if *choosing.read() {
            NewCode { of: CODE, title: "A code for the app", button: "Lock the app with it",
                text: "It keeps out people who use this computer after you. It does not encrypt your data: whoever can copy the files of your account can read them. Nobody can tell you a forgotten code.",
                onclose: move |()| choosing.set(false) }
        }
    }
}

#[component]
fn NewCode(of: &'static str, title: String, text: String, button: String, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let mut first = use_signal(String::new);
    let mut second = use_signal(String::new);
    let long = first.read().chars().count() >= code::SHORTEST;
    let same = *first.read() == *second.read();
    let save = move |e: FormEvent| {
        e.prevent_default();
        let new = first.peek().clone();
        if new.chars().count() < code::SHORTEST || new != *second.peek() {
            return;
        }
        let saved = code::keep(&new).is_some_and(|k| app.store().borrow().put(of, &Some(k)).is_ok());
        if saved && of == CODE {
            app.set(|p| p.lock = true);
        } else if !saved {
            app.warn("This could not be saved. Is the storage full?");
        }
        onclose.call(());
    };
    rsx! {
        Sheet { title, onclose,
            form { class: "form", onsubmit: save,
                p { "{text}" }
                label { class: "field", span { "Code" }
                    input { r#type: "password", autocomplete: "new-password", initial_value: "", oninput: move |e| first.set(e.value()) }
                }
                label { class: "field", span { "Once more" }
                    input { r#type: "password", autocomplete: "new-password", initial_value: "", oninput: move |e| second.set(e.value()) }
                }
                p { class: "fine", role: "status",
                    if !long { "At least {code::SHORTEST} letters or digits." } else if !same { "The two are not the same yet." } else { "Good." }
                }
                button { class: "button", r#type: "submit", disabled: !long || !same, "{button}" }
            }
        }
    }
}
