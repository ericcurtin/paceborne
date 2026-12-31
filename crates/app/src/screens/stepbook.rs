// SPDX-License-Identifier: Apache-2.0
//! The story for days without a run: it goes on with every step.
use super::{daily::Daily, story::rich};
use crate::{
    model::{App, Screen},
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Row},
    },
};
use dioxus::prelude::*;
use paceborne_core::units::count;
use paceborne_health::Kind;
use paceborne_store::Walk;
use paceborne_story::library::library;

/// How many pages are open, and the steps so far. Nothing when the story was not begun.
fn open_pages(app: App, daily: Daily) -> Option<(usize, f64)> {
    let walk = app.story.read().walk?;
    let known = daily.known.read();
    let steps = known.as_ref().map_or(0.0, |k| walk.steps(&k.numbers(Kind::Steps)));
    Some((library().pages_after(steps).max(walk.pages), steps))
}

#[component]
pub fn StepRow() -> Element {
    let app = use_context::<App>();
    let open = open_pages(app, use_context::<Daily>());
    let seen = app.story.read().walk.map_or(0, |w| w.pages);
    let text = match open {
        Some((n, _)) if n > seen => "A new page is open",
        _ => "A slow story for every day. It goes on with your steps.",
    };
    let value = open.map(|(n, _)| format!("{n} of {}", library().walk.len())).unwrap_or_default();
    rsx! { Row { icon: Icon::Steps, title: "The Step Book", text, value, onclick: move |()| app.open(Screen::StepBook) } }
}

#[component]
pub fn StepBook() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let all = &library().walk;
    // What was open is kept, so that a page does not close again.
    use_effect(move || {
        let Some((open, _)) = open_pages(app, daily) else { return };
        let known = daily.known.read();
        let (Some(k), Some(old)) = (known.as_ref(), app.story.peek().walk) else { return };
        let mut walk = Walk { pages: open, ..old };
        walk.draw_in(k.today, &k.numbers(Kind::Steps));
        if walk != old {
            app.set_story(|s| s.walk = Some(walk));
        }
    });
    let begin = move |_| {
        if let Some(k) = daily.known.peek().as_ref() {
            app.set_story(|s| s.walk = Some(Walk::new(k.today, &k.numbers(Kind::Steps))));
        }
    };
    let known = daily.known.read();
    let counted = known.as_ref().is_some_and(|k| !k.numbers(Kind::Steps).is_empty());
    let Some((open, steps)) = open_pages(app, daily) else {
        return rsx! {
            Head { title: "The Step Book", sub: "A story for every day" }
            section { class: "card",
                p { "After the first winter, a teacher sets out to count the coast in steps, with a pencil and a pocket full of beans." }
                p { class: "muted", "The first page is open at once. The others open with the steps you take from today on, at the shop, at work and on a run. There is no goal for a day, and nothing is lost on a day of rest." }
                button { class: "button lamp", disabled: known.is_none(), onclick: begin, Glyph { icon: Icon::Steps, size: 20 } "Begin" }
            }
            if !counted { NoSteps {} }
        };
    };
    let last = all[..open].last();
    let next = all.get(open);
    rsx! {
        Head { title: "The Step Book", sub: format!("{open} of {} pages", all.len()) }
        if let Some(next) = next {
            section { class: "card",
                {
                    let from = f64::from(last.map_or(0, |s| s.at));
                    let part = ((steps - from) / (f64::from(next.at) - from).max(1.0)).clamp(0.0, 1.0);
                    let left = (f64::from(next.at) - steps).max(1.0).ceil() as i64;
                    rsx! {
                        p { class: "big mid", "{count(left)}" small { " steps to the next page" } }
                        div { class: "meter", i { style: "width:{part * 100.0:.0}%" } }
                    }
                }
                p { class: "muted", "{count(steps as i64)} steps since you began." }
            }
        }
        if !counted { NoSteps {} }
        if let Some(page) = last {
            details { class: "card", open: true,
                summary { b { "{page.page.title}" } }
                div { class: "prose", for (i, part) in page.page.text.split("\n\n").enumerate() { p { key: "{i}", {rich(part)} } } }
            }
        }
        if open > 1 {
            h2 { "The pages before" }
            for s in all[..open - 1].iter().rev() {
                details { key: "{s.page.id}", class: "card",
                    summary { b { "{s.page.title}" } }
                    div { class: "prose", for (i, part) in s.page.text.split("\n\n").enumerate() { p { key: "{i}", {rich(part)} } } }
                }
            }
        }
        if next.is_none() {
            p { class: "muted", "That was the last page. {count(steps as i64)} steps since you began." }
            button { class: "text-button", onclick: begin, "Begin again" }
        }
    }
}

#[component]
fn NoSteps() -> Element {
    let app = use_context::<App>();
    rsx! {
        div { class: "rows",
            Row { icon: Icon::Link, title: "No steps are known yet", text: "They come from this phone, from a tracker or from Health Connect.", onclick: move |()| app.open(Screen::Connect) }
        }
    }
}
