// SPDX-License-Identifier: Apache-2.0
//! Enter an address, look who is there, and sign in or make an account.

use super::{
    net::{ask, hello, plain, Friends},
    Page,
};
use crate::{
    model::{App, Screen},
    system,
    ui::parts::{Head, Segments},
};
use dioxus::prelude::*;
use paceborne_social::{address, is_name, Greeting, Pass, Refused, SignIn, SignUp};
use paceborne_words::rsx;

/// Nobody should need a long guess to take over an account.
pub const SHORTEST: usize = 10;

#[component]
pub fn Join() -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let mut typed = use_signal(|| friends.kept.peek().address.clone());
    let mut found = use_signal(|| None::<(String, Greeting)>);
    let mut busy = use_signal(|| false);
    let mut bad = use_signal(String::new);
    let mut look = move || {
        if *busy.peek() {
            return;
        }
        let place = match address(&typed.peek()) {
            Ok(place) => place,
            Err(e) => return bad.set(e.into()),
        };
        bad.set(String::new());
        busy.set(true);
        spawn(async move {
            match hello(&place).await {
                Ok(server) => found.set(Some((place, server))),
                Err(e) => bad.set(e),
            }
            busy.set(false);
        });
    };
    rsx! {
        Head { title: "Use a server" }
        div { class: "columns",
            div {
                if let Some((place, server)) = found.read().clone() {
                    Enter { place, server, onback: move |()| found.set(None) }
                } else {
                    form { class: "card form", onsubmit: move |e| { e.prevent_default(); look(); },
                        label { class: "field", span { "Address of the server" }
                            input { r#type: "text", inputmode: "url", autocapitalize: "none", autocomplete: "off", spellcheck: "false", placeholder: "run.example.org",
                                initial_value: "{typed}", oninput: move |e| typed.set(e.value()) }
                        }
                        if !bad.read().is_empty() { p { class: "wrong", role: "alert", "{bad}" } }
                        button { class: "button", r#type: "submit", disabled: *busy.read() || typed.read().trim().is_empty(), if *busy.read() { "Looking\u{2026}" } else { "Go on" } }
                    }
                }
            }
            div {
                section { class: "card data",
                    h2 { "Before you do" }
                    p { "There is no Paceborne server for everybody. Somebody you know, or you, runs one: a club, a family, a group of friends." }
                    p { "The owner of a server can see everything that is shared on it, also messages. Join only where you trust that person." }
                    p { "Until you share something, the server gets your name there and nothing else." }
                }
                div { class: "rows",
                    crate::ui::parts::Row { icon: crate::ui::icons::Icon::Lock, title: "Private places", text: "Cut out of everything before you share it", onclick: move |()| super::private_places(app) }
                }
            }
        }
    }
}

#[component]
fn Enter(place: String, server: Greeting, onback: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let fresh = server.fresh;
    let mut new = use_signal(|| fresh);
    let mut name = use_signal(|| friends.kept.peek().name.clone());
    let mut shown = use_signal(|| app.profile.peek().name.clone());
    let mut password = use_signal(String::new);
    let mut invite = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut bad = use_signal(String::new);
    let making = *new.read();
    let ready = is_name(name.read().trim())
        && if making {
            password.read().chars().count() >= SHORTEST && !shown.read().trim().is_empty()
        } else {
            !password.read().is_empty()
        };
    let (to, title) = (place.clone(), server.name.clone());
    let mut enter = move || {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        bad.set(String::new());
        let (to, title) = (to.clone(), title.clone());
        spawn(async move {
            let (name, password) = (name.peek().trim().to_string(), password.peek().clone());
            let device = system::device_name();
            let got: Result<Pass, Refused> = if *new.peek() {
                let (shown, invite) = (shown.peek().trim().into(), invite.peek().trim().into());
                ask(&to, None, &SignUp { name, password, shown, invite, device }, 40).await
            } else {
                ask(&to, None, &SignIn { name, password, device }, 40).await
            };
            match got {
                Ok(pass) => {
                    friends.came_in(to, title, pass);
                    app.replace(Screen::Friends(Page::Home));
                }
                Err(e) => {
                    bad.set(e.text);
                    busy.set(false);
                }
            }
        });
    };
    let code = if fresh { "Code from the log of the server" } else { "Invitation" };
    rsx! {
        form { class: "card form", onsubmit: move |e| { e.prevent_default(); enter(); },
            div { h2 { "{server.name}" } p { class: "fine", "{place}" } }
            if plain(&place) {
                p { class: "note", "The way to this server is not encrypted. That is fine at home. In a network with strangers they could read along." }
            }
            if fresh {
                p { "Nobody is here yet. The first account owns the server." }
            } else {
                Segments { label: "Account", options: vec!["I have an account".into(), "New here".into()], chosen: usize::from(making), onchange: move |i| new.set(i == 1) }
            }
            if making {
                label { class: "field", span { "Name that others see" }
                    input { initial_value: "{shown}", maxlength: "60", autocomplete: "name", oninput: move |e| shown.set(e.value()) }
                }
            }
            label { class: "field", span { if making { "Name to sign in with: small letters and digits" } else { "Name" } }
                input { initial_value: "{name}", maxlength: "30", autocapitalize: "none", spellcheck: "false", autocomplete: "username", oninput: move |e| name.set(e.value().to_lowercase()) }
            }
            label { class: "field", span { if making { "Password, at least {SHORTEST} characters" } else { "Password" } }
                input { r#type: "password", initial_value: "{password}", autocomplete: if making { "new-password" } else { "current-password" }, oninput: move |e| password.set(e.value()) }
            }
            if making && !(server.open && !fresh) {
                label { class: "field", span { "{code}" }
                    input { initial_value: "{invite}", autocapitalize: "none", spellcheck: "false", autocomplete: "off", oninput: move |e| invite.set(e.value()) }
                }
            }
            if !bad.read().is_empty() { p { class: "wrong", role: "alert", "{bad}" } }
            button { class: "button", r#type: "submit", disabled: !ready || *busy.read(), if *busy.read() { "One moment\u{2026}" } else if making { "Make the account" } else { "Sign in" } }
            button { class: "button second", r#type: "button", onclick: move |_| onback.call(()), "Another server" }
        }
    }
}
