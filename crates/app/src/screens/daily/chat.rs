// SPDX-License-Identifier: Apache-2.0
//! Questions to a language model at an address that somebody entered. Off until switched on.

use super::{
    coach::told,
    data::Daily,
    known::{body, Known},
    parts::{Area, Field, Wait},
};
use crate::{
    model::{today, App},
    net::{fetch, Ask},
    screens::training::Drawn,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Segments, Sheet, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_coach::{
    advise,
    chat::{read, request, Data, Length, Message, Refused, Request, Share, Tone, Who, CARE, WHAT_IS_SENT},
};
use paceborne_store::profile::Sex;
use paceborne_words::rsx;
use std::path::{Path, PathBuf};

/// The last chat, on this device only.
const CHAT: &str = "daily-chat";
/// Older messages fall away.
const KEPT: usize = 60;

pub fn key_file(dir: &Path) -> PathBuf {
    dir.join("chat-key")
}

/// The key lies in a file of its own that only this user can read. It is in no export.
pub fn keep_key(file: &Path, key: &str) -> std::io::Result<()> {
    if key.is_empty() {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    std::io::Write::write_all(&mut open.open(file)?, key.as_bytes())
}

/// The values that a chat or another assistant may be given.
pub fn with_data<T>(app: App, daily: Daily, k: &Known, go: impl FnOnce(&Data) -> T) -> T {
    let profile = app.profile.peek();
    let muted = daily.settings.peek().muted.clone();
    let person = body(&profile, k.today).age.map(|age| match profile.sex {
        Sex::Man => format!("{age:.0} years, male"),
        Sex::Woman => format!("{age:.0} years, female"),
        Sex::Unsaid => format!("{age:.0} years"),
    });
    let advice = told(daily, k, |t| advise(t, &muted, 3));
    go(&Data { today: today(), person, facts: &k.facts, advice: &advice, units: profile.units })
}

fn build(app: App, daily: Daily, k: &Known, key: &str, chat: &[Message]) -> Result<Request, Refused> {
    let settings = daily.settings.peek().chat.clone();
    with_data(app, daily, k, |data| request(&settings, key, chat, data))
}

pub fn why(r: Refused) -> &'static str {
    match r {
        Refused::Off => "The chat is off.",
        Refused::Address => {
            "Enter an address that begins with https, or with http for this device or your home network."
        }
        Refused::Model => "Enter the name of the model.",
        Refused::Empty => "Write a question first.",
    }
}

#[component]
pub fn ChatPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let on = daily.settings.read().chat.on;
    let mut text = use_signal(String::new);
    let mut chat = use_signal(|| app.store().borrow().get::<Vec<Message>>(CHAT).unwrap_or_default());
    let mut busy = use_signal(|| false);
    let mut failed = use_signal(|| None::<String>);
    let mut shown = use_signal(|| None::<Request>);
    let mut seen = use_signal(|| false);
    let mut setting = use_signal(|| false);
    let key = use_signal(|| std::fs::read_to_string(key_file(&app.dir())).unwrap_or_default());
    if known.is_none() {
        return rsx! { Head { title: "Ask a language model" } Wait {} };
    }
    let keep = move || {
        let mut chat = chat;
        let over = chat.peek().len().saturating_sub(KEPT);
        chat.write().drain(..over);
        if app.store().borrow().put(CHAT, &*chat.peek()).is_err() {
            app.warn("The chat could not be saved.");
        }
    };
    let make = move || {
        let mut all = chat.peek().clone();
        all.push(Message { role: Who::User, content: text.peek().trim().to_string() });
        let known = daily.known.peek().clone();
        let k = known.ok_or(Refused::Empty)?;
        build(app, daily, &k, &key.peek(), &all).map(|r| (all, r))
    };
    let mut send = move || {
        if *busy.peek() {
            return;
        }
        let (all, r) = match make() {
            Ok(made) => made,
            Err(e) => return app.warn(why(e)),
        };
        // The first time somebody sees the whole text before it leaves.
        if !*seen.peek() {
            seen.set(true);
            return shown.set(Some(r));
        }
        shown.set(None);
        chat.set(all);
        text.set(String::new());
        failed.set(None);
        busy.set(true);
        spawn(async move {
            let headers = r.headers.iter().map(|(n, v)| (n.to_string(), v.clone())).collect();
            let answer =
                fetch(Ask { url: r.url.clone(), headers, body: Some(r.body.clone()), seconds: 120, ..Ask::default() })
                    .await;
            busy.set(false);
            match answer
                .map_err(|_| "Nobody answered at this address. Is the server running?".to_string())
                .and_then(|(s, b)| read(s, &b))
            {
                Ok(content) => {
                    chat.write().push(Message { role: Who::Assistant, content });
                    keep();
                }
                Err(e) => {
                    // The question goes back into its field.
                    if let Some(m) = chat.write().pop() {
                        text.set(m.content);
                    }
                    failed.set(Some(e));
                }
            }
        });
    };
    let look = move |_| match make() {
        Ok((_, r)) => shown.set(Some(r)),
        Err(e) => app.warn(why(e)),
    };
    rsx! {
        Head { title: "Ask a language model" }
        if !on || *setting.read() {
            Setup { secret: key, onclose: move |()| setting.set(false) }
        } else {
            div { class: "chat-log", "aria-live": "polite",
                if chat.read().is_empty() { p { class: "muted", "Ask about your training, your sleep or a plan for the week. The chat stays on this device until you delete it." } }
                for (i, m) in chat.read().iter().enumerate() {
                    div { key: "{i}", class: if m.role == Who::User { "said mine" } else { "said" },
                        p { "{m.content}" }
                        if m.role == Who::Assistant { small { "{CARE}" } }
                    }
                }
                if let [.., asked, Message { role: Who::Assistant, .. }] = chat.read().as_slice() {
                    Drawn { text: asked.content.clone() }
                }
                if *busy.read() { p { class: "muted", role: "status", "Waiting for the answer. A small computer can take a minute or two." } }
                if let Some(e) = failed.read().as_ref() { p { class: "said wrong", role: "alert", "{e}" } }
            }
            section { class: "card form",
                Area { label: "Your question", value: text }
                button { class: "button lamp full", disabled: *busy.read(), onclick: move |_| send(), "Send" }
                div { class: "head-actions",
                    button { class: "text-button", onclick: look, "See what is sent" }
                    if !chat.read().is_empty() && !*busy.read() { button { class: "text-button", onclick: move |_| { chat.write().clear(); keep(); app.say("Chat deleted"); }, "Delete this chat" } }
                    button { class: "text-button", onclick: move |_| setting.set(true), "Settings" }
                }
            }
        }
        if let Some(r) = shown.read().clone() {
            Sheet { title: "This is sent", onclose: move |()| shown.set(None),
                pre { class: "sent", "{r.shown()}" }
                div { class: "actions",
                    button { class: "button second", onclick: move |_| shown.set(None), "Do not send" }
                    button { class: "button lamp", onclick: move |_| { seen.set(true); send(); }, "Send" }
                }
            }
        }
    }
}

#[component]
fn Setup(secret: Signal<String>, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let old = daily.settings.peek().chat.clone();
    let on = daily.settings.read().chat.on;
    let share = daily.settings.read().chat.share.clone();
    let photos = daily.settings.read().chat.photos;
    let style = {
        let s = daily.settings.read();
        (s.chat.length, s.chat.tone)
    };
    let address = use_signal(|| old.address.clone());
    let model = use_signal(|| old.model.clone());
    let key = use_signal(|| secret.peek().clone());
    let mut secret = secret;
    let save = move |_| {
        let (a, m) = (address.peek().trim().to_string(), model.peek().trim().to_string());
        if !paceborne_core::address::is_safe(&a) {
            return app.warn(why(Refused::Address));
        }
        if m.is_empty() {
            return app.warn(why(Refused::Model));
        }
        let k = key.peek().trim().to_string();
        if keep_key(&key_file(&app.dir()), &k).is_err() {
            return app.warn("The key could not be saved.");
        }
        secret.set(k);
        daily.set(|s| {
            s.chat.on = true;
            s.chat.address = a;
            s.chat.model = m;
        });
        onclose.call(());
    };
    rsx! {
        div { class: "columns",
            section { class: "card form",
                p { class: "with-icon", Glyph { icon: Icon::Lock, size: 20 } b { if on { "The chat is on" } else { "The chat is off" } } }
                p { "{WHAT_IS_SENT}" }
                Field { label: "Address", value: address, kind: "url", hint: "Such as http://localhost:8080/v1 for a server on this computer. It has to understand the common chat completions format." }
                Field { label: "Name of the model", value: model }
                Field { label: "Key", value: key, kind: "password", hint: "Only if the address asks for one. It is kept in a file of this app and never shown in what is sent." }
                button { class: "button lamp full", onclick: save, if on { "Save" } else { "Switch on" } }
                if on { button { class: "button second full", onclick: move |_| { daily.set(|s| s.chat.on = false); onclose.call(()); }, "Switch off" } }
            }
            section {
                div { class: "section-head sub", h2 { "Answers" } }
                div { class: "card form",
                    Segments { label: "Length", options: Length::ALL.map(|l| l.name().to_string()).to_vec(), chosen: Length::ALL.iter().position(|l| *l == style.0).unwrap_or(0), onchange: move |i: usize| daily.set(|s| s.chat.length = Length::ALL[i]) }
                    Segments { label: "Tone", options: Tone::ALL.map(|t| t.name().to_string()).to_vec(), chosen: Tone::ALL.iter().position(|t| *t == style.1).unwrap_or(0), onchange: move |i: usize| daily.set(|s| s.chat.tone = Tone::ALL[i]) }
                }
                div { class: "section-head sub", h2 { "What it may see" } }
                div { class: "rows",
                    for one in Share::ALL {
                        Switch { key: "{one:?}", title: one.name(), on: share.contains(&one), onchange: move |yes| daily.set(|s| if yes { s.chat.share.insert(one); } else { s.chat.share.remove(&one); }) }
                    }
                    Switch { title: "Photos of food and laboratory sheets", text: "Only when you choose one, and never with its place", on: photos, onchange: move |yes| daily.set(|s| s.chat.photos = yes) }
                }
                p { class: "fine", "Without any of these it knows only your question. Your name, places and routes are never sent." }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_private_and_can_go() {
        let dir = std::env::temp_dir().join(format!("paceborne-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        keep_key(&key_file(&dir), "abc").unwrap();
        assert_eq!(std::fs::read_to_string(key_file(&dir)).unwrap(), "abc");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(std::fs::metadata(key_file(&dir)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        keep_key(&key_file(&dir), "").unwrap();
        keep_key(&key_file(&dir), "").unwrap();
        assert!(!key_file(&dir).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
