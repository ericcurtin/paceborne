// SPDX-License-Identifier: Apache-2.0
//! Clubs: their people, their list, their week and their events.

use super::{home, open, use_ask, view, Friends, ItemCard, Page, PersonRow, Tell};
use crate::{
    model::App,
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Sheet, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_social::*;
use paceborne_words::{rsx, say};

pub fn leads(club: &Club) -> bool {
    matches!(club.role, Some(Role::Helper | Role::Owner))
}

fn is_in(club: &Club) -> bool {
    club.role.is_some_and(|r| r != Role::Asks)
}

fn people(n: u32) -> String {
    if n == 1 {
        "1 person".into()
    } else {
        say!("{n} people")
    }
}

#[component]
pub fn ClubsPage() -> Element {
    let app = use_context::<App>();
    let mut all = use_signal(|| 0usize);
    let mut making = use_signal(|| false);
    let got = use_ask(move || Clubs { all: *all.read() == 1 });
    let list = match view(got) {
        Err(wait) => wait,
        Ok(clubs) if clubs.is_empty() => rsx! {
            Empty { icon: Icon::People, title: "No clubs", text: if *all.read() == 1 { "Nobody has started one on this server." } else { "Look at all of them, or start one." },
                button { class: "button", onclick: move |_| making.set(true), "Start a club" }
            }
        },
        Ok(clubs) => rsx! {
            div { class: "rows",
                for c in clubs {
                    {
                        let id = c.id.clone();
                        let role = match c.role { Some(Role::Asks) => "Asked", Some(Role::Owner) => "Yours", Some(_) => "Member", None => "" };
                        rsx! { Row { key: "{c.id}", icon: Icon::People, title: c.name.clone(), text: people(c.people), value: role, onclick: move |()| open(app, Page::Club(id.clone())) } }
                    }
                }
            }
        },
    };
    rsx! {
        Head { title: "Clubs",
            button { class: "icon-button", "aria-label": "Start a club", onclick: move |_| making.set(true), Glyph { icon: Icon::Plus } }
        }
        Segments { label: "Which clubs", options: vec!["Mine".into(), "All".into()], chosen: *all.read(), onchange: move |i| all.set(i) }
        {list}
        if *making.read() { EditClub { onclose: move |()| making.set(false) } }
    }
}

#[component]
fn EditClub(#[props(default)] club: Option<Club>, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let new = club.is_none();
    let was = use_hook(|| club.clone().unwrap_or(Club { open: true, ..Club::default() }));
    let mut name = use_signal(|| was.name.clone());
    let mut text = use_signal(|| was.text.clone());
    let mut free = use_signal(|| was.open);
    let save = move |_| {
        let id = club.as_ref().map(|c| c.id.clone());
        let ask = SetClub { id, name: name.peek().trim().into(), text: text.peek().trim().into(), open: *free.peek() };
        spawn(async move {
            if let Some(club) = friends.tell(ask).await {
                onclose.call(());
                friends.again();
                if new {
                    open(app, Page::Club(club.id));
                }
            }
        });
    };
    rsx! {
        Sheet { title: if new { "Start a club" } else { "Change the club" }, onclose,
            div { class: "form",
                label { class: "field", span { "Name" } input { maxlength: "100", initial_value: "{name}", oninput: move |e| name.set(e.value()) } }
                label { class: "field", span { "About it" } textarea { rows: "3", maxlength: "2000", initial_value: "{text}", oninput: move |e| text.set(e.value()) } }
                Switch { title: "Anybody may come in", text: "Otherwise they ask, and you let them in", on: *free.read(), onchange: move |on| free.set(on) }
                button { class: "button full", disabled: name.read().trim().is_empty(), onclick: save, "Save" }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Out {
    Write,
    Edit,
    Menu,
    Tell,
}

#[component]
pub fn ClubView(id: String) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let units = app.profile.read().units;
    let mut part = use_signal(|| 0usize);
    let mut out = use_signal(|| None::<Out>);
    let key = id.clone();
    let got = use_ask(move || GetClub { id: key.clone() });
    let page = match view(got) {
        Ok(page) => page,
        Err(wait) => return rsx! { Head { title: "Club" } {wait} },
    };
    let club = page.club.clone();
    let (lead, inside) = (leads(&club), is_in(&club));
    let come = id.clone();
    let go = id.clone();
    let new_event = id.clone();
    let new_challenge = id.clone();
    let asking = club.role == Some(Role::Asks);
    rsx! {
        Head { title: club.name.clone(), sub: people(club.people),
            button { class: "icon-button", "aria-label": "More", onclick: move |_| out.set(Some(Out::Menu)), Glyph { icon: Icon::More } }
        }
        if !club.text.is_empty() { section { class: "card", p { class: "prose", "{club.text}" } } }
        if !inside {
            section { class: "card form",
                p { if asking { "You asked to come in. Somebody of the club has to say yes." } else if club.open { "Anybody may come in. Members see each other's posts and what is shared with the club." } else { "You ask, and somebody of the club lets you in." } }
                button { class: if asking { "button second" } else { "button" }, onclick: move |_| friends.send(JoinClub { id: come.clone(), on: !asking }, ""),
                    if asking { "Do not ask any more" } else if club.open { "Come in" } else { "Ask to come in" } }
            }
        } else {
            Segments { label: "Part of the club", options: ["Posts", "Week", "Events", "People"].map(String::from).to_vec(), chosen: *part.read(), onchange: move |i| part.set(i) }
            match *part.read() {
                0 => rsx! {
                    button { class: "button second full", onclick: move |_| out.set(Some(Out::Write)), Glyph { icon: Icon::Edit, size: 20 } "Write to the club" }
                    if page.items.is_empty() { p { class: "muted", "Nothing yet. Share an activity with the club, or write something." } }
                    for item in page.items.iter() { ItemCard { key: "{item.id}", item: item.clone() } }
                },
                1 => rsx! {
                    p { class: "muted", "Distance of the last seven days, of what each one shared with you or the club." }
                    super::boards::Board { places: page.board.iter().map(|p| (p.clone(), units.distance_named(p.value))).collect::<Vec<_>>() }
                    button { class: "button second full", onclick: move |_| super::boards::new_for(app, new_challenge.clone()), Glyph { icon: Icon::Flame, size: 20 } "Challenge in the club" }
                },
                2 => rsx! {
                    if page.events.is_empty() { p { class: "muted", "No events are planned." } }
                    div { class: "rows", for e in page.events.iter() { super::events::EventRow { key: "{e.id}", event: e.clone() } } }
                    if lead { button { class: "button second full", onclick: move |_| super::events::new_for(app, new_event.clone()), Glyph { icon: Icon::Plus, size: 20 } "Plan an event" } }
                },
                _ => rsx! {
                    div { class: "rows",
                        for (person, role) in page.people.iter() { Member { key: "{person.name}", club: club.clone(), person: person.clone(), role: *role } }
                    }
                },
            }
        }
        match *out.read() {
            Some(Out::Write) => rsx! { home::WritePost { club: Some(club.clone()), onclose: move |()| out.set(None) } },
            Some(Out::Edit) => rsx! { EditClub { club: Some(club.clone()), onclose: move |()| out.set(None) } },
            Some(Out::Tell) => rsx! { Tell { about: About::Club, target: id.clone(), onclose: move |()| out.set(None) } },
            Some(Out::Menu) => rsx! {
                Sheet { title: club.name.clone(), onclose: move |()| out.set(None),
                    div { class: "form",
                        if lead { button { class: "button second", onclick: move |_| out.set(Some(Out::Edit)), Glyph { icon: Icon::Edit, size: 20 } "Change the club" } }
                        if inside {
                            p { class: "fine", if club.role == Some(Role::Owner) { "When you leave, the oldest helper or member runs it. Without anybody it ends." } else { "What you shared with the club is no longer in it when you leave." } }
                            button { class: "button second", onclick: move |_| {
                                let id = go.clone();
                                out.set(None);
                                spawn(async move {
                                    if friends.tell(JoinClub { id, on: false }).await.is_some() { app.back(); friends.again(); }
                                });
                            }, "Leave the club" }
                        }
                        if club.role == Some(Role::Owner) { EndButton { text: "End the club for everybody", id: id.clone() } }
                        if !lead { button { class: "button second", onclick: move |_| out.set(Some(Out::Tell)), Glyph { icon: Icon::Alert, size: 20 } "Report" } }
                    }
                }
            },
            None => rsx! {},
        }
    }
}

#[component]
fn EndButton(text: String, id: String) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let mut sure = use_signal(|| false);
    if !*sure.read() {
        return rsx! { button { class: "button second", onclick: move |_| sure.set(true), Glyph { icon: Icon::Trash, size: 20 } "{text}" } };
    }
    rsx! {
        button { class: "button bad", onclick: move |_| {
            let id = id.clone();
            spawn(async move {
                if friends.tell(EndClub { id }).await.is_some() { app.back(); friends.again(); }
            });
        }, "Yes, end it. This cannot be undone." }
    }
}

#[component]
fn Member(club: Club, person: Person, role: Role) -> Element {
    let friends = use_context::<Friends>();
    let mut menu = use_signal(|| false);
    let (in_club, who) = (club.id.clone(), person.name.clone());
    let set = move |role: Option<Role>| {
        let (id, name) = (in_club.clone(), who.clone());
        move || {
            menu.set(false);
            friends.send(SetRole { id: id.clone(), name: name.clone(), role }, "");
        }
    };
    let owner = club.role == Some(Role::Owner);
    let can = !person.me && club.role > Some(role) && leads(&club);
    let (mut yes, mut no, mut out) = (set(Some(Role::Member)), set(None), set(None));
    let (mut help, mut plain, mut give) = (set(Some(Role::Helper)), set(Some(Role::Member)), set(Some(Role::Owner)));
    let text = match role {
        Role::Asks => "Wants to come in",
        Role::Member => "",
        Role::Helper => "Helper",
        Role::Owner => "Runs the club",
    };
    rsx! {
        PersonRow { person: person.clone(), text,
            if can && role == Role::Asks {
                button { class: "button small", onclick: move |_| yes(), "Let in" }
                button { class: "button small second", onclick: move |_| no(), "No" }
            } else if can {
                button { class: "icon-button", "aria-label": "Role of {person.shown}", onclick: move |_| menu.set(true), Glyph { icon: Icon::More } }
            }
        }
        if *menu.read() {
            Sheet { title: person.shown.clone(), onclose: move |()| menu.set(false),
                div { class: "form",
                    if owner {
                        if role == Role::Helper { button { class: "button second", onclick: move |_| plain(), "No longer a helper" } }
                        else { button { class: "button second", onclick: move |_| help(), "Make a helper" } }
                        button { class: "button second", onclick: move |_| give(), "Give the club to them" }
                    }
                    button { class: "button bad", onclick: move |_| out(), "Take out of the club" }
                }
            }
        }
    }
}
