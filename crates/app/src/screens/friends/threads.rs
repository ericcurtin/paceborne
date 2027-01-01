// SPDX-License-Identifier: Apache-2.0
//! Messages between two or more people.

use super::{open, use_ask, view, Face, Friends, Got, Page};
use crate::{
    atlas::Atlas,
    model::{ago, App, Screen},
    screens::maps::Page as Way,
    ui::{
        charts::RouteShape,
        icons::{Glyph, Icon},
        parts::{Empty, Head, Sheet},
    },
    ways::Saved,
};
use dioxus::prelude::*;
use paceborne_formats::course::Course;
use paceborne_social::*;
use paceborne_words::rsx;

const PAGE: usize = 50;

/// Opens the messages with somebody, and begins them when there are none.
pub fn write_to(friends: Friends, name: String) {
    spawn(async move {
        if let Some(thread) = friends.tell(NewThread { names: vec![name], title: String::new() }).await {
            open(friends.app, Page::Thread(thread.id));
        }
    });
}

fn title(t: &Thread) -> String {
    if !t.title.is_empty() {
        return t.title.clone();
    }
    let others: Vec<&str> = t.people.iter().filter(|p| !p.me).map(|p| p.shown.as_str()).collect();
    if others.is_empty() {
        "Only you are left".into()
    } else {
        others.join(", ")
    }
}

#[component]
pub fn ThreadsPage() -> Element {
    let app = use_context::<App>();
    let mut making = use_signal(|| false);
    let got = use_ask(|| Threads {});
    let list = match view(got) {
        Err(wait) => wait,
        Ok(all) if all.is_empty() => {
            rsx! { Empty { icon: Icon::Speech, title: "No messages", text: "Write to somebody you follow. The owner of the server could read it, so nothing for that goes here." } }
        }
        Ok(all) => rsx! {
            div { class: "rows",
                for t in all {
                    {
                        let (name, id) = (title(&t), t.id.clone());
                        rsx! {
                            button { key: "{t.id}", class: "row", onclick: move |_| open(app, Page::Thread(id.clone())),
                                if let Some(p) = t.people.iter().find(|p| !p.me) { Face { person: p.clone() } }
                                span { class: "row-text", b { "{name}" } span { class: "one-line", "{t.last}" } }
                                span { class: "row-value", if t.unread > 0 { b { class: "count", "{t.unread}" span { class: "unseen", " new" } } } else { "{ago(t.last_ms)}" } }
                            }
                        }
                    }
                }
            }
        },
    };
    rsx! {
        Head { title: "Messages",
            button { class: "icon-button", "aria-label": "New message", onclick: move |_| making.set(true), Glyph { icon: Icon::Plus } }
        }
        {list}
        if *making.read() { NewOne { onclose: move |()| making.set(false) } }
    }
}

/// The people on both sides of following, by name.
fn known(got: Got<(Vec<Person>, Vec<Person>)>) -> Result<Vec<Person>, Element> {
    view(got).map(|(them, mine)| {
        let mut all = mine;
        all.extend(them);
        all.sort_by(|a, b| a.shown.to_lowercase().cmp(&b.shown.to_lowercase()).then(a.name.cmp(&b.name)));
        all.dedup_by(|a, b| a.name == b.name);
        all
    })
}

/// People who may be written to, to choose some.
#[component]
fn NewOne(onclose: EventHandler<()>) -> Element {
    let friends = use_context::<Friends>();
    let got = use_ask(|| Followers {});
    let mut names = use_signal(Vec::<String>::new);
    let mut called = use_signal(String::new);
    let people = known(got);
    let begin = move |_| {
        let names = names.peek().clone();
        spawn(async move {
            if let Some(t) = friends.tell(NewThread { names, title: called.peek().trim().into() }).await {
                onclose.call(());
                open(friends.app, Page::Thread(t.id));
            }
        });
    };
    rsx! {
        Sheet { title: "New message", onclose,
            match people {
                Err(wait) => wait,
                Ok(all) if all.is_empty() => rsx! { p { "Follow somebody first." } },
                Ok(all) => rsx! {
                    div { class: "chips",
                        for p in all {
                            {
                                let (name, on) = (p.name.clone(), names.read().contains(&p.name));
                                rsx! {
                                    button { key: "{p.name}", class: "chip", "aria-pressed": "{on}", onclick: move |_| {
                                        let mut names = names.write();
                                        if on { names.retain(|n| *n != name) } else { names.push(name.clone()) }
                                    }, "{p.shown}" }
                                }
                            }
                        }
                    }
                },
            }
            if names.read().len() > 1 {
                label { class: "field", span { "Name of the group" } input { maxlength: "100", placeholder: "optional", initial_value: "{called}", oninput: move |e| called.set(e.value()) } }
            }
            button { class: "button full", disabled: names.read().is_empty(), onclick: begin, "Write" }
        }
    }
}

/// A route that came in a message. It can be kept among the own ones.
#[component]
fn RouteIn(thread: String, message: String, route: SentRoute, mine: bool) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let keep = move |_| {
        let ask = GetSentRoute { thread: thread.clone(), message: message.clone() };
        async move {
            let Some(course) = friends.tell(ask).await else { return };
            let kept = Saved::from_course(course, 0);
            let id = kept.id.clone();
            if atlas.book.keep(kept) {
                app.open(Screen::Map(Way::Route(id)));
            }
        }
    };
    rsx! {
        div { class: "sent-route",
            RouteShape { points: route.line.clone(), height: 180 }
            b { "{route.name}" }
            span { class: "fine", "{units.distance_named(route.meters)}" }
            if !mine { button { class: "button small", onclick: keep, "Keep and open" } }
        }
    }
}

/// To whom a route goes, and with which words.
#[component]
pub fn SendRoute(course: Course, onclose: EventHandler<()>) -> Element {
    let friends = use_context::<Friends>();
    let threads = use_ask(|| Threads {});
    let people = use_ask(|| Followers {});
    let mut to = use_signal(|| None::<To>);
    let mut words = use_signal(String::new);
    let name = course.name.clone();
    let all = view(threads).and_then(|threads| {
        let groups = threads.iter().filter(|t| t.people.len() != 1 || !t.title.is_empty());
        let mut all: Vec<(To, String)> = groups.map(|t| (To::Thread(t.id.clone()), title(t))).collect();
        all.extend(known(people)?.into_iter().map(|p| (To::Person(p.name), p.shown)));
        Ok(all)
    });
    let send = move |_| {
        let (route, text, chosen) = (Some(course.clone()), words.peek().trim().to_string(), to.peek().clone());
        async move {
            let thread = match chosen {
                Some(To::Thread(id)) => id,
                Some(To::Person(name)) => {
                    let Some(t) = friends.tell(NewThread { names: vec![name], title: String::new() }).await else {
                        return;
                    };
                    t.id
                }
                None => return,
            };
            if friends.tell(Write { thread: thread.clone(), text, item: None, route }).await.is_some() {
                onclose.call(());
                open(friends.app, Page::Thread(thread));
            }
        }
    };
    rsx! {
        Sheet { title: "Send \u{201c}{name}\u{201d}", onclose,
            match all {
                Err(wait) => wait,
                Ok(all) if all.is_empty() => rsx! { p { "Follow somebody first." } },
                Ok(all) => rsx! {
                    div { class: "chips", role: "group", "aria-label": "To whom",
                        for (one, shown) in all {
                            button { key: "{one:?}", class: "chip", "aria-pressed": to.read().as_ref() == Some(&one), onclick: move |_| to.set(Some(one.clone())), "{shown}" }
                        }
                    }
                },
            }
            label { class: "field", span { "Words with it" } input { maxlength: "2000", placeholder: "optional", initial_value: "{words}", oninput: move |e| words.set(e.value()) } }
            button { class: "button full", disabled: to.read().is_none(), onclick: send, "Send" }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum To {
    Thread(String),
    Person(String),
}

#[component]
pub fn ThreadView(id: String) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let mut all = use_signal(Vec::<Message>::new);
    let mut more = use_signal(|| false);
    let mut text = use_signal(String::new);
    let mut bad = use_signal(String::new);
    let mut sure = use_signal(|| false);
    let (key, back, write, leave) = (id.clone(), id.clone(), id.clone(), id.clone());
    let threads = use_ask(|| Threads {});
    // New ones are asked for while the page is open and the app in front.
    use_future(move || {
        let id = key.clone();
        async move {
            loop {
                if *app.awake.peek() || all.peek().is_empty() {
                    match friends.ask(Read { thread: id.clone(), before_ms: None }).await {
                        Ok(new) => {
                            let old = all.peek().clone();
                            if old.is_empty() {
                                more.set(new.len() >= PAGE);
                            }
                            let mut joined: Vec<Message> =
                                old.into_iter().filter(|m| new.iter().all(|n| n.id != m.id)).collect();
                            joined.extend(new);
                            joined.sort_by_key(|m| m.at_ms);
                            if *all.peek() != joined {
                                all.set(joined);
                            }
                            bad.set(String::new());
                        }
                        Err(e) => bad.set(e),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        }
    });
    let older = move |_| {
        let thread = back.clone();
        async move {
            more.set(false);
            let before_ms = all.peek().first().map(|m| m.at_ms);
            if let Some(mut old) = friends.tell(Read { thread, before_ms }).await {
                more.set(old.len() >= PAGE);
                old.sort_by_key(|m| m.at_ms);
                all.write().splice(0..0, old);
            }
        }
    };
    let send = move |e: FormEvent| {
        e.prevent_default();
        let words = text.peek().trim().to_string();
        if words.is_empty() {
            return;
        }
        let thread = write.clone();
        text.set(String::new());
        crate::ui::put("message", "");
        spawn(async move {
            match friends.ask(Write { thread, text: words.clone(), item: None, route: None }).await {
                Ok(m) => all.write().push(m),
                Err(e) => {
                    // Nothing that was written gets lost.
                    crate::ui::put("message", &words);
                    text.set(words);
                    app.warn(e);
                }
            }
        });
    };
    let name = threads
        .read()
        .as_ref()
        .and_then(|t| t.as_ref().ok()?.iter().find(|t| t.id == id).map(title))
        .unwrap_or_else(|| "Messages".into());
    // Between two people it is clear who wrote.
    let others: std::collections::HashSet<String> =
        all.read().iter().filter(|m| !m.by.me).map(|m| m.by.name.clone()).collect();
    rsx! {
        Head { title: name,
            button { class: "icon-button", "aria-label": "Leave", onclick: move |_| sure.set(true), Glyph { icon: Icon::Trash } }
        }
        if !bad.read().is_empty() { p { class: "wrong", role: "alert", "{bad}" } }
        if *more.read() { button { class: "text-button", onclick: older, "Show older ones" } }
        ul { class: "talk", "aria-live": "polite",
            for m in all.read().iter() {
                li { key: "{m.id}", class: if m.by.me { "mine" },
                    if !m.by.me && others.len() > 1 { span { class: "fine", "{m.by.shown}" } }
                    if !m.text.is_empty() { p { "{m.text}" } }
                    if let Some(item) = &m.item { super::ItemCard { item: item.clone() } }
                    if let Some(route) = &m.route { RouteIn { thread: id.clone(), message: m.id.clone(), route: route.clone(), mine: m.by.me } }
                    span { class: "fine", "{ago(m.at_ms)}" }
                }
            }
        }
        form { class: "say stay", onsubmit: send,
            input { id: "message", "aria-label": "Your message", placeholder: "Message", maxlength: "2000", initial_value: "{text}", oninput: move |e| text.set(e.value()) }
            button { class: "button small", r#type: "submit", disabled: text.read().trim().is_empty(), "Send" }
        }
        if *sure.read() {
            Sheet { title: "Leave these messages?", onclose: move |()| sure.set(false),
                p { "You no longer see them. The others keep them." }
                button { class: "button full bad", onclick: move |_| {
                    let thread = leave.clone();
                    spawn(async move { if friends.tell(LeaveThread { thread }).await.is_some() { app.back(); } });
                }, "Leave" }
            }
        }
    }
}
