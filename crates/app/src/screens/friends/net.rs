// SPDX-License-Identifier: Apache-2.0
//! What this device keeps about the server, and every question to it.

use crate::{model::App, net};
use dioxus::{core::spawn_forever, prelude::*};
use paceborne_social::{outgoing::Hide, Call, Greeting, Me, Pass, Refused, Seen, Why, VERSION};
use paceborne_words::say;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Display};

/// What of the week others see in the list of the week.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeekShown {
    pub steps: bool,
    pub meters: bool,
    pub effort: bool,
}

impl WeekShown {
    pub fn any(self) -> bool {
        self.steps || self.meters || self.effort
    }
}

/// Without an address nothing is ever sent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub address: String,
    /// How the server calls itself.
    pub title: String,
    pub token: Option<String>,
    /// My name there.
    pub name: String,
    /// How the last activity was shared; the next one starts with the same.
    pub seen: Seen,
    pub hide: Hide,
    pub heat: bool,
    pub week: WeekShown,
}

const KEY: &str = "friends";

#[derive(Clone, Copy, PartialEq)]
pub struct Friends {
    pub app: App,
    pub kept: Signal<Kept>,
    pub me: Signal<Option<Me>>,
    /// Pictures of people that came already.
    pub faces: Signal<BTreeMap<String, Option<String>>>,
    /// Grows when something changed on the server, so that the screens ask again.
    pub turn: Signal<u32>,
}

/// Where the encryption ends, in words for people.
pub fn plain(address: &str) -> bool {
    address.starts_with("http://")
}

/// One question to a server.
pub async fn ask<C: Call>(
    address: &str,
    token: Option<&str>,
    question: &C,
    seconds: u64,
) -> Result<C::Answer, Refused> {
    let no = |why, text: &str| Refused { why, text: text.into() };
    let mut headers = vec![("Content-Type".into(), "application/json".into())];
    if let Some(token) = token {
        headers.push(("Authorization".into(), format!("Bearer {token}")));
    }
    let body = serde_json::to_string(question).map_err(|e| no(Why::Wrong, &e.to_string()))?;
    let url = format!("{address}/api/{}", C::PATH);
    let (status, text) =
        net::fetch(net::Ask { url, headers, body: Some(body), seconds, most: 400 << 20 }).await.map_err(|_| {
            no(Why::Broken, "The server does not answer. Is this device online, and is the server running?")
        })?;
    if status == 200 {
        return serde_json::from_str(&text).map_err(|_| {
            no(Why::Broken, "The server answered with something else. Its version may not fit to this app.")
        });
    }
    Err(serde_json::from_str(&text)
        .unwrap_or_else(|_| no(Why::Broken, &say!("There is no Paceborne server at this address (answer {status})."))))
}

/// Says hello, and finds out whether the two fit together.
pub async fn hello(address: &str) -> Result<Greeting, String> {
    let server = ask(address, None, &paceborne_social::Hello {}, 15).await.map_err(|e| e.text)?;
    match server.version {
        VERSION => Ok(server),
        v if v > VERSION => Err("The server is newer than this app. Update the app first.".into()),
        _ => Err("The server is older than this app. Its owner has to update it.".into()),
    }
}

impl Friends {
    pub fn provide(app: App) -> Friends {
        let friends = Friends {
            app,
            kept: use_signal(|| app.store().borrow().get(KEY).unwrap_or_default()),
            me: use_signal(|| None),
            faces: use_signal(BTreeMap::new),
            turn: use_signal(|| 0),
        };
        use_context_provider(|| friends)
    }

    pub fn set(mut self, change: impl FnOnce(&mut Kept)) {
        change(&mut self.kept.write());
        if self.app.store().borrow().put(KEY, &*self.kept.peek()).is_err() {
            self.app.warn("This could not be saved. Is the storage full?");
        }
    }

    pub fn is_in(self) -> bool {
        self.kept.read().token.is_some()
    }

    /// The screens ask the server again.
    pub fn again(mut self) {
        *self.turn.write() += 1;
    }

    pub async fn ask<C: Call>(self, question: C) -> Result<C::Answer, String> {
        self.ask_for(question, 40).await
    }

    pub async fn ask_for<C: Call>(mut self, question: C, seconds: u64) -> Result<C::Answer, String> {
        let (address, token) = {
            let kept = self.kept.peek();
            (kept.address.clone(), kept.token.clone())
        };
        let Some(token) = token else { return Err("You are signed out.".into()) };
        ask(&address, Some(&token), &question, seconds).await.map_err(|e| {
            // Another device may have ended this one, unless a new sign-in was faster.
            if e.why == Why::SignIn && self.kept.peek().token.as_deref() == Some(&token) {
                self.set(|k| k.token = None);
                self.me.set(None);
            }
            e.text
        })
    }

    /// Asks, and says it when that failed.
    pub async fn tell<C: Call>(self, question: C) -> Option<C::Answer> {
        match self.ask(question).await {
            Ok(answer) => Some(answer),
            Err(e) => {
                self.app.warn(e);
                None
            }
        }
    }

    /// Asks in the background; then the screens ask again.
    pub fn send<C: Call>(self, question: C, said: impl Display) {
        let said = said.to_string();
        spawn_forever(async move {
            if self.tell(question).await.is_some() {
                if !said.is_empty() {
                    self.app.say(said);
                }
                self.again();
            }
        });
    }

    pub fn came_in(mut self, address: String, title: String, pass: Pass) {
        self.set(|k| {
            k.address = address;
            k.title = title;
            k.token = Some(pass.token);
            k.name = pass.me.person.name.clone();
        });
        self.me.set(Some(pass.me));
        self.again();
    }

    /// Forgets the server on this device.
    pub fn forget(mut self) {
        crate::sending::set(self.app, None);
        crate::sending::allow(self.app, None);
        self.set(|k| *k = Kept { hide: k.hide, ..Kept::default() });
        self.me.set(None);
        self.faces.write().clear();
    }

    pub async fn refresh(mut self) {
        if self.is_in() {
            if let Ok(me) = self.ask(paceborne_social::GetMe {}).await {
                self.me.set(Some(me));
            }
        }
    }
}
