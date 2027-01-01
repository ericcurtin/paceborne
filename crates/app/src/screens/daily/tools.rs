// SPDX-License-Identifier: Apache-2.0
//! Small tools: a stopwatch, a countdown, a timer for washing hands, a fasting timer and the
//! questions for a doctor. What runs goes on when the page is left.

use super::{
    data::{clock_of, day_inside, now, Daily},
    open,
    parts::Field,
    voice, Page,
};
use crate::{
    model::{day_name, today, App},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row},
    },
};
use chrono::{Days, Timelike as _};
use dioxus::prelude::*;
use paceborne_diary::{pressure, Item};
use paceborne_words::{rsx, say};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, collections::BTreeSet, time::Duration};

/// What runs, kept so that it survives the end of the app.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tools {
    /// The start of the stopwatch, and what it had counted before the last break.
    pub watch: Option<i64>,
    pub counted_ms: i64,
    pub laps_ms: Vec<i64>,
    /// When the countdown ends.
    pub ends_ms: Option<i64>,
    pub fast: Option<i64>,
    /// Start and end, newest last.
    pub fasts: Vec<(i64, i64)>,
    pub questions: Vec<Question>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub text: String,
    pub asked: bool,
}

/// Public advice is to scrub for at least 20 seconds.
const WASH_S: i64 = 20;
const HOUR: i64 = 3_600_000;

/// Rings when the countdown ends, whatever page is open. Called once by the frame of the app.
pub fn follow(app: App, daily: Daily) {
    let ends = use_memo(move || daily.settings.read().tools.ends_ms);
    use_effect(move || {
        let Some(end) = ends() else { return };
        spawn(async move {
            loop {
                let left = end - now().0;
                if daily.settings.peek().tools.ends_ms != Some(end) {
                    return;
                }
                if left <= 0 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(left.min(1000) as u64)).await;
            }
            daily.set(|s| s.tools.ends_ms = None);
            // An old one from before the app was closed ends without a noise.
            if now().0 - end < 60_000 {
                voice::bell();
                app.say("Time is up");
            }
        });
    });
}

/// Draws again while something runs.
fn use_beat(every_ms: u64) -> i64 {
    let mut at = use_signal(|| now().0);
    let _ = use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_millis(every_ms)).await;
            at.set(now().0);
        }
    });
    at().max(0)
}

/// `1:02:03`, or `2:03` below an hour.
fn long(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[component]
pub fn ToolsPage() -> Element {
    let app = use_context::<App>();
    let fast = use_context::<Daily>().settings.read().tools.fast.is_some();
    rsx! {
        Head { title: "Tools" }
        Stopwatch {}
        Countdown {}
        div { class: "rows",
            Row { icon: Icon::Food, tone: "lamp", title: "Fasting timer", text: if fast { "It runs" } else { "Counts the hours since you last ate" }, onclick: move |()| open(app, Page::Fast) }
            Row { icon: Icon::Edit, title: "Questions for a doctor", text: "A list for the next visit", onclick: move |()| open(app, Page::Questions) }
        }
    }
}

#[component]
fn Stopwatch() -> Element {
    let daily = use_context::<Daily>();
    let at = use_beat(200);
    let t = daily.settings.read().tools.clone();
    let spent = t.counted_ms + t.watch.map_or(0, |s| (at - s).max(0));
    let tenth = spent / 100 % 10;
    let runs = t.watch.is_some();
    let lap = |i: usize| t.laps_ms[i] - i.checked_sub(1).map_or(0, |b| t.laps_ms[b]);
    let measure = move || {
        let s = daily.settings.peek();
        s.tools.counted_ms + s.tools.watch.map_or(0, |s| (now().0 - s).max(0))
    };
    rsx! {
        section { class: "card",
            h2 { "Stopwatch" }
            p { class: "tool-time", role: "timer", "{long(spent)}" small { ".{tenth}" } }
            div { class: "two-buttons",
                if runs {
                    button { class: "button", onclick: move |_| { let ms = measure(); daily.set(|s| s.tools.laps_ms.push(ms)) }, "Lap" }
                    button { class: "button lamp", onclick: move |_| { let ms = measure(); daily.set(|s| { s.tools.counted_ms = ms; s.tools.watch = None; }) }, "Stop" }
                } else {
                    button { class: "button", disabled: spent == 0, onclick: move |_| daily.set(|s| { s.tools.counted_ms = 0; s.tools.laps_ms.clear(); }), "Back to zero" }
                    button { class: "button lamp", onclick: move |_| daily.set(|s| s.tools.watch = Some(now().0)), if spent > 0 { "Go on" } else { "Start" } }
                }
            }
            if !t.laps_ms.is_empty() {
                table { class: "plain-table",
                    thead { tr { th { scope: "col", "Lap" } th { scope: "col", "Time" } th { scope: "col", "In all" } } }
                    tbody {
                        for (i, ms) in t.laps_ms.iter().enumerate().rev() {
                            tr { key: "{i}", td { "{i + 1}" } td { "{long(lap(i))}" } td { "{long(*ms)}" } }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Countdown() -> Element {
    let daily = use_context::<Daily>();
    let at = use_beat(250);
    let minutes = use_signal(|| "5".to_string());
    let left = daily.settings.read().tools.ends_ms.map(|e| e - at).filter(|l| *l > 0);
    let begin = move |ms: i64| daily.set(|s| s.tools.ends_ms = Some(now().0 + ms));
    let typed = super::data::number(&minutes.read()).filter(|m| (0.05..=1440.0).contains(m));
    rsx! {
        section { class: "card",
            h2 { "Countdown" }
            if let Some(left) = left {
                p { class: "tool-time", role: "timer", "{long(left + 999)}" }
                button { class: "button full", onclick: move |_| daily.set(|s| s.tools.ends_ms = None), "Stop" }
            } else {
                div { class: "words", role: "group", "aria-label": "Start a countdown",
                    button { class: "chip", onclick: move |_| begin(WASH_S * 1000), "Wash hands, {WASH_S} s" }
                    for m in [1, 3, 10, 20] { button { key: "{m}", class: "chip", onclick: move |_| begin(m * 60_000), "{m} min" } }
                }
                div { class: "field-row",
                    Field { label: "Other time", unit: "min", number: true, value: minutes }
                    button { class: "button lamp", disabled: typed.is_none(), onclick: move |_| if let Some(m) = typed { begin((m * 60_000.0) as i64); }, "Start" }
                }
                p { class: "fine", "A bell rings while the app is open." }
            }
        }
    }
}

#[component]
pub fn FastPage() -> Element {
    let daily = use_context::<Daily>();
    let at = use_beat(1000);
    let t = daily.settings.read().tools.clone();
    let at_place = |ms: i64| crate::model::local(ms, crate::system::offset_min());
    let day_of = |ms: i64| day_name(at_place(ms).date_naive());
    let hm = |ms: i64| super::data::clock(f64::from(at_place(ms).hour() * 60 + at_place(ms).minute()));
    // The last meal of the diary is a better start than the press of a button.
    let meal = daily
        .diary
        .read()
        .entries
        .iter()
        .rev()
        .find(|e| matches!(e.item, Item::Meal(_)) && e.at_ms <= at)
        .map(|e| (e.at_ms, clock_of(e)));
    rsx! {
        Head { title: "Fasting timer" }
        section { class: "card",
            if let Some(start) = t.fast {
                h2 { "Since {day_inside(at_place(start).date_naive())}, {hm(start)}" }
                p { class: "tool-time", role: "timer", "{long(at - start)}" }
                if at - start > 24 * HOUR { p { class: "warn-text", role: "status", "This is longer than a day. Please eat something, or do it only with the advice of a doctor." } }
                button { class: "button lamp full", onclick: move |_| daily.set(|s| {
                    if let Some(start) = s.tools.fast.take() {
                        let end = now().0;
                        if end - start >= 60_000 { s.tools.fasts.push((start, end)); }
                        let over = s.tools.fasts.len().saturating_sub(60);
                        s.tools.fasts.drain(..over);
                    }
                }), "I am eating" }
            } else {
                h2 { "Not running" }
                p { class: "muted", "It counts the time without food. It sets no target and gives no points." }
                button { class: "button lamp full", onclick: move |_| daily.set(|s| s.tools.fast = Some(now().0)), "Start now" }
                if let Some((ms, clock)) = meal.filter(|m| at - m.0 < 24 * HOUR) {
                    button { class: "button full", onclick: move |_| daily.set(|s| s.tools.fast = Some(ms)), "Start at your last meal, {clock}" }
                }
            }
        }
        div { class: "card aside",
            Glyph { icon: Icon::Info, size: 20 }
            p { "Fasting is not for everybody. Do not do it when you are under 18, pregnant or breastfeeding, underweight, or have or had an eating disorder. With diabetes or with medicines ask a doctor first. Stop when you feel dizzy or ill, and drink enough water." }
        }
        if !t.fasts.is_empty() {
            section {
                div { class: "section-head sub", h2 { "Before" } }
                table { class: "plain-table card",
                    thead { tr { th { scope: "col", "Day" } th { scope: "col", "From" } th { scope: "col", "Hours" } } }
                    tbody { for (a, b) in t.fasts.iter().rev().take(14) { tr { key: "{a}", td { "{day_of(*a)}" } td { "{hm(*a)}" } td { "{long(b - a)}" } } } }
                }
                button { class: "text-button", onclick: move |_| daily.set(|s| s.tools.fasts.clear()), "Delete this list" }
            }
        }
    }
}

/// Plain facts from the diary that may be worth a question. They judge nothing.
fn ideas(daily: Daily) -> Vec<String> {
    let diary = daily.diary.read();
    let from = today() - Days::new(30);
    let mut out = Vec::new();
    let mut felt: BTreeMap<&str, BTreeSet<chrono::NaiveDate>> = BTreeMap::new();
    let (mut skipped, mut doses) = (0, 0);
    for e in diary.entries.iter().filter(|e| e.day() >= from) {
        match &e.item {
            Item::Symptom(s) => {
                felt.entry(&s.name).or_default().insert(e.day());
            }
            Item::Dose(d) => {
                doses += 1;
                skipped += u32::from(!d.taken);
            }
            _ => {}
        }
    }
    let mut felt: Vec<_> = felt.into_iter().filter(|(_, days)| days.len() >= 2).collect();
    felt.sort_by_key(|(_, days)| std::cmp::Reverse(days.len()));
    out.extend(felt.iter().take(3).map(|(name, days)| {
        say!("I wrote down “{name}” on {} of the last 30 days. What can be the reason?", days.len())
    }));
    if let Some(w) = pressure::week(&diary.entries, today()) {
        out.push(say!(
            "My blood pressure of the last week was {:.0}/{:.0} mmHg on average. Is that fine for me?",
            w.upper,
            w.lower
        ));
    }
    if skipped >= 3 {
        out.push(say!("I skipped {skipped} of {doses} doses of my medicines in the last 30 days. What should I do when I miss one?"));
    }
    if diary.medicines.len() >= 2 {
        out.push(say!("I take {} medicines. Do they still fit together?", diary.medicines.len()));
    }
    out
}

#[component]
pub fn QuestionsPage() -> Element {
    let daily = use_context::<Daily>();
    let app = use_context::<App>();
    let mut text = use_signal(String::new);
    let list = daily.settings.read().tools.questions.clone();
    let ideas: Vec<String> = ideas(daily).into_iter().filter(|i| list.iter().all(|q| q.text != *i)).collect();
    let add = move |new: String| daily.set(|s| s.tools.questions.push(Question { text: new, asked: false }));
    rsx! {
        Head { title: "Questions for a doctor" }
        section { class: "card",
            Field { label: "Your question", value: text }
            button { class: "button lamp full", disabled: text.read().trim().is_empty(), onclick: move |_| { add(text.peek().trim().to_string()); text.set(String::new()); }, "Add" }
        }
        if list.is_empty() {
            Empty { icon: Icon::Edit, title: "No question yet", text: "Write down what you want to ask, so that nothing is forgotten in the visit." }
        } else {
            div { class: "rows",
                for (i, q) in list.iter().enumerate() {
                    div { key: "{i}{q.text}", class: "row question",
                        button { class: "icon-button", role: "checkbox", "aria-checked": "{q.asked}", "aria-label": "Asked: {q.text}", onclick: move |_| daily.set(|s| if let Some(q) = s.tools.questions.get_mut(i) { q.asked = !q.asked }),
                            span { class: if q.asked { "tick on" } else { "tick" }, if q.asked { Glyph { icon: Icon::Check, size: 18 } } }
                        }
                        p { class: if q.asked { "muted" }, "{q.text}" }
                        button { class: "icon-button", "aria-label": "Delete: {q.text}", onclick: move |_| daily.set(|s| if i < s.tools.questions.len() { s.tools.questions.remove(i); }), Glyph { icon: Icon::Trash, size: 20 } }
                    }
                }
            }
        }
        if !ideas.is_empty() {
            section {
                div { class: "section-head sub", h2 { "From your diary" } }
                div { class: "rows", for idea in ideas { Row { key: "{idea}", icon: Icon::Plus, title: idea.clone(), onclick: move |()| add(idea.clone()) } } }
                p { class: "fine", "These are facts from your own entries, not a judgement." }
            }
        }
        button { class: "text-button why", onclick: move |_| open(app, Page::Report), Glyph { icon: Icon::Book, size: 18 } "Print a report for the visit" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_times_are_readable() {
        assert_eq!(long(0), "0:00");
        assert_eq!(long(62_900), "1:02");
        assert_eq!(long(3_723_000), "1:02:03");
        assert_eq!(long(-5), "0:00");
    }

    #[test]
    fn old_settings_have_no_tools_yet() {
        let s: super::super::settings::Settings = serde_json::from_str("{\"voice\":false}").unwrap();
        assert_eq!(s.tools, Tools::default());
    }
}
