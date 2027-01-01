// SPDX-License-Identifier: Apache-2.0
//! A photo for the language model that somebody connected. The answer is text, which the page then
//! reads by its own rules and the person checks.

use super::{
    chat::{key_file, why},
    data::Daily,
    open, Page,
};
use crate::{
    model::App,
    net::{fetch, Ask},
    ui::{
        icons::Icon,
        parts::{Row, Sheet},
        pictures,
    },
};
use dioxus::prelude::*;
use paceborne_coach::chat::{lines, look, read, Photo, Request};
use paceborne_words::{rsx, say};

/// Drawn anew, so that the place and the time in the file stay behind.
const DRAW: &str = "
const by = Math.min(1, MOST / Math.max(img.naturalWidth, img.naturalHeight)), c = document.createElement('canvas');
c.width = Math.max(1, Math.round(img.naturalWidth * by));
c.height = Math.max(1, Math.round(img.naturalHeight * by));
const d = c.getContext('2d');
d.fillStyle = '#fff';
d.fillRect(0, 0, c.width, c.height);
d.drawImage(img, 0, 0, c.width, c.height);
return c.toDataURL('image/jpeg', 0.85).split(',')[1];
";

/// The longest side. Small print needs more points than a plate.
fn most(what: Photo) -> &'static str {
    match what {
        Photo::Food => "1024",
        Photo::Sheet => "2048",
    }
}

#[derive(Clone, PartialEq)]
enum Step {
    Rest,
    /// The model or the switch for photos is missing.
    Missing,
    Busy(&'static str),
    Check(Box<Request>, String),
    Failed(String),
}

#[component]
pub fn FromPhoto(what: ReadSignal<Photo>, title: String, onread: EventHandler<String>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut step = use_signal(|| Step::Rest);
    let settings = daily.settings.read().chat.clone();
    let is_ready = settings.on && settings.photos;
    let choose = move || {
        spawn(async move {
            let what = *what.peek();
            let Some(picture) = pictures::choose(true).await.into_iter().next() else { return };
            step.set(Step::Busy("One moment\u{2026}"));
            let drawn = match picture {
                Some(p) => pictures::draw::<String>(&p.bytes, &DRAW.replace("MOST", most(what))).await,
                None => None,
            };
            let Some(jpeg) = drawn else {
                return step.set(Step::Failed("The picture could not be read.".into()));
            };
            let key = std::fs::read_to_string(key_file(&app.dir())).unwrap_or_default();
            let chat = daily.settings.peek().chat.clone();
            step.set(match look(&chat, &key, what, &jpeg) {
                Ok(r) => Step::Check(Box::new(r), jpeg),
                Err(e) => Step::Failed(why(e).into()),
            });
        });
    };
    let send = move |_| {
        let Step::Check(r, _) = step.peek().clone() else { return };
        step.set(Step::Busy("Waiting for the answer. A small computer can take a minute or two."));
        spawn(async move {
            let headers = r.headers.iter().map(|(n, v)| (n.to_string(), v.clone())).collect();
            let ask = Ask { url: r.url.clone(), headers, body: Some(r.body.clone()), seconds: 180, ..Ask::default() };
            let answer = fetch(ask).await.map_err(|_| "Nobody answered at this address. Is the server running?".into());
            match answer.and_then(|(status, body)| read(status, &body)) {
                Ok(text) => match lines(&text) {
                    Some(text) => {
                        step.set(Step::Rest);
                        onread.call(text);
                    }
                    None => step.set(Step::Failed(match *what.peek() {
                        Photo::Food => "The model saw no food in this photo.".into(),
                        Photo::Sheet => "The model saw no laboratory sheet in this photo.".into(),
                    })),
                },
                Err(e) => step.set(Step::Failed(e)),
            }
        });
    };
    let is_busy = matches!(*step.read(), Step::Busy(_));
    let to = if is_ready {
        say!("Read by {}, which you connected", settings.model)
    } else {
        "Only with a language model that you connect. Off.".into()
    };
    let page = move |_| {
        step.set(Step::Rest);
        open(app, Page::Chat);
    };
    rsx! {
        div { class: "rows",
            Row { icon: Icon::Camera, title, text: to, onclick: move |()| match (is_busy, is_ready) { (true, _) => {} (_, true) => choose(), _ => step.set(Step::Missing) } }
        }
        match step.read().clone() {
            Step::Rest => rsx! {},
            Step::Busy(text) => rsx! { p { class: "muted", role: "status", "{text}" } },
            Step::Failed(text) => rsx! { p { class: "note", role: "alert", "{text}" } },
            Step::Missing => rsx! {
                Sheet { title: "Photos and the language model", onclose: move |()| step.set(Step::Rest),
                    p { "The app cannot see what is in a photo. A language model can, at an address that you enter, such as a server on your own computer. The photo then goes to that address, without its place and time, and to nobody else." }
                    if settings.on {
                        div { class: "actions",
                            button { class: "button second", onclick: move |_| step.set(Step::Rest), "Not now" }
                            button { class: "button lamp", onclick: move |_| { daily.set(|s| s.chat.photos = true); step.set(Step::Rest); choose(); }, "Allow photos" }
                        }
                        p { class: "fine", "At {settings.address}. You see every photo once more before it is sent." }
                    } else {
                        div { class: "actions",
                            button { class: "button second", onclick: move |_| step.set(Step::Rest), "Not now" }
                            button { class: "button lamp", onclick: page, "Connect a model" }
                        }
                    }
                }
            },
            Step::Check(r, jpeg) => rsx! {
                Sheet { title: "This is sent", onclose: move |()| step.set(Step::Rest),
                    img { class: "photo", src: "data:image/jpeg;base64,{jpeg}", alt: "The photo that is sent" }
                    details { class: "more", summary { "All of the message" } pre { class: "sent", "{r.shown()}" } }
                    div { class: "actions",
                        button { class: "button second", onclick: move |_| step.set(Step::Rest), "Do not send" }
                        button { class: "button lamp", onclick: send, "Send" }
                    }
                }
            },
        }
    }
}
