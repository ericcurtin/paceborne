// SPDX-License-Identifier: Apache-2.0
//! The nights: length, stages, score, need, rhythm and bedtime.

use super::{
    bedside,
    data::{clock, number, Daily},
    night::{HeartNight, OxygenNight, SleepSheet, StageAge, StageCompare, OWN},
    open,
    parts::{dots, DayPick, FigureTile, MissingList, PartList, ScoreHead, Trend, Wait, Why},
    scores::hours_text,
    Page,
};
use crate::{
    model::{local, today, App, Screen},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Stat},
    },
};
use chrono::{Datelike as _, Local, Timelike as _, Weekday};
use dioxus::prelude::*;
use paceborne_health::{
    sleep::{
        month::{months, Month},
        need, phone,
        regular::index_word,
        Night as PastNight, Target,
    },
    Numbers, Sleep, StageKind,
};
use paceborne_words::{rsx, say, Dated};

/// Before five in the morning most people are still to sleep, or asleep.
pub fn night_runs() -> bool {
    Local::now().hour() < 5
}

/// The day on which a sleep that is left out ended.
pub fn ended(ms: i64) -> chrono::NaiveDate {
    local(ms, crate::system::offset_min()).date_naive()
}

#[component]
pub fn SleepPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let mut writing = use_signal(|| None::<Option<Sleep>>);
    let known = daily.known.read();
    let Some(k) = known.as_ref() else { return rsx! { Head { title: "Sleep" } Wait {} } };
    let sheet =
        rsx! { if let Some(old) = writing.read().clone() { SleepSheet { old, onclose: move |()| writing.set(None) } } };
    let write = rsx! { button { class: "icon-button", "aria-label": "Write down a sleep", onclick: move |_| writing.set(Some(None)), Glyph { icon: Icon::Plus } } };
    if k.nights.is_empty() && k.naps.is_empty() {
        return rsx! {
            Head { title: "Sleep", {write} }
            DayPick { day: daily.day }
            section { class: "card",
                Empty { icon: Icon::Moon, title: "No nights yet", text: "A tracker that you wear in bed sends them. This phone can also guess when you slept, or you write it down.",
                    if crate::system::IS_PHONE { button { class: "button lamp", onclick: move |_| app.open(Screen::Connect), "Connect a tracker" } }
                    button { class: "button second", onclick: move |_| open(app, Page::Bedside), "Use this phone beside the bed" }
                    button { class: "button second", onclick: move |_| writing.set(Some(None)), "Write it down" }
                }
            }
            {sheet}
        };
    }
    let night = k.night(day).cloned();
    let score = k.sleep_scores.get(&day).cloned();
    let asleep: Numbers = k.nights.iter().map(|n| (n.day, n.asleep())).collect();
    let left_out = daily.settings.read().no_sleep.iter().any(|(_, end)| ended(*end) == day);
    let naps: Vec<Sleep> =
        k.naps.iter().filter(|n| local(n.end_ms, n.offset_min).date_naive() == day).cloned().collect();
    let latest = k.nights.last().map(|n| n.day);
    rsx! {
        Head { title: "Sleep", {write} }
        DayPick { day: daily.day }
        div { class: "columns",
            div {
                section { class: "card",
                    if let Some(n) = night.clone() {
                        if let Some(score) = score.clone() { ScoreHead { score, tone: "sleep", sub: say!("{} asleep", hours_text(n.asleep())) } }
                        Night { sleep: n.sleep.clone() }
                        dl { class: "stats",
                            Stat { name: "In bed", value: hours_text(n.in_bed()) }
                            if let Some(e) = n.efficiency() { Stat { name: "Of it asleep", value: "{e * 100.0:.0} %" } }
                            if let Some(l) = n.latency() { Stat { name: "Until asleep", value: hours_text(l) } }
                            if let Some(a) = n.awake_after() { Stat { name: "Awake later", value: hours_text(a) } }
                            if let Some(w) = n.wakings() { Stat { name: "Times awake", value: "{w}" } }
                        }
                        p { class: "fine", if n.sleep.origin == OWN { "You wrote these times down." } else if n.sleep.source == phone::SOURCE { "An estimate from how much this phone was moved. It cannot tell stages, and lying awake and still looks like sleep." } else { "From {crate::system::origin_name(&n.sleep.origin)}." } if n.sleep.has_stages() { " Trackers guess the stages from movement and pulse. The total time is fairly reliable, single stages are not." } }
                        button { class: "text-button why", onclick: { let s = n.sleep.clone(); move |_| writing.set(Some(Some(s.clone()))) }, Glyph { icon: Icon::Edit, size: 18 } "Change this night" }
                    } else if left_out {
                        Empty { icon: Icon::Moon, title: "You did not sleep then", text: "So you said, and the night of the tracker does not count.",
                            button { class: "button second small", onclick: move |_| daily.sleep_again(day), "Count it again" }
                            button { class: "button second small", onclick: move |_| writing.set(Some(None)), "Write other times" }
                        }
                    } else {
                        Empty { icon: Icon::Moon, title: "Nothing recorded for this night", text: if day == today() && night_runs() { "The night is not over yet." } else if day == today() { "It arrives when your tracker has passed it on, often a while after you get up." } else { "The tracker was not worn, or its app did not pass the night on." },
                            button { class: "button second small", onclick: move |_| writing.set(Some(None)), "Write it down" }
                            if let Some(latest) = latest.filter(|l| *l != day) {
                                button { class: "button second small", onclick: move |_| { let mut day = daily.day; day.set(latest) }, "Show the last night" }
                            }
                        }
                    }
                    for nap in naps {
                        div { key: "{nap.start_ms}", class: "nap",
                            p { "A nap of {hours_text(nap.asleep())} at " {local(nap.start_ms, nap.offset_min).format("%H:%M").to_string()} }
                            button { class: "icon-button", "aria-label": "Change this nap", onclick: { let s = nap.clone(); move |_| writing.set(Some(Some(s.clone()))) }, Glyph { icon: Icon::Edit, size: 20 } }
                        }
                    }
                }
                if let Some(n) = night.clone() { HeartNight { sleep: n.sleep.clone() } OxygenNight { sleep: n.sleep } }
                if let Some(score) = score {
                    section { class: "card",
                        h2 { "What the score is made of" }
                        PartList { parts: score.parts.clone(), tone: "sleep" }
                        MissingList { missing: score.figure.missing.clone() }
                        Why { topic: "sleep-score" }
                    }
                }
            }
            div {
                if let Some(night) = night {
                    StageCompare { night: night.clone(), before: k.nights.clone() }
                    StageAge { night, before: k.nights.clone() }
                }
                section { class: "card",
                    h2 { "Last 30 nights" }
                    Trend { name: "Time asleep", dots: dots(&asleep, 30, hours_text), bars: true, goal: k.need.minutes, tone: "sleep" }
                    p { class: "fine", if k.need.own { "The goal is your own need of {hours_text(k.need.minutes)}." } else { "The goal is {hours_text(k.need.minutes)}, the middle of what is advised for your age. If you know your own need, enter it below." } }
                }
                div { class: "tiles",
                    FigureTile { name: "Sleep debt", figure: k.debt.clone(), text: hours_text(k.debt.value.unwrap_or(0.0)), note: say!("in {} days, estimate", need::DEBT_DAYS) }
                    FigureTile { name: "Regular times", figure: k.regular.clone(), text: format!("{:.0}", k.regular.value.unwrap_or(0.0)), note: k.regular.value.map(index_word).unwrap_or("").to_string() }
                    FigureTile { name: "Your type", figure: k.chronotype.middle.clone(), text: k.chronotype.word.to_string(), note: k.chronotype.jetlag_h.map(|h| say!("{h:.1} h between working and free days")).unwrap_or_default() }
                }
                Months { list: months(&k.nights, k.need, today()) }
                section { class: "card",
                    h2 { "Tonight" }
                    div { class: "hero",
                        span { class: "badge sleep", Glyph { icon: Icon::Moon } }
                        div { p { class: "big mid", "{clock(k.bedtime.lights_out)}" } p { class: "muted", "Lights out. Wind down from {clock(k.bedtime.wind_down)}." } }
                    }
                    p { "{k.bedtime.reason}" }
                    Why { topic: "bedtime" }
                }
                Stars { nights: k.nights.iter().rev().take(14).cloned().collect::<Vec<_>>() }
                div { class: "rows",
                    Row { icon: Icon::Bell, tone: "sleep", title: bedside::NAME, text: "Alarm in light sleep, snoring, light and noise", onclick: move |()| open(app, Page::Bedside) }
                    Row { icon: Icon::Clock, tone: "sleep", title: "Need, wake time and working days", text: "What the score and the bedtime count with", onclick: move |()| open(app, Page::SleepSettings) }
                }
                p { class: "fine", "If you sleep badly for weeks, stop breathing in your sleep or are very tired by day, talk to a doctor." }
            }
        }
        {sheet}
    }
}

/// The last months in words, the newest first.
#[component]
fn Months(list: Vec<Month>) -> Element {
    let steady = |m: &Month| say!("Half of them were within {:.0} minutes of your usual time.", m.spread.max(1.0));
    let change = |m: &Month| match m.change {
        Some(c) if c >= 10.0 => say!(" {} more than in the month before.", hours_text(c)),
        Some(c) if c <= -10.0 => say!(" {} less than in the month before.", hours_text(-c)),
        Some(_) => say!(" About as long as in the month before."),
        None => String::new(),
    };
    rsx! {
        section { class: "card",
            h2 { "Your months" }
            for m in list.iter().take(3) {
                div { key: "{m.first}", class: "month-line",
                    p { class: "over", {m.first.said("%B")} }
                    b { "{m.title()}" }
                    p { "Usually {hours_text(m.asleep)} asleep, from {clock(m.bed)} to {clock(m.wake)}. {m.enough} of {m.nights} nights were long enough. " {steady(m)} {change(m)} }
                }
            }
            if list.is_empty() { p { class: "muted", "A month needs ten nights before anything can be said about it." } }
            Why { topic: "sleep-month" }
        }
    }
}

/// The stages over the night.
#[component]
pub fn Night(sleep: Sleep, #[props(default = true)] legend: bool) -> Element {
    let all = (sleep.end_ms - sleep.start_ms).max(1) as f64;
    let part = |ms: i64| (ms - sleep.start_ms) as f64 / all * 100.0;
    let at = |ms: i64| local(ms, sleep.offset_min).format("%H:%M").to_string();
    let name = |k: StageKind| match k {
        StageKind::Awake => "awake",
        StageKind::Light => "light",
        StageKind::Deep => "deep",
        StageKind::Rem => "rem",
        StageKind::Asleep => "asleep",
    };
    let guessed = sleep.source == phone::SOURCE;
    if !sleep.has_stages() && !(guessed && sleep.stages.len() > 1) {
        return rsx! { p { class: "muted", "From {at(sleep.start_ms)} to {at(sleep.end_ms)}." if sleep.origin != OWN && !guessed { " The source sent no stages." } } };
    }
    let middle = sleep.start_ms + (sleep.end_ms - sleep.start_ms) / 2;
    rsx! {
        div { class: if guessed { "night two" } else { "night" }, role: "img", "aria-label": if guessed { "Asleep and awake over the night" } else { "Stages of sleep over the night" },
            for (i, s) in sleep.stages.iter().enumerate() {
                i { key: "{i}", class: name(s.kind), title: "{at(s.from_ms)} to {at(s.to_ms)}, {name(s.kind)}", style: "left:{part(s.from_ms):.2}%;width:{(part(s.to_ms) - part(s.from_ms)).max(0.4):.2}%" }
            }
        }
        div { class: "chart-names", span { "{at(sleep.start_ms)}" } span { "{at(middle)}" } span { "{at(sleep.end_ms)}" } }
        if legend && !guessed {
            div { class: "legend",
                for (kind, label) in [(StageKind::Awake, "Awake"), (StageKind::Rem, "REM"), (StageKind::Light, "Light"), (StageKind::Deep, "Deep")] {
                    div { key: "{label}", span { class: "c-{name(kind)}", "{label}" } b { "{hours_text(sleep.minutes(kind))}" } }
                }
            }
        }
    }
}

/// The last week against the times that somebody set.
#[component]
fn Stars(nights: Vec<PastNight>) -> Element {
    let daily = use_context::<Daily>();
    let target = {
        let s = daily.settings.read();
        Target { bed: s.bed, wake: s.wake }
    };
    let Some(bed) = target.bed else { return rsx! {} };
    let week = target.week(&nights, today());
    let kept = week.iter().filter(|w| w.1 == Some(true)).count();
    let known = week.iter().filter(|w| w.1.is_some()).count();
    let word = |v: Option<bool>| match v {
        Some(true) => "kept",
        Some(false) => "not kept",
        None => "nothing recorded",
    };
    let wake = target.wake.map(|w| say!(", up at {}", time_field(w))).unwrap_or_default();
    rsx! {
        section { class: "card",
            h2 { "Your times" }
            p { class: "muted", "In bed by {time_field(bed)}{wake}, give or take half an hour. Kept in {kept} of {known} nights." }
            div { class: "stars", role: "list",
                for (day, v) in week {
                    span { key: "{day}", role: "listitem", class: if v == Some(true) { "on" } else { "" }, "aria-label": "{day.said(\"%A\")}, {word(v)}",
                        if v.is_some() { Glyph { icon: Icon::Star, size: 24 } } else { i { "aria-hidden": "true" } }
                        small { "aria-hidden": "true", "{day.weekday()}" }
                    }
                }
            }
        }
    }
}

const WEEK: [Weekday; 7] =
    [Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat, Weekday::Sun];

/// Chooses days of the week.
#[component]
pub fn WeekdayPick(label: String, chosen: Vec<Weekday>, onchange: EventHandler<Vec<Weekday>>) -> Element {
    rsx! {
        div { class: "words weekdays", role: "group", "aria-label": "{label}",
            for d in WEEK {
                button { key: "{d}", class: "chip", "aria-pressed": "{chosen.contains(&d)}",
                    onclick: { let chosen = chosen.clone(); move |_| {
                        let mut new: Vec<Weekday> = chosen.iter().copied().filter(|x| *x != d).collect();
                        if new.len() == chosen.len() { new.push(d); }
                        new.sort_by_key(|x| x.num_days_from_monday());
                        onchange.call(new);
                    } },
                    "{d}"
                }
            }
        }
    }
}

/// `06:30` as minutes since midnight.
pub fn minute_of(text: &str) -> Option<u32> {
    let (h, m) = text.split_once(':')?;
    let (h, m) = (h.trim().parse::<u32>().ok()?, m.get(..2)?.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub fn time_field(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60 % 24, minute % 60)
}

#[component]
pub fn SleepSettings() -> Element {
    let daily = use_context::<Daily>();
    let s = daily.settings.read();
    rsx! {
        Head { title: "Your sleep" }
        section { class: "card form",
            label { class: "field",
                span { "Hours of sleep that you need" }
                input { r#type: "text", inputmode: "decimal", placeholder: "", initial_value: s.sleep_hours.map(|h| h.to_string()).unwrap_or_default(),
                    onchange: move |e| daily.set(|s| s.sleep_hours = number(&e.value()).filter(|h| (3.0..=14.0).contains(h))) }
                small { class: "fine", "Leave it empty to use what is advised for your age. Your need is what you sleep after a week or two without an alarm." }
            }
            label { class: "field",
                span { "You get up at" }
                input { r#type: "time", initial_value: s.wake.map(time_field).unwrap_or_default(), onchange: move |e| daily.set(|s| s.wake = minute_of(&e.value())) }
                small { class: "fine", "Leave it empty to use your usual time." }
            }
            label { class: "field",
                span { "You want to be in bed by" }
                input { r#type: "time", initial_value: s.bed.map(time_field).unwrap_or_default(), onchange: move |e| daily.set(|s| s.bed = minute_of(&e.value())) }
                small { class: "fine", "A night within half an hour of the times that you set gets a star. Leave it empty if you do not want that." }
            }
            div { class: "field",
                span { "Working days" }
                WeekdayPick { label: "Working days", chosen: s.work.clone(), onchange: move |days| daily.set(|s| s.work = days) }
                small { class: "fine", "Your type is read from free days, when no alarm wakes you." }
            }
            Why { topic: "sleep-need" }
        }
    }
}
