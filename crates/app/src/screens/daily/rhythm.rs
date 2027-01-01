// SPDX-License-Identifier: Apache-2.0
//! The heart traces that a watch took, and what it said about the rhythm on its own.

use super::data::{clock, Daily};
use crate::{
    model::{day_name, local, App, Screen},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head},
    },
};
use chrono::Timelike as _;
use dioxus::prelude::*;
use paceborne_diary::rhythm::{Notice, Title, Trace, BOX, CARE};
use paceborne_words::rsx;

pub const NAME: &str = "Heart traces and notices";

/// So many seconds stand on one line.
const LINE: f64 = 5.0;

fn when(ms: i64, offset_min: i32) -> String {
    let at = local(ms, offset_min);
    format!("{}, {}", day_name(at.date_naive()), clock(f64::from(at.hour() * 60 + at.minute())))
}

#[component]
pub fn RhythmPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let lists = use_memo(move || {
        // Deleting shows a note with a way back, and going back takes it away.
        let _ = app.toast.read();
        let store = app.store();
        let store = store.borrow();
        let mut titles = store.kept::<Title>().unwrap_or_default();
        titles.sort_by_key(|t| -t.at_ms);
        let mut notices = store.kept::<Notice>().unwrap_or_default();
        notices.sort_by_key(|n| -n.at_ms);
        (titles, notices)
    });
    let mut picked = use_signal(|| None::<String>);
    let trace = use_memo(move || {
        let lists = lists.read();
        let picked = picked.read();
        let id =
            picked.as_ref().filter(|id| lists.0.iter().any(|t| t.id == **id)).or(lists.0.first().map(|t| &t.id))?;
        app.store().borrow().kept_one::<Trace>(id).ok().flatten()
    });
    let lists = lists.read();
    let (titles, notices) = &*lists;
    let trace = trace.read();
    let open = trace.as_ref().map(|t| t.id.clone());
    let mut all = use_signal(|| false);
    let few = if *all.read() { usize::MAX } else { 10 };
    rsx! {
        Head { title: NAME }
        if titles.is_empty() && notices.is_empty() {
            section { class: "card",
                Empty { icon: Icon::Pulse, title: "Nothing yet", text: "A phone cannot take a heart trace. If your watch can, bring in the export of Apple Health: its traces and its notices about your rhythm come along." }
                button { class: "button second", onclick: move |_| app.open(Screen::Data), "Bring in a file" }
            }
        } else {
            if let Some(t) = trace.as_ref() {
                Drawn { key: "{t.id}", trace: t.clone() }
            }
            div { class: "columns",
                if !titles.is_empty() {
                    section { class: "card",
                        h2 { "Heart traces" }
                        div { class: "rows",
                            for t in titles.iter().take(few) {
                                button { key: "{t.id}", class: "row", "aria-pressed": "{open.as_ref() == Some(&t.id)}",
                                    onclick: { let id = t.id.clone(); move |_| {
                                        picked.set(Some(id.clone()));
                                        document::eval("document.querySelector('main.page')?.scrollTo({ top: 0, behavior: 'smooth' })");
                                    } },
                                    span { class: "row-text", b { if t.class.is_empty() { "Heart trace" } else { "{t.class}" } } span { "{when(t.at_ms, t.offset_min)}" } }
                                    if open.as_ref() == Some(&t.id) { Glyph { icon: Icon::Check, size: 18 } } else { Glyph { icon: Icon::Next, size: 18 } }
                                }
                            }
                        }
                        if titles.len() > few { button { class: "button second small", onclick: move |_| all.set(true), "Show all {titles.len()}" } }
                    }
                }
                section { class: "card",
                    h2 { "Notices of the watch" }
                    if notices.is_empty() {
                        p { class: "muted", "None came in. That does not say that the rhythm was always regular." }
                    }
                    div { class: "rows",
                        for n in notices.iter().take(30) {
                            div { key: "{n.id}", class: "row",
                                span { class: "row-text", b { "{n.title()}" } span { "{when(n.at_ms, n.offset_min)}, from {n.origin}" } }
                                button { class: "icon-button", "aria-label": "Delete the notice of {when(n.at_ms, n.offset_min)}",
                                    onclick: { let id = n.id.clone(); move |_| daily.unkeep::<Notice>(&id, "Notice") },
                                    Glyph { icon: Icon::Trash, size: 20 }
                                }
                            }
                        }
                    }
                }
            }
        }
        section { class: "card", p { class: "fine", "{CARE}" } }
    }
}

#[component]
fn Drawn(trace: Trace) -> Element {
    let daily = use_context::<Daily>();
    let paper = trace.paper(LINE);
    let (w, h) = (paper.width, paper.height);
    let across = (1..(h / BOX) as i32).map(|i| format!("M0 {}H{w}", f64::from(i) * BOX));
    let down = (1..(w / BOX) as i32).map(|i| format!("M{} 0V{h}", f64::from(i) * BOX));
    let grid: String = across.chain(down).collect();
    let seconds = trace.seconds().round();
    let id = trace.id.clone();
    rsx! {
        section { class: "card",
            div { class: "ecg-head",
                h2 { if trace.class.is_empty() { "Heart trace" } else { "{trace.class}" } }
                button { class: "icon-button", "aria-label": "Delete this heart trace", onclick: move |_| daily.unkeep::<Trace>(&id, "Heart trace"),
                    Glyph { icon: Icon::Trash, size: 20 }
                }
            }
            p { class: "muted", "{when(trace.at_ms, trace.offset_min)}" if !trace.device.is_empty() { ", {trace.device}" } }
            div { class: "ecg", role: "img", "aria-label": "Heart trace of {seconds} seconds",
                for (n, path) in paper.pieces.iter().enumerate() {
                    svg { key: "{n}", view_box: "0 0 {w} {h}",
                        path { class: "ecg-grid", d: "{grid}" }
                        path { class: "ecg-line", d: "{path}" }
                    }
                }
            }
            p { class: "fine", "Each line is 5 seconds. One box is 0.2 seconds wide and 0.5 millivolts high. The words above are those of the watch." }
        }
    }
}
