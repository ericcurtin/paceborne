// SPDX-License-Identifier: Apache-2.0
//! An online connection to a service that has values of the user, such as the maker of a tracker. It is
//! off until the user enters the address and a client of their own. Nothing of a service is in here.

mod fetch;
mod sign;

use crate::{
    model::{ago, App},
    net,
    screens::data::{Data, Doing},
    secret, system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Segments, Sheet, Switch},
    },
};
use dioxus::prelude::*;
use fetch::{Ended, Kept, Link};
use paceborne_core::address::is_safe;
use paceborne_files::{take::Report, Error};
use paceborne_store::Store;
use paceborne_tracker::link::now_ms;
use paceborne_words::{rsx, say};
use serde_json::Value;
use sign::{Client, Try};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// Where the store keeps it. Not shared with other devices.
const KEY: &str = "online";
/// Leads to the keys.
pub const FILE: &str = "online-key";
const FIRST: Duration = Duration::from_secs(60);
const EVERY: Duration = Duration::from_secs(3600);
const SPANS: [(&str, i64); 4] = [("A month", 30), ("3 months", 90), ("A year", 365), ("5 years", 1826)];

#[derive(Clone, Copy, PartialEq)]
pub struct Online {
    app: App,
    /// The next file that is chosen belongs to this.
    asked: Signal<bool>,
    client: Signal<Option<Client>>,
    /// Counts up when the store holds something new.
    turn: Signal<u32>,
}

fn kept(store: &Store) -> Option<Link> {
    store.get::<Option<Link>>(KEY).ok().flatten()
}

fn day() -> i64 {
    now_ms().div_euclid(86_400_000)
}

/// Fetches and writes down how it went.
fn work(store: &mut Store, file: &Path, tell: &mut dyn FnMut(&str, f64) -> bool) -> Result<Report, Ended> {
    let got = fetch::fetch(store, file, day(), tell);
    if let Some(mut link) = kept(store) {
        match &got {
            Ok(_) => (link.last_ms, link.failed) = (Some(now_ms()), None),
            Err(Ended::Over(why)) => link.failed = Some(why.clone()),
            Err(Ended::Stopped) => return got,
        }
        let _ = store.put(KEY, &Some(&link));
    }
    got
}

impl Online {
    pub fn provide(app: App) -> Online {
        use_context_provider(|| Online {
            app,
            asked: Signal::new(false),
            client: Signal::new(None),
            turn: Signal::new(0),
        })
    }

    fn file(self) -> PathBuf {
        self.app.dir().join(FILE)
    }

    /// Looks for the file of a client where one was asked for, and leaves the others.
    pub fn takes(mut self, files: Vec<Option<String>>) -> Vec<Option<String>> {
        if !self.asked.replace(false) {
            return files;
        }
        let found = files.iter().flatten().find_map(|f| Client::from_file(&std::fs::read_to_string(f).ok()?));
        if system::IS_ANDROID {
            // They are copies.
            for file in files.iter().flatten() {
                let _ = std::fs::remove_file(file);
            }
        }
        match found {
            Some(client) => self.client.set(Some(client)),
            None => self
                .app
                .warn("This is not the file of a client. The service lets you download it where you made the client."),
        }
        Vec::new()
    }

    fn save(mut self, link: Option<&Link>) -> bool {
        let good = self.app.store().borrow().put(KEY, &link).is_ok();
        if !good {
            self.app.warn("This could not be saved. Is the storage full?");
        }
        self.turn += 1;
        good
    }

    fn now(self, data: Data) {
        let file = self.file();
        data.run("Asking the service", move |store, tell| {
            let got = work(store, &file, &mut |what, part| tell(Doing::Busy(say!("Fetching: {what}"), Some(part))));
            match got {
                Ok(report) => Ok(Doing::Taken(Box::new(report))),
                Err(Ended::Stopped) => Err(Error::Stopped),
                Err(Ended::Over(why)) => Ok(Doing::Failed(why)),
            }
        });
    }

    fn leave(self) {
        secret::forget(&self.file());
        self.save(None);
    }

    /// Once soon after the start and then each hour, for as long as the app is open.
    pub fn follow(mut self, data: Data) {
        use_future(move || async move {
            if *self.app.sample.peek() {
                return;
            }
            let mut pause = FIRST;
            loop {
                tokio::time::sleep(pause).await;
                let on = kept(&self.app.store().borrow())
                    .is_some_and(|l| l.last_ms.is_some() && l.failed.as_deref() != Some(sign::OVER));
                if !on {
                    continue;
                }
                if !*self.app.awake.peek()
                    || data.is_working()
                    || crate::run::is_on(&self.app.live.peek())
                    || crate::run::is_waiting(self.app)
                {
                    pause = FIRST;
                    continue;
                }
                pause = EVERY;
                let (sender, answer) = tokio::sync::oneshot::channel();
                let (dir, file) = (self.app.dir(), self.file());
                std::thread::spawn(move || {
                    let got =
                        Store::open(&dir).ok().and_then(|mut store| work(&mut store, &file, &mut |_, _| true).ok());
                    let _ = sender.send(got);
                });
                if let Ok(Some(report)) = answer.await {
                    let new = report.activities + report.fuller;
                    if new > 0 || report.readings > 0 {
                        data.came_in(&report);
                    }
                    if new > 0 {
                        self.app.say(say!(
                            "From your online connection: {}.",
                            crate::ui::counted(new, "activity", "activities")
                        ));
                    }
                }
                self.turn += 1;
            }
        });
    }
}

/// The card on the page of the data.
#[component]
pub fn Setting(off: bool) -> Element {
    let online = use_context::<Online>();
    let data = use_context::<Data>();
    let mut begins = use_signal(|| false);
    let mut ends = use_signal(|| false);
    let _ = (online.turn.read(), data.is_busy());
    let link = kept(&online.app.store().borrow());
    let over = link.as_ref().is_some_and(|l| l.failed.as_deref() == Some(sign::OVER));
    rsx! {
        section { class: "card data",
            h2 { "An online connection" }
            if let Some(link) = link {
                p { "New values from this service come in once an hour while Paceborne is open." }
                p { class: "path", "{link.address}" }
                if let Some(why) = &link.failed {
                    p { class: "care", role: "status", "{why}" }
                } else if let Some(ms) = link.last_ms {
                    p { class: "fine", "Last time: {ago(ms)}." }
                }
                if over {
                    button { class: "button", disabled: off, onclick: move |_| begins.set(true), "Sign in again" }
                } else {
                    button { class: "button", disabled: off, onclick: move |_| online.now(data), "Fetch now" }
                }
                button { class: "button second", disabled: off, onclick: move |_| ends.set(true), "End the connection" }
            } else {
                p { "Some makers of trackers let you read your own values from their servers, also on a computer. This is off, and you do not need it where your phone already shares them." }
                button { class: "button second", disabled: off, onclick: move |_| begins.set(true), Glyph { icon: Icon::Plus, size: 20 } "Set it up" }
            }
        }
        if *begins.read() { SetUp { onclose: move |()| begins.set(false) } }
        if *ends.read() {
            Sheet { title: "End the connection", onclose: move |()| ends.set(false),
                div { class: "form",
                    p { "The key to your account is deleted from this device. What came in stays. In your account at the service you can take the permission back as well." }
                    button { class: "button", onclick: move |_| { ends.set(false); online.leave() }, "End it" }
                    button { class: "button second", onclick: move |_| ends.set(false), "Keep it" }
                }
            }
        }
    }
}

/// What a service offers to read: the name of the scope and what it is for.
type Offer = Vec<(String, String)>;

fn offer(text: &str) -> Option<Offer> {
    let v: Value = serde_json::from_str(text).ok()?;
    let all = v["auth"]["oauth2"]["scopes"].as_object()?;
    let of = |(name, v): (&String, &Value)| (name.clone(), v["description"].as_str().unwrap_or(name).to_string());
    let useful: Offer = all.iter().filter(|(name, _)| fetch::is_useful(name)).map(of).collect();
    (!useful.is_empty()).then_some(useful)
}

#[derive(Clone, PartialEq)]
enum Step {
    Where,
    What(Offer),
    Browser(Try),
}

#[component]
fn SetUp(onclose: EventHandler<()>) -> Element {
    let mut online = use_context::<Online>();
    let data = use_context::<Data>();
    let old = use_hook(|| kept(&online.app.store().borrow()));
    let mut address = use_signal(|| old.as_ref().map(|l| l.address.clone()).unwrap_or_default());
    let mut step = use_signal(|| Step::Where);
    let mut wanted = use_signal(Vec::<String>::new);
    let mut span = use_signal(|| 1_usize);
    let mut last = use_signal(String::new);
    let mut wrong = use_signal(|| None::<String>);
    let mut waits = use_signal(|| false);
    use_drop(move || online.asked.set(false));

    let look = move |e: FormEvent| {
        e.prevent_default();
        let at = address.peek().trim().trim_end_matches('/').to_string();
        if !is_safe(&at) {
            return wrong.set(Some("The address begins with https:// and has no spaces.".into()));
        }
        address.set(at.clone());
        wrong.set(None);
        waits.set(true);
        spawn(async move {
            let page =
                net::Ask { url: format!("{at}/$discovery/rest?version=v4"), most: 8 << 20, ..net::Ask::default() };
            let got = net::fetch(page).await;
            waits.set(false);
            match got.as_ref().map(|(status, text)| offer(text).filter(|_| *status == 200)) {
                Ok(Some(all)) => {
                    wanted.set(all.iter().map(|o| o.0.clone()).collect());
                    step.set(Step::What(all));
                }
                Ok(None) => wrong.set(Some("There is no service at this address that Paceborne understands.".into())),
                Err(_) => wrong.set(Some("Nothing answers at this address. Is the device online?".into())),
            }
        });
    };

    let finish = use_callback(move |(attempt, back): (Try, String)| {
        let code = match attempt.code(&back) {
            Ok(code) => code,
            Err(why) => return wrong.set(Some(why)),
        };
        let Some(client) = online.client.peek().clone() else { return };
        wrong.set(None);
        waits.set(true);
        let file = online.file();
        let old = old.clone();
        spawn(async move {
            let (sender, answer) = tokio::sync::oneshot::channel();
            let secret = client.secret.clone();
            std::thread::spawn(move || {
                let got = attempt.finish(&code).and_then(|keys| {
                    fetch::keep(&file, &Kept { secret, lasting: keys.lasting.clone() })?;
                    Ok(keys)
                });
                let _ = sender.send(got);
            });
            let got = answer.await.unwrap_or_else(|_| Err("It broke off. Try it once more.".into()));
            waits.set(false);
            let keys = match got {
                Ok(keys) => keys,
                Err(why) => return wrong.set(Some(why)),
            };
            let mut scopes = wanted.peek().clone();
            if !keys.scope.is_empty() {
                // On the page of the service some can be switched off.
                scopes.retain(|s| keys.scope.split(' ').any(|k| k == s));
            }
            let mut link = Link {
                address: address.peek().clone(),
                client,
                scopes,
                since: day() - SPANS[*span.peek()].1,
                ..Link::default()
            };
            if let Some(old) = old.filter(|o| o.address == link.address && o.since <= link.since) {
                (link.since, link.done) = (old.since, old.done);
            }
            if online.save(Some(&link)) {
                online.client.set(None);
                online.now(data);
            }
            onclose.call(());
        });
    });

    let here = step.read().clone();
    let client = online.client.read().clone();
    let (busy, chosen) = (*waits.read(), wanted.read().clone());
    rsx! {
        Sheet { title: "An online connection", onclose: move |()| onclose.call(()),
            match here {
                Step::Where => rsx! {
                    form { class: "form", onsubmit: look,
                        p { "Paceborne has no account at any service. You make a client of your own there, which is a name and a key for one program, and give both to Paceborne." }
                        ol { class: "steps",
                            li { "Open the page for developers of the service and make a client for a desktop app." }
                            li { "Add yourself to the people who may use it, and choose what may be read." }
                            li { "Download the file of the client and open it here." }
                        }
                        label { class: "field", span { "Address of the service" }
                            input { r#type: "url", inputmode: "url", autocomplete: "off", placeholder: "https://", initial_value: "{address}", oninput: move |e| address.set(e.value()) }
                        }
                        if let Some(c) = &client { p { class: "path", "{c.id}" } }
                        button { class: "button second", r#type: "button", onclick: move |_| { online.asked.set(true); system::act("pick"); },
                            if client.is_some() { "Another file" } else { "Open the file of the client" }
                        }
                        Wrong { text: wrong.read().clone() }
                        button { class: "button", r#type: "submit", disabled: busy || client.is_none() || address.read().trim().is_empty(), if busy { "Asking" } else { "Go on" } }
                    }
                },
                Step::What(all) => rsx! {
                    div { class: "form",
                        p { "Choose what Paceborne may read. It never writes there." }
                        div { class: "rows",
                            for (name, what) in all {
                                Switch { key: "{name}", title: what, on: chosen.contains(&name), onchange: move |on| {
                                    let mut w = wanted.write();
                                    w.retain(|n| *n != name);
                                    if on { w.push(name.clone()); }
                                } }
                            }
                        }
                        Segments { label: "How far back", options: SPANS.iter().map(|s| s.0.to_string()).collect::<Vec<_>>(), chosen: *span.read(), onchange: move |i| span.set(i) }
                        p { class: "fine", "How far back it goes. A year can take some minutes the first time." }
                        Wrong { text: wrong.read().clone() }
                        button { class: "button", disabled: chosen.is_empty(), onclick: move |_| {
                            let Some(client) = online.client.peek().clone() else { return };
                            spawn(async move {
                                let ear = if client.back.is_empty() { sign::listen().await.ok() } else { None };
                                let attempt = Try::new(client, ear.as_ref().map_or(1, |e| e.0));
                                step.set(Step::Browser(attempt.clone()));
                                if let Some((_, ear)) = ear {
                                    while let Ok(back) = sign::heard(&ear).await { finish.call((attempt.clone(), back)); }
                                }
                            });
                        }, "Go on" }
                    }
                },
                Step::Browser(attempt) => rsx! {
                    form { class: "form", onsubmit: { let attempt = attempt.clone(); move |e: FormEvent| { e.prevent_default(); finish.call((attempt.clone(), last.peek().clone())); } },
                        p { "Sign in on the page of the service, in your browser, and come back here. Paceborne never sees your password." }
                        OpenPage { address: attempt.page(&chosen) }
                        if attempt.is_heard() { p { class: "fine", "If nothing happens here afterwards, copy the address of the last page of the browser into this field." } }
                        else { p { class: "fine", "At the end the browser shows a page that has nothing to do with it. Copy the address of that page into this field." } }
                        label { class: "field", span { "Address of the last page" }
                            input { r#type: "url", inputmode: "url", autocomplete: "off", oninput: move |e| last.set(e.value()) }
                        }
                        Wrong { text: wrong.read().clone() }
                        button { class: "button second", r#type: "submit", disabled: busy || last.read().trim().is_empty(), if busy { "Asking" } else { "Done" } }
                    }
                },
            }
        }
    }
}

#[component]
fn Wrong(text: Option<String>) -> Element {
    rsx! {
        if let Some(text) = text { p { class: "warn-text", role: "alert", "{text}" } }
    }
}

/// Goes to the browser of the system.
#[component]
fn OpenPage(address: String) -> Element {
    rsx! {
        if system::IS_ANDROID {
            button { class: "button", r#type: "button", onclick: move |_| { system::ask(serde_json::json!({ "do": "browse", "address": address })); }, "Open the page" }
        } else {
            a { class: "button", href: "{address}", "Open the page" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_used_is_offered() {
        let page = r#"{"auth":{"oauth2":{"scopes":{
            "https://a.example/auth/x.sleep.readonly":{"description":"See your sleep"},
            "https://a.example/auth/x.sleep.writeonly":{"description":"Add sleep"},
            "https://a.example/auth/x.profile.readonly":{"description":"See your name"}}}}}"#;
        assert_eq!(
            offer(page).unwrap(),
            [("https://a.example/auth/x.sleep.readonly".to_string(), "See your sleep".to_string())]
        );
        assert_eq!(offer("<html>"), None);
        assert_eq!(offer(r#"{"auth":{}}"#), None);
    }
}
