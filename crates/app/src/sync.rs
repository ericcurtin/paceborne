// SPDX-License-Identifier: Apache-2.0
//! The devices of one person keep each other up to date, over a folder or a server of their own.

use crate::{
    model::{ago, App},
    net,
    screens::{
        data::{Data, Doing},
        friends::{net::plain, Friends},
    },
    system,
    ui::{
        counted,
        icons::{Glyph, Icon},
        parts::{Row, Segments, Sheet},
    },
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use dioxus::prelude::*;
use paceborne_files::{
    backup::SHORTEST,
    sync::{self, At, Found, InFolder, Place, State, Went},
    Error,
};
use paceborne_social::{Call, DropFile, Files, GetFile, PutFile, Refused};
use paceborne_store::Store;
use paceborne_tracker::link::now_ms;
use paceborne_words::{rsx, say};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const PAUSE: Duration = Duration::from_secs(120);
const LOOK: Duration = Duration::from_secs(5);

/// The own account on a server. It is asked from a thread that may wait.
#[derive(Clone)]
struct OnServer {
    address: String,
    token: String,
}

impl OnServer {
    fn ask<C: Call>(&self, question: &C) -> Result<C::Answer, Error> {
        let refused = |text: &str| Error::Refused(text.into());
        let ask = net::Ask {
            url: format!("{}/api/{}", self.address, C::PATH),
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Authorization".into(), format!("Bearer {}", self.token)),
            ],
            body: Some(serde_json::to_string(question).map_err(|e| refused(&e.to_string()))?),
            seconds: 120,
            most: 60 << 20,
        };
        let (status, text) = net::wait(&ask).map_err(|_| refused("the server does not answer"))?;
        if status == 200 {
            return serde_json::from_str(&text).map_err(|_| refused("the server answered with something else"));
        }
        let why = serde_json::from_str::<Refused>(&text).map(|r| r.text);
        Err(refused(why.as_deref().unwrap_or("there is no Paceborne server at this address")))
    }
}

impl Place for OnServer {
    fn files(&mut self) -> Result<Vec<Found>, Error> {
        let all = self.ask(&Files {})?;
        Ok(all.into_iter().map(|f| Found { name: f.name, at_ms: f.at_ms }).collect())
    }

    fn get(&mut self, name: &str) -> Result<Vec<u8>, Error> {
        let text = self.ask(&GetFile { name: name.into() })?;
        STANDARD.decode(text).map_err(|_| Error::NotABackup)
    }

    fn put(&mut self, name: &str, data: Vec<u8>) -> Result<(), Error> {
        self.ask(&PutFile { name: name.into(), data: STANDARD.encode(data) })
    }

    fn remove(&mut self, name: &str) -> Result<(), Error> {
        self.ask(&DropFile { name: name.into() })
    }
}

/// What a device calls itself in the names of its files.
fn own_name() -> &'static str {
    match () {
        () if system::IS_ANDROID || system::IS_IPHONE => "phone",
        () if cfg!(windows) => "windows",
        () if cfg!(target_os = "macos") => "mac",
        () => "linux",
    }
}

/// `linux1a2b3c4d5e` in words.
fn title_of(device: &str) -> String {
    let digits = device.len().saturating_sub(sync::DIGITS);
    let (kind, number) = device.split_at_checked(digits).unwrap_or((device, ""));
    let kind = match kind {
        "phone" => "Phone",
        "windows" => "Windows computer",
        "mac" => "Mac",
        "linux" => "Linux computer",
        _ => "Device",
    };
    format!("{kind} {}", number.get(..4).unwrap_or(number))
}

fn said(went: &Went) -> String {
    let came = match (went.came.activities, went.came.others) {
        (0, 0) => "Nothing new from your other devices.".into(),
        (0, _) => "Up to date with your other devices.".into(),
        (n, _) => say!("From your other devices: {}.", counted(n, "activity", "activities")),
    };
    match went.shut {
        0 => came,
        n => say!("{came} {} could not be opened yet.", counted(n, "file", "files")),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Meet {
    app: App,
    data: Data,
    friends: Friends,
    state: Signal<Option<State>>,
    /// Why the last time did not go well.
    trouble: Signal<Option<String>>,
    /// The next folder that is chosen is for this.
    asked: Signal<bool>,
    folder: Signal<Option<PathBuf>>,
}

impl Meet {
    pub fn provide(app: App, data: Data, friends: Friends) -> Meet {
        use_context_provider(|| Meet {
            app,
            data,
            friends,
            state: Signal::new(sync::state(&app.store().borrow())),
            trouble: Signal::new(None),
            asked: Signal::new(false),
            folder: Signal::new(None),
        })
    }

    /// Whether the folder was asked for here.
    pub fn takes(mut self, folder: &std::path::Path) -> bool {
        let mine = self.asked.replace(false);
        if mine {
            self.folder.set(Some(folder.into()));
        }
        mine
    }

    fn server(self) -> Option<OnServer> {
        let kept = self.friends.kept.peek();
        Some(OnServer { address: kept.address.clone(), token: kept.token.clone()? })
    }

    fn place(self, at: &At) -> Result<Box<dyn Place + Send>, Error> {
        match at {
            At::Folder(path) => Ok(Box::new(InFolder(path.clone()))),
            At::Server => match self.server() {
                Some(server) => Ok(Box::new(server)),
                None => Err(Error::Refused("you are signed out of your server".into())),
            },
        }
    }

    fn work(
        self,
        title: &str,
        at: &At,
        work: impl FnOnce(&mut Store, &mut dyn Place) -> Result<String, Error> + Send + 'static,
    ) {
        let place = self.place(at);
        self.data.run(title, move |store, _| Ok(Doing::Done(work(store, &mut *place?)?)));
    }

    fn begin(self, at: At, password: String, first: bool) {
        let dir = self.app.dir();
        self.work("Looking for your other devices", &at.clone(), move |store, place| {
            let there = place.files()?.iter().any(|f| sync::is_one(&f.name));
            if there == first {
                let text = if first {
                    "other devices of yours are there already. Choose “One more device”"
                } else {
                    "no other device of yours has been there yet"
                };
                return Err(Error::Refused(text.into()));
            }
            let state = State::new(at, own_name(), password)?;
            let went = sync::begin(store, &dir, place, state, now_ms())?;
            Ok(if first {
                "Everything of this device is there now. Go on with the next device.".into()
            } else {
                said(&went)
            })
        });
    }

    fn now(mut self) {
        let Some(at) = self.state.peek().as_ref().map(|s| s.at.clone()) else { return };
        self.trouble.set(None);
        let dir = self.app.dir();
        self.work("Asking your other devices", &at, move |store, place| {
            Ok(sync::round(store, &dir, place, now_ms())?.map_or_else(String::new, |went| said(&went)))
        });
    }

    fn end(mut self) {
        let Some(at) = self.state.peek().as_ref().map(|s| s.at.clone()) else { return };
        self.trouble.set(None);
        let place = self.place(&at);
        self.data.run("Ending it", move |store, _| {
            let clean = place.and_then(|mut place| sync::end(store, Some(&mut *place)));
            Ok(Doing::Done(if clean.is_ok() {
                "This device goes its own way now. All data is still here.".into()
            } else {
                sync::end(store, None)?;
                "This device goes its own way now. Its files could not be removed from there.".into()
            }))
        });
    }

    fn forget(self, device: String) {
        let Some(at) = self.state.peek().as_ref().map(|s| s.at.clone()) else { return };
        self.work("Removing the device", &at, move |store, place| {
            sync::drop_device(store, place, &device)?;
            Ok("Removed. What came from it is still here.".into())
        });
    }

    /// Reads again how it stands, because the work is done elsewhere.
    fn look(mut self) {
        let now = sync::state(&self.app.store().borrow());
        if *self.state.peek() != now {
            self.state.set(now);
        }
    }

    /// Asks now and then while the app is on the screen, and at once when it comes back.
    pub fn follow(mut self) {
        use_effect(move || {
            if !self.data.is_busy() {
                self.look();
            }
        });
        use_future(move || async move {
            if *self.app.sample.peek() {
                return;
            }
            let mut last: Option<Instant> = None;
            loop {
                tokio::time::sleep(LOOK).await;
                if !*self.app.awake.peek() {
                    last = None;
                    continue;
                }
                let running = crate::run::is_on(&self.app.live.peek()) || crate::run::is_waiting(self.app);
                if running || self.data.is_working() || last.is_some_and(|l| l.elapsed() < PAUSE) {
                    continue;
                }
                let Some(at) = self.state.peek().as_ref().map(|s| s.at.clone()) else { continue };
                last = Some(Instant::now());
                let (sender, answer) = tokio::sync::oneshot::channel();
                let (dir, place) = (self.app.dir(), self.place(&at));
                std::thread::spawn(move || {
                    let went =
                        place.and_then(|mut place| sync::round(&mut Store::open(&dir)?, &dir, &mut *place, now_ms()));
                    let _ = sender.send(went);
                });
                match answer.await {
                    Ok(Ok(Some(went))) => {
                        self.trouble.set(None);
                        if !went.came.is_none() {
                            self.data.fresh();
                        }
                        if went.came.activities > 0 {
                            self.app.say(said(&went));
                        }
                    }
                    Ok(Err(e)) => self.trouble.set(Some(format!("{e}."))),
                    _ => {}
                }
                self.look();
            }
        });
    }
}

/// The card on the page of the data.
#[component]
pub fn Setting(off: bool) -> Element {
    let meet = use_context::<Meet>();
    let mut begins = use_signal(|| false);
    let mut ends = use_signal(|| false);
    let mut gone = use_signal(|| None::<String>);
    let state = meet.state.read().clone();
    rsx! {
        section { class: "card data",
            h2 { "Your other devices" }
            match state {
                None => rsx! {
                    p { "A phone and a computer can have the same activities, health values, diary and story. They meet in a folder or on your own server, and everything there is encrypted." }
                    button { class: "button second", disabled: off, onclick: move |_| begins.set(true), Glyph { icon: Icon::Plus, size: 20 } "Join the devices" }
                },
                Some(state) => rsx! {
                    match &state.at {
                        At::Folder(path) => rsx! { p { "They meet in this folder while Paceborne is open:" } p { class: "path", "{path.display()}" } },
                        At::Server => rsx! { p { "They meet on your server while Paceborne is open." } },
                    }
                    if let Some(trouble) = meet.trouble.read().as_ref() {
                        p { class: "care", role: "status", "The last time it did not work: {trouble}" }
                    } else if let Some(ms) = state.at_ms {
                        p { class: "fine", "Last time: {ago(ms)}." }
                    }
                    if state.others.is_empty() {
                        p { class: "fine", "Nothing has come from another device yet. Join there too, with the same password." }
                    } else {
                        div { class: "rows",
                            for (device, ms) in state.others.clone() {
                                Row { key: "{device}", title: title_of(&device), text: say!("Last change {}", ago(ms)), onclick: move |()| gone.set(Some(device.clone())) }
                            }
                        }
                    }
                    button { class: "button", disabled: off, onclick: move |_| meet.now(), "Do it now" }
                    button { class: "button second", disabled: off, onclick: move |_| ends.set(true), "Leave the others" }
                },
            }
        }
        if *begins.read() { Join { onclose: move |()| begins.set(false) } }
        if *ends.read() {
            Sheet { title: "Leave the others", onclose: move |()| ends.set(false),
                div { class: "form",
                    p { "All data stays on this device and on the others. From now on changes stay where they are made, and the files of this device are removed from the meeting place." }
                    button { class: "button", onclick: move |_| { ends.set(false); meet.end() }, "Leave" }
                    button { class: "button second", onclick: move |_| ends.set(false), "Stay" }
                }
            }
        }
        if let Some(device) = gone.read().clone() {
            Sheet { title: title_of(&device), onclose: move |()| gone.set(None),
                div { class: "form",
                    p { "If this device is sold, lost or broken, remove it here. What came from it stays, and its files go. If it still has Paceborne and the password, it would come back by itself." }
                    button { class: "button bad", disabled: off, onclick: move |_| { gone.set(None); meet.forget(device.clone()) }, "Remove this device" }
                    button { class: "button second", onclick: move |_| gone.set(None), "Keep it" }
                }
            }
        }
    }
}

#[component]
fn Join(onclose: EventHandler<()>) -> Element {
    let mut meet = use_context::<Meet>();
    let mut more = use_signal(|| false);
    let mut first = use_signal(String::new);
    let mut second = use_signal(String::new);
    let server = meet.friends.is_in();
    // A phone has no folder that something else could carry around.
    let mut on_server = use_signal(|| system::IS_PHONE);
    let (more_now, on) = (*more.read(), *on_server.read());
    let folder = meet.folder.read().clone();
    let long = first.read().chars().count() >= SHORTEST;
    let same = more_now || *first.read() == *second.read();
    let ready = long && same && if on { server } else { folder.is_some() };
    let go = move |e: FormEvent| {
        e.prevent_default();
        let at = match meet.folder.peek().clone() {
            _ if on => At::Server,
            Some(path) => At::Folder(path),
            None => return,
        };
        if ready {
            meet.begin(at, first.peek().clone(), !more_now);
            onclose.call(());
        }
    };
    rsx! {
        Sheet { title: "Join the devices", onclose: move |()| onclose.call(()),
            form { class: "form", onsubmit: go,
                Segments { label: "Which device this is", options: vec!["The first device".into(), "One more device".into()], chosen: usize::from(more_now), onchange: move |i| more.set(i == 1) }
                if more_now {
                    p { "Activities, health values and the diary of all devices come together. The settings and the story of the others count, those of this device go." }
                } else {
                    p { "Begin with the device that has your story and your settings." }
                }
                if !system::IS_PHONE {
                    Segments { label: "Where they meet", options: vec!["In a folder".into(), "On my server".into()], chosen: usize::from(on), onchange: move |i| on_server.set(i == 1) }
                }
                if on {
                    if server {
                        p { class: "fine", "On {meet.friends.kept.read().address}, in your own account. The server sees how many files there are, how large and when they come, and nothing else." }
                        if plain(&meet.friends.kept.read().address) { p { class: "warn-text", "The way to this server is not encrypted. The files themselves are." } }
                    } else {
                        p { class: "warn-text", "Sign in to your server first, on the page of your friends. Every device uses the same account." }
                    }
                } else {
                    p { class: "fine", "A drive that all devices reach, or a folder that another program keeps the same on all of them." }
                    if let Some(path) = &folder { p { class: "path", "{path.display()}" } }
                    button { class: "button second", r#type: "button", onclick: move |_| { meet.asked.set(true); system::act("folder"); }, if folder.is_some() { "Another folder" } else { "Choose the folder" } }
                }
                label { class: "field", span { if more_now { "Password of the other devices" } else { "Password" } }
                    input { r#type: "password", autocomplete: if more_now { "current-password" } else { "new-password" }, initial_value: "{first}", oninput: move |e| first.set(e.value()) }
                }
                if !more_now {
                    label { class: "field", span { "Once more" }
                        input { r#type: "password", autocomplete: "new-password", initial_value: "{second}", oninput: move |e| second.set(e.value()) }
                    }
                    p { class: "fine", role: "status",
                        if !long { "At least {SHORTEST} characters. Each device asks for it once." } else if !same { "The two are not the same yet." } else { "Good. Write it down for the next device." }
                    }
                }
                button { class: "button", r#type: "submit", disabled: !ready, "Join" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_files::sync::Came;

    #[test]
    fn devices_and_what_came_have_words() {
        let state = State::new(At::Server, "linux", "a long password".into()).unwrap();
        assert_eq!(title_of(&state.me), format!("Linux computer {}", &state.me[5..9]));
        assert_eq!((title_of("x"), title_of("")), ("Device x".into(), "Device ".into()));
        let mut went = Went { came: Came { activities: 1, others: 4 }, ..Went::default() };
        assert_eq!(said(&went), "From your other devices: 1 activity.");
        went = Went { shut: 2, ..Went::default() };
        assert_eq!(said(&went), "Nothing new from your other devices. 2 files could not be opened yet.");
    }
}
