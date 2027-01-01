// SPDX-License-Identifier: Apache-2.0
//! The look back at a week, a month or a year.

use super::{badges::Medal, row_text, WEEK};
use crate::{
    model::{App, Screen},
    screens::{
        daily::{data::Daily, parts::Wait},
        picture::{frame, paint, SHAPES},
    },
    system,
    ui::{
        icons::{sport as sport_icon, Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Sheet, Switch},
    },
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::{Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_core::units::duration;
use paceborne_drive::{
    goals::Every,
    recap::{bars, figures, first_look, recap, title},
    What,
};
use paceborne_report::card::{Card, Ground, Shape, Value};
use paceborne_train::totals::Period;
use paceborne_words::{meant, rsx, say, Dated};

const PERIODS: [Period; 3] = [Period::Week, Period::Month, Period::Year];
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[component]
pub fn RecapPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let known = daily.known.read();
    let units = app.profile.read().units;
    let mut which = use_signal(|| 0usize);
    let mut chosen = use_signal(|| None::<NaiveDate>);
    let mut picture = use_signal(|| false);
    let period = PERIODS[*which.read()];
    let Some(k) = known.as_ref() else {
        return rsx! { Head { title: "Look back" } Wait {} };
    };
    let day = chosen.read().unwrap_or_else(|| first_look(&k.facts, period, WEEK, k.today, units));
    let start = period.start(day, WEEK);
    let r = recap(&k.facts, period, start, WEEK, k.today, units);
    let title = title(period, start);
    let last = period.next(start) > k.today;
    let most = r.as_ref().map_or(1, |r| r.weekdays.iter().copied().max().unwrap_or(1).max(1));
    let time = r.as_ref().map_or(1.0, |r| r.sports.first().map_or(1.0, |s| s.1.max(1.0)));
    rsx! {
        Head { title: "Look back" }
        Segments { label: "Time", options: ["Week", "Month", "Year"].map(String::from).to_vec(), chosen: *which.read(), onchange: move |i| { which.set(i); chosen.set(None); } }
        div { class: "day-pick",
            button { class: "icon-button", "aria-label": meant("Before (one back)"), onclick: move |_| chosen.set(Some(start - Days::new(1))), Glyph { icon: Icon::Back, size: 20 } }
            h2 { "aria-live": "polite", "{title}" }
            button { class: "icon-button", "aria-label": meant("After (one on)"), disabled: last, onclick: move |_| chosen.set(Some(period.next(start))), Glyph { icon: Icon::Next, size: 20 } }
        }
        if let Some(r) = r {
            section { class: "card",
                if r.open { p { class: "over", "Not over yet, so it is held against as many days of the time before" } }
                p { class: "lead", "{r.summary}" }
                if r.streak > 1 { p { class: "muted", "Active {row_text(r.streak, Every::Week)}." } }
                button { class: "button", onclick: move |_| picture.set(true), Glyph { icon: Icon::Share, size: 20 } "As a picture" }
            }
            if picture() {
                PictureSheet {
                    title: match period { Period::Year => say!("My year {}", r.title), Period::Month => say!("My {}", r.title), Period::Week => r.title.clone() },
                    values: figures(&r, units),
                    bars: bars(&k.facts, &r, period),
                    onclose: move |()| picture.set(false),
                }
            }
            div { class: "columns",
                section { class: "card",
                    h2 { "In numbers" }
                    ul { class: "plain-list",
                        for l in r.lines.iter() {
                            li { key: "{l.what.name()}", b { "{l.what.name()}" } p { "{l.text}" }
                                if let Some((d, v)) = l.best.filter(|b| r.lines.len() > 1 && !(l.what.is_counted() && b.1 <= 1.0)) { p { class: "fine", "Best: {l.what.text(v, units)}, {d.said(\"%A, %-d %B\")}" } }
                            }
                        }
                    }
                }
                div {
                    if !r.sports.is_empty() {
                        section { class: "card",
                            h2 { "Activities" }
                            ul { class: "plain-list",
                                for (sport, minutes, n) in r.sports.iter() {
                                    li { key: "{sport:?}",
                                        div { class: "between", b { class: "with-icon", Glyph { icon: sport_icon(*sport), size: 20 } "{sport.name()}" } span { if n.to_string() == "1" { "once" } else { "{n} times" } ", {duration(minutes * 60.0)}" } }
                                        div { class: "meter", "aria-hidden": "true", i { style: "width:{minutes / time * 100.0:.0}%" } }
                                    }
                                }
                            }
                            div { class: "week-bars", role: "img", "aria-label": "Activities by day of the week",
                                for (i, n) in r.weekdays.iter().enumerate() { div { key: "{i}", b { if *n > 0 { "{n}" } } i { style: "height:{*n as f64 / most as f64 * 100.0:.0}%" } span { "{DAYS[i]}" } } }
                            }
                        }
                    }
                    if let Some(id) = r.longest.clone() {
                        div { class: "rows", Row { icon: Icon::Clock, title: "The longest one", text: app.activity(&id).map(|a| a.name).filter(|n| !n.is_empty()).unwrap_or("Open the activity".into()), onclick: move |()| app.open(Screen::Activity(id.clone())) } }
                    }
                    if !r.badges.is_empty() {
                        section { class: "card", h2 { "New badges" } div { class: "medals", for b in r.badges.iter() { Medal { key: "{b.key}{b.level}", badge: b.clone(), units } } } }
                    }
                }
            }
        } else {
            section { class: "card", Empty { icon: Icon::Clock, title: "Nothing is known about this time", text: if last { "Go to an earlier one, or bring in data from your tracker." } else { "Go to a later one, or bring in older data from your tracker." } } }
        }
    }
}

/// Values about the body are left out until they are asked for.
fn is_plain(what: What) -> bool {
    matches!(what, What::Activities | What::Meters | What::Minutes | What::Ascent | What::Steps | What::Missions)
}

/// The time as a picture to send to others.
#[component]
fn PictureSheet(
    title: String,
    values: Vec<(What, String, String, String)>,
    bars: Vec<(String, f64)>,
    onclose: EventHandler<()>,
) -> Element {
    let app = use_context::<App>();
    let mut light = use_signal(|| false);
    let mut shape = use_signal(Shape::default);
    let mut on = use_signal(|| values.iter().map(|v| v.0).filter(|w| is_plain(*w)).collect::<Vec<_>>());
    let busy = use_signal(|| false);
    let picked = values.iter().filter(|v| on.read().contains(&v.0));
    let card = Card {
        title: title.clone(),
        values: picked.map(|v| Value { name: v.1.clone(), text: v.2.clone(), unit: v.3.clone() }).collect(),
        bars,
        bars_name: "Time of activities".into(),
        ground: if light() { Ground::Light } else { Ground::Dark },
        shape: shape(),
        ..Card::default()
    };
    let drawing = format!("data:image/svg+xml;base64,{}", STANDARD.encode(card.svg()));
    let size = card.shape.size();
    let name = format!("paceborne-{}", title.to_lowercase().replace(' ', "-"));
    let full = on.read().len() >= 6;
    rsx! {
        Sheet { title: "As a picture", onclose,
            div { class: "{frame(shape())}", img { src: "{drawing}", alt: "{title}" } }
            Segments { label: "Background", options: vec!["Dark".into(), meant("Light (colours)").into()], chosen: usize::from(light()), onchange: move |i| light.set(i == 1) }
            Segments { label: "Size", options: SHAPES.map(|s| s.1.into()).to_vec(), chosen: SHAPES.iter().position(|s| s.0 == shape()).unwrap_or(0), onchange: move |i: usize| shape.set(SHAPES[i].0) }
            p { class: "muted", "Up to six values fit on it." }
            div { class: "rows",
                for (what, name, number, unit) in values.clone() {
                    Switch { key: "{name}", title: name, text: format!("{number} {unit}"), on: on.read().contains(&what), onchange: move |now: bool| {
                        if !now { on.with_mut(|o| o.retain(|w| *w != what)) } else if full { app.say("Take another one off first.") } else { on.with_mut(|o| o.push(what)) }
                    } }
                }
            }
            button { class: "button full", disabled: busy(), onclick: move |_| paint(app, drawing.clone(), None, size, name.clone(), busy), if busy() { "One moment\u{2026}" } else if system::IS_PHONE { "Send the picture" } else { "Save the picture" } }
        }
    }
}
