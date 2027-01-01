// SPDX-License-Identifier: Apache-2.0
//! The slow story. Its parts open with the steps of the day.

use crate::{
    model::{today, App},
    screens::daily::{
        data::{day_inside, Daily},
        known::Known,
        open,
        parts::Wait,
        settings::Tale,
        Page,
    },
    ui::{
        icons::Icon,
        parts::{Head, Prose, Row},
    },
};
use chrono::NaiveDate;
use dioxus::prelude::*;
use paceborne_core::units::count;
use paceborne_drive::What;
use paceborne_story::{
    library::library,
    walk::{walked, Walked, STEPS},
};
use paceborne_words::{rsx, say};

pub const NAME: &str = "The Man on the Left";

fn so_far(tale: &Tale, k: &Known) -> Walked<NaiveDate> {
    let days = tale.from.iter_days().take_while(|d| *d <= k.today).map(|d| (d, k.facts.on(What::Steps, d)));
    walked(tale.from, days, library().walk.len())
}

/// The row that leads to the story, with what waits there.
#[component]
pub fn TaleRow() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let settings = daily.settings.read();
    let parts = library().walk.len();
    let (text, value) = match (settings.tale.as_ref(), known.as_ref()) {
        (Some(t), Some(k)) => {
            let w = so_far(t, k);
            let text = match w.open.len() {
                n if n > t.read => say!("Part {} is open", t.read + 1),
                n if n == parts => "You have read it all".to_string(),
                n => say!("{} steps to part {}", count(left(&w)), n + 1),
            };
            (text, say!("{} of {parts}", t.read))
        }
        (Some(_), None) => (String::new(), String::new()),
        (None, _) => ("A slow story that moves with the steps of your day".to_string(), String::new()),
    };
    rsx! { Row { icon: Icon::Book, title: NAME, text, value, onclick: move |()| open(app, Page::Tale) } }
}

fn left(w: &Walked<NaiveDate>) -> i64 {
    (STEPS - w.saved).max(1.0).ceil() as i64
}

#[component]
pub fn TalePage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let mut chosen = use_signal(|| None::<usize>);
    // A part that is on the screen counts as read.
    use_effect(move || {
        let Some(tale) = daily.settings.read().tale.clone() else { return };
        let Some(ready) = daily.known.read().as_ref().map(|k| so_far(&tale, k).open.len()) else { return };
        let at = chosen.read().unwrap_or(tale.read).min(ready - 1);
        if chosen.peek().is_none() {
            chosen.set(Some(at));
        }
        if tale.read <= at {
            daily.set(|s| s.tale = Some(Tale { read: at + 1, ..tale }));
        }
    });
    let Some(k) = known.as_ref() else {
        return rsx! { Head { title: NAME } Wait {} };
    };
    let parts = &library().walk;
    let Some(tale) = daily.settings.read().tale.clone() else {
        return rsx! {
            Head { title: NAME }
            section { class: "card",
                p { "January, on the island of Saint Ebb's. Somebody new comes to the house of the Buttoners, and learns to walk beside people who do not answer." }
                p { "It has {parts.len()} short parts. {count(STEPS as i64)} steps open the next one, at most one more each day. Steps beyond that count for tomorrow, and a quiet day takes nothing away." }
                p { class: "muted", "It ends on the evening on which the missions begin." }
                if k.facts.numbers(What::Steps).is_empty() {
                    p { class: "muted", "There are no steps yet. They come from the phone, a watch or another app." }
                    button { class: "button small second", onclick: move |_| open(app, Page::Sources), "Where values come from" }
                }
                button { class: "button lamp full", onclick: move |_| daily.set(|s| s.tale = Some(Tale { from: today(), read: 0 })), "Begin" }
            }
        };
    };
    let w = so_far(&tale, k);
    let ready = w.open.len();
    let at = chosen.read().unwrap_or(tale.read).min(ready - 1);
    let part = &parts[at];
    let mut on = move |to: usize| {
        chosen.set(Some(to));
        document::eval("document.querySelector('main.page')?.scrollTo(0, 0)");
    };
    rsx! {
        Head { title: NAME, sub: "Part {at + 1} of {parts.len()}" }
        div { class: "columns",
            section { class: "card",
                h2 { "{part.title}" }
                Prose { text: part.text.clone() }
                div { class: "actions",
                    if at > 0 { button { class: "button small second", onclick: move |_| on(at - 1), "Part {at}" } }
                    if at + 1 < ready {
                        button { class: "button small lamp", onclick: move |_| on(at + 1), "Part {at + 2}" }
                    } else if at + 1 < parts.len() {
                        p { class: "muted", "To be continued" }
                    } else {
                        p { class: "muted", "The end. The courier's side of that evening is the first mission, The Last of the Oil." }
                    }
                }
            }
            div {
                if ready < parts.len() {
                    section { class: "card",
                        h2 { "Part {ready + 1}" }
                        div { class: "meter", "aria-hidden": "true", i { style: "width:{(w.saved / STEPS * 100.0).min(100.0):.0}%" } }
                        if w.saved >= STEPS {
                            p { "Your steps are enough. It opens tomorrow." }
                        } else {
                            p { b { "{count(left(&w))}" } " more steps open it" if w.open.last() == Some(&k.today) && ready > 1 { ", from tomorrow on" } "." }
                        }
                        p { class: "fine", "You set out {day_inside(tale.from)}." }
                    }
                }
                if ready > 1 {
                    section {
                        div { class: "section-head sub", h2 { "Open parts" } }
                        div { class: "rows",
                            for i in (0..ready).rev() {
                                Row { key: "{i}", title: "{i + 1}. {parts[i].title}", text: day_inside(w.open[i]), value: if i == at { "Here" } else { "" }, onclick: move |()| on(i) }
                            }
                        }
                    }
                }
            }
        }
    }
}
