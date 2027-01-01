// SPDX-License-Identifier: Apache-2.0
//! Friends and clubs over a server that somebody runs for themselves. Off until an address is entered.

mod account;
mod boards;
mod clubs;
mod copy;
mod events;
mod home;
mod item;
mod join;
mod live;
pub mod net;
mod owner;
mod people;
mod season;
mod segments;
pub mod share;
mod sheet;
pub mod threads;

pub use net::Friends;

use crate::{
    model::{ago, local, App, Screen},
    ui::{
        charts::RouteShape,
        icons::{sport, Glyph, Icon},
        parts::{Empty, Head},
    },
};
use dioxus::prelude::*;
use paceborne_core::units::{clock, count};
use paceborne_social::{Call, Cheer, Follow, GetPicture, Item, Person, Seen};
use paceborne_words::{rsx, say, Dated};

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Home,
    Join,
    Account,
    News,
    Find,
    Followers,
    Person(String),
    Item(String),
    /// Share an activity of this device.
    Share(String),
    Clubs,
    Club(String),
    Events,
    Event(String),
    /// The sheet of an event, for a wall and to send.
    EventSheet(String),
    Challenges,
    Challenge(String),
    Week,
    Segments,
    Segment(String),
    Threads,
    Thread(String),
    Lives,
    /// Somebody who is out, by name.
    Live(String),
    Reports,
}

impl Page {
    pub fn name(&self) -> &'static str {
        match self {
            Page::Home => "Friends",
            Page::Join => "Use a server",
            Page::Account => "Account",
            Page::News => "News",
            Page::Find => "Find people",
            Page::Followers => "Followers",
            Page::Person(_) => "Person",
            Page::Item(_) => "Shared",
            Page::Share(_) => "Share",
            Page::Clubs | Page::Club(_) => "Clubs",
            Page::Events | Page::Event(_) | Page::EventSheet(_) => "Events",
            Page::Challenges | Page::Challenge(_) => "Challenges",
            Page::Week => "This week",
            Page::Segments | Page::Segment(_) => "Segments",
            Page::Threads | Page::Thread(_) => "Messages",
            Page::Lives | Page::Live(_) => "On the way now",
            Page::Reports => "Reports",
        }
    }

    pub fn from_name(name: &str) -> Option<Page> {
        if let Some((kind, id)) = name.split_once(':') {
            let id = id.to_string();
            return Some(match kind {
                "person" => Page::Person(id),
                "item" => Page::Item(id),
                "share" => Page::Share(id),
                "club" => Page::Club(id),
                "event" => Page::Event(id),
                "event-sheet" => Page::EventSheet(id),
                "challenge" => Page::Challenge(id),
                "segment" => Page::Segment(id),
                "thread" => Page::Thread(id),
                "live" => Page::Live(id),
                _ => return None,
            });
        }
        Some(match name {
            "home" => Page::Home,
            "join" => Page::Join,
            "account" => Page::Account,
            "news" => Page::News,
            "find" => Page::Find,
            "followers" => Page::Followers,
            "clubs" => Page::Clubs,
            "events" => Page::Events,
            "challenges" => Page::Challenges,
            "week" => Page::Week,
            "segments" => Page::Segments,
            "messages" => Page::Threads,
            "lives" => Page::Lives,
            "reports" => Page::Reports,
            _ => return None,
        })
    }
}

pub fn open(app: App, page: Page) {
    app.open(Screen::Friends(page));
}

/// Places that are cut out of everything before it leaves the device.
pub fn private_places(app: App) {
    app.open(Screen::Map(super::maps::Page::Private));
}

#[component]
pub fn FriendsPage(page: Page) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    // Somebody who has an account already can still take everything out of it and close it.
    if app.profile.read().is_young(crate::model::year()) && page != Page::Account {
        return rsx! {
            Head { title: page.name() }
            Empty { icon: Icon::People, title: "From sixteen on", text: "Friends, clubs and messages are off for younger people. Everything else in Paceborne works without them.",
                if friends.is_in() { button { class: "button second", onclick: move |_| open(app, Page::Account), "Your account" } }
            }
        };
    }
    if !friends.is_in() && !matches!(page, Page::Home | Page::Join) {
        return rsx! {
            Head { title: page.name() }
            Empty { icon: Icon::Link, title: "You are signed out", text: "Sign in to your server to see this.",
                button { class: "button", onclick: move |_| app.replace(Screen::Friends(Page::Join)), "Sign in" }
            }
        };
    }
    match page {
        Page::Home => rsx! { home::Home {} },
        Page::Join => rsx! { join::Join {} },
        Page::Account => rsx! { account::Account {} },
        Page::News => rsx! { home::NewsPage {} },
        Page::Find => rsx! { people::FindPeople {} },
        Page::Followers => rsx! { people::FollowersPage {} },
        Page::Person(name) => rsx! { people::PersonPage { key: "{name}", name } },
        Page::Item(id) => rsx! { item::ItemPage { key: "{id}", id } },
        Page::Share(id) => rsx! { share::SharePage { key: "{id}", id } },
        Page::Clubs => rsx! { clubs::ClubsPage {} },
        Page::Club(id) => rsx! { clubs::ClubView { key: "{id}", id } },
        Page::Events => rsx! { events::EventsPage {} },
        Page::Event(id) => rsx! { events::EventView { key: "{id}", id } },
        Page::EventSheet(id) => rsx! { sheet::EventSheet { key: "{id}", id } },
        Page::Challenges => rsx! { boards::ChallengesPage {} },
        Page::Challenge(id) => rsx! { boards::ChallengeView { key: "{id}", id } },
        Page::Week => rsx! { boards::WeekPage {} },
        Page::Segments => rsx! { segments::SegmentsPage {} },
        Page::Segment(id) => rsx! { segments::SegmentView { key: "{id}", id } },
        Page::Threads => rsx! { threads::ThreadsPage {} },
        Page::Thread(id) => rsx! { threads::ThreadView { key: "{id}", id } },
        Page::Lives => rsx! { live::LivesPage {} },
        Page::Live(name) => rsx! { live::LiveView { key: "{name}", name } },
        Page::Reports => rsx! { owner::ReportsPage {} },
    }
}

pub type Got<T> = Resource<Result<T, String>>;

/// Asks when the page opens, and again after every change.
pub fn use_ask<C: Call>(question: impl Fn() -> C + 'static) -> Got<C::Answer> {
    let friends = use_context::<Friends>();
    use_resource(move || {
        friends.turn.read();
        let question = question();
        async move { friends.ask(question).await }
    })
}

/// The answer, or what stands there without one.
pub fn view<T: Clone + 'static>(got: Got<T>) -> Result<T, Element> {
    match &*got.read() {
        Some(Ok(answer)) => Ok(answer.clone()),
        Some(Err(text)) => Err(rsx! { Failed { text: text.clone() } }),
        None => Err(rsx! { p { class: "waiting", role: "status", "One moment\u{2026}" } }),
    }
}

#[component]
fn Failed(text: String) -> Element {
    let friends = use_context::<Friends>();
    rsx! {
        section { class: "card data bad", role: "alert",
            p { "{text}" }
            button { class: "button second", onclick: move |_| friends.again(), "Try again" }
        }
    }
}

/// The picture of somebody, or the first letters of the name.
#[component]
pub fn Face(person: Person, #[props(default)] big: bool) -> Element {
    let mut friends = use_context::<Friends>();
    let name = person.name.clone();
    let has = person.has_picture;
    use_effect(use_reactive((&name, &has), move |(name, has)| {
        if has && !friends.faces.read().contains_key(&name) {
            friends.faces.write().insert(name.clone(), None);
            let name = name.clone();
            spawn(async move {
                if let Ok(picture) = friends.ask(GetPicture { name: name.clone() }).await {
                    friends.faces.write().insert(name, picture);
                }
            });
        }
    }));
    let picture = friends.faces.read().get(&person.name).cloned().flatten().filter(|_| has);
    let letters: String = person.shown.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect();
    let mixed = person.name.bytes().fold(0u32, |n, b| n.wrapping_mul(31).wrapping_add(u32::from(b)));
    let tone = (mixed ^ (mixed >> 5)) % 5;
    rsx! {
        span { class: if big { "face big t{tone}" } else { "face t{tone}" }, "aria-hidden": "true",
            if let Some(picture) = picture { img { src: picture_url(&picture), alt: "" } } else { "{letters.to_uppercase()}" }
        }
    }
}

/// Base64 of a PNG begins with its mark; everything else that the server takes is a JPEG.
pub fn picture_url(data: &str) -> String {
    format!("data:image/{};base64,{data}", if data.starts_with("iVBOR") { "png" } else { "jpeg" })
}

/// A person in a list, with something at the end.
#[component]
pub fn PersonRow(person: Person, #[props(default)] text: String, children: Element) -> Element {
    let app = use_context::<App>();
    let name = person.name.clone();
    let under = if text.is_empty() { format!("@{}", person.name) } else { text };
    rsx! {
        div { class: "row person",
            button { class: "person-open", onclick: move |_| open(app, Page::Person(name.clone())),
                Face { person: person.clone() }
                span { class: "row-text", b { "{person.shown}" } span { "{under}" } }
            }
            {children}
        }
    }
}

/// Follow, or stop it.
#[component]
pub fn FollowButton(person: Person) -> Element {
    let friends = use_context::<Friends>();
    if person.me || person.blocked {
        return rsx! {};
    }
    let on = person.follow == Follow::No;
    let text = match person.follow {
        Follow::No if person.approves => "Ask to follow",
        Follow::No => "Follow",
        Follow::Asked => "Asked",
        Follow::Yes => "Following",
    };
    rsx! {
        button { class: if on { "button small" } else { "button small second" }, "aria-pressed": "{!on}",
            onclick: move |_| friends.send(paceborne_social::SetFollow { name: person.name.clone(), on }, ""), "{text}" }
    }
}

pub fn seen_name(seen: Seen) -> &'static str {
    match seen {
        Seen::Me => "Only you",
        Seen::Followers => "Followers",
        Seen::All => "Everybody",
    }
}

/// The numbers of a shared activity in one line.
pub fn facts(app: App, a: &paceborne_social::Shared) -> Vec<(&'static str, String)> {
    let units = app.profile.read().units;
    let mut facts = Vec::new();
    if a.meters > 10.0 {
        facts.push(("Distance", units.distance_named(a.meters)));
    }
    facts.push(("Moving time", clock(a.moving_s)));
    if a.meters > 10.0 && a.moving_s > 0.0 && a.sport.rate() != paceborne_core::sport::Rate::None {
        let name = if a.sport.rate() == paceborne_core::sport::Rate::Speed { "Speed" } else { "Pace" };
        facts
            .push((name, format!("{} {}", units.rate(a.sport, Some(a.meters / a.moving_s)), units.rate_name(a.sport))));
    }
    if let Some(up) = a.ascent.filter(|u| *u >= 1.0) {
        facts.push(("Climbed", units.height(up)));
    }
    if let Some(heart) = a.avg_heart {
        facts.push(("Heart rate", say!("{heart} bpm")));
    }
    if let Some(power) = a.avg_power {
        facts.push(("Power", say!("{power} W")));
    }
    if let Some(kcal) = a.kcal {
        facts.push(("Energy", say!("{} kcal", count(kcal.round() as i64))));
    }
    if let Some(effort) = a.effort {
        facts.push(("Effort", format!("{effort}")));
    }
    facts
}

pub fn when(a: &paceborne_social::Shared) -> String {
    let shape = if a.hour_hidden { "%-d %B %Y" } else { "%-d %B %Y, %H:%M" };
    local(a.start_ms, a.offset_min).said(shape)
}

/// Something shared, as it stands in a list.
#[component]
pub fn ItemCard(item: Item) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let (id, by, cheer) = (item.id.clone(), item.by.name.clone(), item.id.clone());
    let on = !item.cheered;
    rsx! {
        article { class: "card post",
            header { class: "post-head",
                button { class: "person-open", onclick: move |_| open(app, Page::Person(by.clone())),
                    Face { person: item.by.clone() }
                    span { class: "row-text",
                        b { "{item.by.shown}" }
                        span {
                            "{ago(item.at_ms)}"
                            if let Some(club) = &item.club { " \u{b7} {club.name}" }
                            if item.by.me && (item.club.is_none() || item.seen != Seen::Me) { " \u{b7} {seen_name(item.seen)}" }
                        }
                    }
                }
            }
            button { class: "post-body", onclick: move |_| open(app, Page::Item(id.clone())),
                if let Some(a) = &item.activity {
                    h3 { Glyph { icon: sport(a.sport), size: 20 } "{a.name}" }
                    dl { class: "post-facts", for (name, value) in facts(app, a).into_iter().take(3) { div { key: "{name}", dt { "{name}" } dd { "{value}" } } } }
                    if item.line.len() > 1 { RouteShape { points: item.line.clone(), height: 180 } }
                }
                if !item.text.is_empty() { p { class: "prose", "{item.text}" } }
                if item.picture { ItemPicture { id: item.id.clone() } }
            }
            if !item.with.is_empty() {
                p { class: "fine", "Together with " {item.with.iter().map(|p| p.shown.as_str()).collect::<Vec<_>>().join(", ")} }
            }
            footer { class: "post-foot",
                button { class: "chip", "aria-pressed": "{item.cheered}", disabled: item.by.me,
                    onclick: move |_| friends.send(Cheer { id: cheer.clone(), on }, ""),
                    Glyph { icon: Icon::Heart, size: 18 } "{item.cheers}" span { class: "unseen", " cheers" }
                }
                button { class: "chip", onclick: move |_| open(app, Page::Item(item.id.clone())),
                    Glyph { icon: Icon::Speech, size: 18 } "{item.comments}" span { class: "unseen", " comments" }
                }
            }
        }
    }
}

#[component]
pub fn ItemPicture(id: String) -> Element {
    let friends = use_context::<Friends>();
    let picture = use_resource(move || {
        let id = id.clone();
        async move { friends.ask(paceborne_social::GetItemPicture { id }).await.ok().flatten() }
    });
    let data = picture.read().clone().flatten();
    rsx! {
        if let Some(data) = data { img { class: "post-picture", src: picture_url(&data), alt: "A picture that belongs to this post" } }
    }
}

/// A link that others can open, to copy and on phones to send.
#[component]
pub fn LinkField(label: String, link: String) -> Element {
    let text = link.clone();
    rsx! {
        label { class: "field", span { "{label}" }
            input { readonly: true, value: "{link}" }
        }
        if crate::system::IS_PHONE {
            button { class: "button second", onclick: move |_| { crate::system::ask(serde_json::json!({ "do": "share-text", "text": text })); },
                Glyph { icon: Icon::Share, size: 20 } "Send the link"
            }
        }
    }
}

/// Report something to the owner of the server.
#[component]
pub fn Tell(about: paceborne_social::About, target: String, onclose: EventHandler<()>) -> Element {
    let friends = use_context::<Friends>();
    let mut text = use_signal(String::new);
    rsx! {
        crate::ui::parts::Sheet { title: "Report", onclose,
            p { "The owner of the server sees what you report and your name, and can hide it. The person does not find out who it was." }
            label { class: "field", span { "What is wrong with it?" }
                textarea { rows: "3", maxlength: "2000", initial_value: "{text}", oninput: move |e| text.set(e.value()) }
            }
            button { class: "button full", disabled: text.read().trim().is_empty(), onclick: move |_| {
                friends.send(paceborne_social::Tell { about, target: target.clone(), text: text.peek().trim().into() }, "Reported.");
                onclose.call(());
            }, "Report it" }
        }
    }
}

/// For the next person on this device.
pub fn forget() {
    boards::forget();
    events::forget();
}
