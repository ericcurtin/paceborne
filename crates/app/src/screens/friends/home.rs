// SPDX-License-Identifier: Apache-2.0
//! What people shared, and the way to everything else.

use super::{open, use_ask, view, Friends, ItemCard, Page, PersonRow};
use crate::{
    model::{ago, App},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Sheet},
    },
};
use dioxus::prelude::*;
use paceborne_social::{AnswerAsk, Asks, Club, Feed, GetNews, Item, News, NewsKind, Post, Seen};
use paceborne_words::{rsx, say};

const PAGE: usize = 30;

#[component]
pub fn Home() -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    use_future(move || async move { friends.refresh().await });
    let mut writing = use_signal(|| false);
    if !friends.is_in() {
        return rsx! { Outside {} };
    }
    let me = friends.me.read().clone().unwrap_or_default();
    let count = |n: u32| n.to_string();
    let places = [
        (Icon::Speech, "Messages", Page::Threads, me.unread),
        (Icon::Signal, "Out now", Page::Lives, 0),
        (Icon::People, "Clubs", Page::Clubs, 0),
        (Icon::Clock, "Events", Page::Events, 0),
        (Icon::Flame, "Challenges", Page::Challenges, 0),
        (Icon::Steps, "This week", Page::Week, 0),
        (Icon::Route, "Segments", Page::Segments, 0),
        (Icon::Plus, "Find people", Page::Find, 0),
        (Icon::Settings, "Account", Page::Account, 0),
    ];
    rsx! {
        Head { title: "Friends", sub: friends.kept.read().title.clone(),
            button { class: "icon-button", "aria-label": if me.news > 0 { "News, {me.news} new" } else { "News" }, onclick: move |_| open(app, Page::News),
                Glyph { icon: Icon::Bell } if me.news > 0 { i { class: "mark", "aria-hidden": "true" } }
            }
        }
        div { class: "columns feed",
            div {
                button { class: "button second full", onclick: move |_| writing.set(true), Glyph { icon: Icon::Edit, size: 20 } "Write something" }
                FeedList {}
            }
            div { class: "feed-side",
                if me.asks + me.reports > 0 {
                    div { class: "rows",
                        if me.asks > 0 { Row { icon: Icon::People, tone: "lamp", title: "They want to follow you", value: count(me.asks), onclick: move |()| open(app, Page::News) } }
                        if me.reports > 0 { Row { icon: Icon::Alert, tone: "lamp", title: "Reports", text: "You own this server", value: count(me.reports), onclick: move |()| open(app, Page::Reports) } }
                    }
                }
                nav { class: "card places", "aria-label": "Pages of friends",
                    for (icon, title, page, new) in places {
                        button { key: "{title}", onclick: move |_| open(app, page.clone()),
                            span { class: "badge", Glyph { icon, size: 22 } if new > 0 { em { class: "count", "{new}" } } }
                            "{title}"
                        }
                    }
                }
            }
        }
        if *writing.read() { WritePost { onclose: move |()| writing.set(false) } }
    }
}

#[component]
fn Outside() -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let known = !friends.kept.read().address.is_empty();
    rsx! {
        Head { title: "Friends" }
        Empty { icon: Icon::People,
            title: if known { "You are signed out" } else { "Share with people you know" },
            text: "Follow each other, cheer, run a club, plan events and compare on segments. It works over a small server that one of you runs. Without one nothing is missing in the rest of the app, and nothing is sent.",
            button { class: "button", onclick: move |_| open(app, Page::Join), if known { "Sign in" } else { "Use a server" } }
        }
    }
}

/// Reads on when the end is reached.
#[component]
pub fn FeedList(#[props(default)] club: Option<String>) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let mut items = use_signal(Vec::<Item>::new);
    let mut more = use_signal(|| false);
    let place = club.clone();
    let first = use_ask(move || Feed { before_ms: None, club: place.clone() });
    use_effect(move || {
        if let Some(Ok(new)) = &*first.read() {
            more.set(new.len() >= PAGE);
            items.set(new.clone());
        }
    });
    let older = move |_| {
        let club = club.clone();
        async move {
            more.set(false);
            let before_ms = items.peek().last().map(|i| i.at_ms);
            if let Some(old) = friends.tell(Feed { before_ms, club }).await {
                more.set(old.len() >= PAGE);
                items.write().extend(old);
            }
        }
    };
    if let Err(wait) = view(first) {
        return wait;
    }
    rsx! {
        if items.read().is_empty() {
            Empty { icon: Icon::People, title: "Quiet here", text: "What you and the people you follow share stands here. Open one of your activities and choose Share with friends.",
                button { class: "button second", onclick: move |_| open(app, Page::Find), "Find people" }
            }
        }
        for item in items.read().iter() { ItemCard { key: "{item.id}", item: item.clone() } }
        if *more.read() { button { class: "button second full", onclick: older, "Show older ones" } }
    }
}

#[component]
pub fn WritePost(#[props(default)] club: Option<Club>, onclose: EventHandler<()>) -> Element {
    let friends = use_context::<Friends>();
    let mut text = use_signal(String::new);
    // A post to a club is for the club alone.
    let mut seen = use_signal(|| if club.is_some() { Seen::Me } else { Seen::Followers });
    let mut picture = use_signal(|| None::<String>);
    let to = club.as_ref().map(|c| c.id.clone());
    rsx! {
        Sheet { title: "Write something", onclose,
            label { class: "field", span { if let Some(c) = &club { "To {c.name}" } else { "To your followers. With @ and a name you call somebody." } }
                textarea { rows: "5", maxlength: "2000", initial_value: "{text}", oninput: move |e| text.set(e.value()) }
            }
            super::account::PictureInput { label: "Picture", large: true, onpicture: move |p| picture.set(p) }
            if let Some(data) = &*picture.read() { img { class: "post-picture", src: super::picture_url(data), alt: "The picture you chose" } }
            if club.is_none() {
                div { class: "field", span { "Who sees it" }
                    Segments { label: "Who sees it", options: vec!["Followers".into(), "Everybody".into()], chosen: usize::from(*seen.read() == Seen::All),
                        onchange: move |i| seen.set([Seen::Followers, Seen::All][i]) }
                }
            }
            button { class: "button full", disabled: text.read().trim().is_empty(), onclick: move |_| {
                friends.send(Post { text: text.peek().trim().into(), seen: *seen.peek(), club: to.clone(), picture: picture.peek().clone() }, "");
                onclose.call(());
            }, "Post it" }
        }
    }
}

#[component]
pub fn NewsPage() -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let asks = use_ask(|| Asks {});
    let news = use_ask(|| GetNews {});
    use_effect(move || {
        // They count as read now.
        if news.read().is_some() {
            spawn(async move { friends.refresh().await });
        }
    });
    let wanting = asks.read().as_ref().and_then(|a| a.as_ref().ok()).cloned().unwrap_or_default();
    let list = match view(news) {
        Err(wait) => wait,
        Ok(all) if all.is_empty() && wanting.is_empty() => rsx! {
            Empty { icon: Icon::Bell, title: "Nothing yet", text: "Comments, cheers and new followers stand here." }
        },
        Ok(all) => {
            rsx! { div { class: "rows", for (i, news) in all.into_iter().enumerate() { NewsRow { key: "{i}", news } } } }
        }
    };
    rsx! {
        Head { title: "News" }
        if !wanting.is_empty() {
            div { class: "section-head", h2 { "They want to follow you" } }
            div { class: "rows",
                for person in wanting {
                    {
                        let (yes, no) = (person.name.clone(), person.name.clone());
                        rsx! {
                            PersonRow { key: "{person.name}", person,
                                button { class: "button small", onclick: move |_| friends.send(AnswerAsk { name: yes.clone(), yes: true }, ""), "Let in" }
                                button { class: "button small second", onclick: move |_| friends.send(AnswerAsk { name: no.clone(), yes: false }, ""), "No" }
                            }
                        }
                    }
                }
            }
        }
        {list}
        div { class: "rows", Row { icon: Icon::People, title: "All followers", onclick: move |()| open(app, Page::Followers) } }
    }
}

#[component]
fn NewsRow(news: News) -> Element {
    let app = use_context::<App>();
    let who = &news.by.shown;
    let (icon, title) = match news.kind {
        NewsKind::Comment => (Icon::Speech, say!("{who} wrote")),
        NewsKind::Cheer => (Icon::Heart, say!("{who} cheers")),
        NewsKind::Called => (Icon::Speech, say!("{who} called you")),
        NewsKind::Follows => (Icon::People, say!("{who} follows you")),
        NewsKind::Asks => (Icon::People, say!("{who} asks to follow you")),
    };
    let text = if news.text.is_empty() { String::new() } else { format!("{} \u{b7} ", news.text) };
    let to = news.item.clone().map_or(Page::Person(news.by.name.clone()), Page::Item);
    rsx! { Row { icon, title, text: "{text}{ago(news.at_ms)}", onclick: move |()| open(app, to.clone()) } }
}
