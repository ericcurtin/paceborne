// SPDX-License-Identifier: Apache-2.0
//! The library of exercises.

use super::{figure::Figure, open};
use crate::{
    model::{use_view, App},
    screens::daily::{
        data::{day_inside, Daily},
        parts::{Typed, Why},
        Page,
    },
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Segments, Stat, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_gym::{
    log::best,
    moves::{self, instead_of, Filter},
    Exercise, Group, Level,
};
use paceborne_words::rsx;

pub fn level_name(l: Level) -> &'static str {
    match l {
        Level::Easy => "Easy",
        Level::Middle => "Middle",
        Level::Hard => "Hard",
    }
}

/// The list with its search. A press on one calls `onpick`.
#[component]
pub fn Library(onpick: EventHandler<&'static str>) -> Element {
    let daily = use_context::<Daily>();
    let words = use_view("words", String::new);
    let mut group = use_view("group", || None::<Group>);
    let mut most = use_view("most", || 2usize);
    let mut quiet = use_signal(|| false);
    let mut own_gear = use_signal(|| false);
    let filter = Filter {
        words: words.read().clone(),
        groups: group.read().into_iter().collect(),
        gear: if *own_gear.read() { super::filter(daily).gear } else { None },
        most: Some([Level::Easy, Level::Middle, Level::Hard][*most.read()]),
        quiet: *quiet.read(),
    };
    let list: Vec<&'static Exercise> = moves::all().filter(|e| filter.fits(e)).collect();
    rsx! {
        label { class: "field search", span { class: "sr", "Search" } Typed { kind: "search", placeholder: "Name or muscle", value: words } }
        div { class: "chips scroll", role: "group", "aria-label": "Kind of exercise",
            for g in Group::ALL { button { key: "{g.name()}", class: "chip plain", "aria-pressed": "{*group.read() == Some(g)}", onclick: move |_| { let new = if *group.peek() == Some(g) { None } else { Some(g) }; group.set(new); }, "{g.name()}" } }
        }
        details { class: "more",
            summary { "More filters" }
            div { class: "form",
                Segments { label: "How hard at most", options: ["Easy", "Middle", "All"].map(String::from).to_vec(), chosen: *most.read(), onchange: move |i| most.set(i) }
                div { class: "rows flat",
                    Switch { title: "Quiet", text: "Nothing with jumps", on: *quiet.read(), onchange: move |on| quiet.set(on) }
                    Switch { title: "Only with my gear", on: *own_gear.read(), onchange: move |on| own_gear.set(on) }
                }
            }
        }
        p { class: "muted", role: "status", if list.len() == 1 { "1 exercise" } else { "{list.len()} exercises" } }
        if list.is_empty() { section { class: "card", Empty { icon: Icon::Gym, title: "None fits", text: "Take a filter off or try another word." } } }
        div { class: "moves-grid",
            for e in list {
                button { key: "{e.key}", class: "move-tile", onclick: move |_| onpick.call(e.key),
                    Figure { exercise: e.key, still: true, height: 84 }
                    b { "{e.name}" }
                    span { "{level_name(e.level)}" if let Some(g) = e.gear { ", {g.name().to_lowercase()}" } }
                }
            }
        }
    }
}

#[component]
pub fn ExercisesPage() -> Element {
    let app = use_context::<App>();
    rsx! {
        Head { title: "Exercises" }
        Library { onpick: move |key: &'static str| open(app, Page::Exercise(key.into())) }
    }
}

#[component]
pub fn ExercisePage(kind: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let scales = app.profile.read().scales(false);
    let Some(e) = moves::find(&kind) else {
        return rsx! { Head { title: "Exercise" } section { class: "card", Empty { icon: Icon::Gym, title: "Not in the library", text: "" } } };
    };
    let diary = daily.diary.read();
    let b = best(&diary.logs, e.key);
    let any = b.reps.is_some() || b.seconds.is_some() || b.kg.is_some();
    let others = instead_of(e.key, &super::filter(daily));
    rsx! {
        Head { title: e.name, sub: format!("{}, {}", e.group.name(), level_name(e.level).to_lowercase()) }
        div { class: "columns",
            div {
                section { class: "card",
                    Figure { exercise: e.key, height: 260 }
                    p { class: "muted", "{e.works}" }
                    p { class: "fine", if e.sides { "One side, then the other. " } if let Some(g) = e.gear { "You need: {g.name().to_lowercase()}." } }
                }
            }
            div {
                section { class: "card", h2 { "How to do it" } ol { class: "how", for h in e.how { li { key: "{h}", "{h}" } } } }
                if any {
                    section { class: "card",
                        h2 { "Your best" }
                        dl { class: "stats",
                            if let Some((d, n)) = b.reps { Stat { name: "In one set, {day_inside(d)}", value: "{n}", unit: "times" } }
                            if let Some((d, n)) = b.seconds { Stat { name: "Held, {day_inside(d)}", value: "{n}", unit: "s" } }
                            if let Some((d, n)) = b.kg { Stat { name: "Weight, {day_inside(d)}", value: "{(n / scales.weight_factor() * 2.0).round() / 2.0}", unit: scales.weight_unit() } }
                            if let Some((_, n)) = b.one_rep { Stat { name: "Once at most, an estimate", value: "{n / scales.weight_factor():.0}", unit: scales.weight_unit() } }
                        }
                        if b.one_rep.is_some() { Why { topic: "best-lift" } }
                    }
                }
                if !others.is_empty() {
                    section {
                        div { class: "section-head sub", h2 { "Instead of it" } }
                        div { class: "rows",
                            for o in others.into_iter().take(4) {
                                button { key: "{o.key}", class: "row gym", onclick: move |_| open(app, Page::Exercise(o.key.into())),
                                    Figure { exercise: o.key, still: true, height: 52 }
                                    span { class: "row-text", b { "{o.name}" } span { "{o.works}" } }
                                    Glyph { icon: Icon::Next, size: 18 }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
