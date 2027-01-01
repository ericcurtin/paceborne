// SPDX-License-Identifier: Apache-2.0
//! Parts of the daily health: the chart with the usual range, scores and small forms.

use super::{open, Page};
use crate::{
    model::{day_name, today, week_of, App},
    ui::{
        icons::{Glyph, Icon},
        parts::Ring,
    },
};
use chrono::{Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_health::{Figure, Missing, Numbers, Part, Score};
use paceborne_words::{chosen, rsx, say, t, Dated, Lang};
use std::fmt::Write as _;

/// One day of a chart.
#[derive(Clone, Debug, PartialEq)]
pub struct Dot {
    pub day: NaiveDate,
    pub value: Option<f64>,
    pub text: String,
}

/// The last days of a row of numbers, today at the end.
pub fn dots(numbers: &Numbers, days: u64, write: impl Fn(f64) -> String) -> Vec<Dot> {
    (0..days)
        .rev()
        .map(|i| {
            let day = today() - Days::new(i);
            let value = numbers.get(&day).copied();
            Dot { day, value, text: value.map(&write).unwrap_or_default() }
        })
        .collect()
}

/// A value for every day. The usual range lies behind it. A press or the mouse on a day shows its value.
#[component]
pub fn Trend(
    name: String,
    dots: Vec<Dot>,
    #[props(default)] usual: Option<(f64, f64)>,
    #[props(default)] goal: Option<f64>,
    #[props(default)] bars: bool,
    /// The value of today is not finished yet.
    #[props(default)]
    grows: bool,
    /// Each value is the mean of the week that begins on its day.
    #[props(default)]
    weekly: bool,
    #[props(default)] tone: String,
    #[props(default = 140)] height: u32,
    #[props(default)] low: Option<f64>,
    #[props(default)] high: Option<f64>,
    /// Single values that are drawn behind a smooth line.
    #[props(default)]
    behind: Vec<Dot>,
) -> Element {
    let mut picked = use_signal(|| None::<NaiveDate>);
    let known: Vec<f64> = dots.iter().filter_map(|d| d.value).collect();
    if known.is_empty() {
        return rsx! { p { class: "muted", "There is no value in this time." } };
    }
    let around = known
        .iter()
        .copied()
        .chain(usual.map(|u| u.0))
        .chain(usual.map(|u| u.1))
        .chain(goal)
        .chain(behind.iter().filter_map(|d| d.value));
    let (mut least, mut most) = around.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let room = ((most - least) * 0.1).max(most.abs() * 0.005).max(1e-6);
    least = low.unwrap_or(if bars { 0.0 } else { least - room });
    most = high.unwrap_or(most + room);
    let span = (most - least).max(1e-6);
    let n = dots.len();
    let x = |i: usize| (i as f64 + 0.5) / n as f64 * 600.0;
    let y = |v: f64| (1.0 - ((v - least) / span).clamp(0.0, 1.0)) * 100.0;
    let mut path = String::new();
    let mut open_line = false;
    for (i, d) in dots.iter().enumerate() {
        match d.value {
            Some(v) => {
                let _ = write!(path, "{}{:.1} {:.1}", if open_line { "L" } else { "M" }, x(i), y(v));
                open_line = true;
            }
            // A gap of a day or two is drawn through.
            None => open_line = open_line && dots[i..].iter().take(3).any(|d| d.value.is_some()),
        }
    }
    let last = dots.iter().rposition(|d| d.value.is_some()).unwrap_or(0);
    let at = picked.read().and_then(|p| dots.iter().position(|d| d.day == p)).unwrap_or(last);
    let one = &dots[at];
    let place = match (one.value, usual) {
        (Some(_), _) if grows && one.day == today() => "so far",
        (Some(v), Some((low, _))) if v < low => "below your usual range",
        (Some(v), Some((_, high))) if v > high => "above your usual range",
        (Some(_), Some(_)) => "within your usual range",
        _ => "",
    };
    let sparse = n <= 45;
    let named = |day: NaiveDate| match day {
        day if !weekly => day_name(day),
        day if day == week_of(today()) => "This week".into(),
        day => say!("Week of {}", day.said("%-d %B")),
    };
    rsx! {
        figure { class: "trend {tone}",
            figcaption { "aria-live": "polite",
                b { if one.value.is_some() { "{one.text}" } else { "No value" } }
                span { "{named(one.day)}" if !place.is_empty() { ", {place}" } }
            }
            div { class: "trend-plot", style: "height:{height}px", onpointerleave: move |_| picked.set(None),
                if let Some((low, high)) = usual {
                    i { class: "trend-usual", style: "top:{y(high):.1}%;height:{(y(low) - y(high)).max(1.0):.1}%" }
                }
                if let Some(goal) = goal { i { class: "goal-line", style: "top:{y(goal):.1}%" } }
                if bars {
                    div { class: "trend-bars",
                        for (i, d) in dots.iter().enumerate() {
                            div { key: "{d.day}", class: if i == at { "at" },
                                if let Some(v) = d.value.filter(|v| *v > least) { i { style: "height:{(100.0 - y(v)).max(1.5):.1}%" } }
                            }
                        }
                    }
                } else {
                    for (i, d) in behind.iter().enumerate() {
                        if let Some(v) = d.value { i { key: "b{d.day}", class: "trend-point raw", style: "left:{x(i) / 6.0:.2}%;top:{y(v):.1}%" } }
                    }
                    svg { view_box: "0 0 600 100", preserve_aspect_ratio: "none", "aria-hidden": "true", path { d: "{path}" } }
                    if sparse && behind.is_empty() {
                        for (i, d) in dots.iter().enumerate() {
                            if let Some(v) = d.value { i { key: "{d.day}", class: "trend-point", style: "left:{x(i) / 6.0:.2}%;top:{y(v):.1}%" } }
                        }
                    }
                    if let Some(v) = one.value { i { class: "trend-point at", style: "left:{x(at) / 6.0:.2}%;top:{y(v):.1}%" } }
                }
                div { class: "trend-hits", "aria-hidden": "true",
                    for d in dots.iter() {
                        i { key: "{d.day}", onpointerenter: { let day = d.day; move |_| picked.set(Some(day)) }, onpointerdown: { let day = d.day; move |_| picked.set(Some(day)) } }
                    }
                }
            }
            div { class: "chart-names", "aria-hidden": "true", span { "{dots[0].day.said(\"%-d %b\")}" } span { "{dots[n / 2].day.said(\"%-d %b\")}" } span { "{named(dots[n - 1].day)}" } }
            if usual.is_some() || goal.is_some() {
                div { class: "trend-legend",
                    if usual.is_some() { span { i { class: "is-usual" } "Your usual range" } }
                    if goal.is_some() { span { i { class: "is-goal" } "Goal" } }
                }
            }
            details { class: "trend-table",
                summary { "{name} as a list" }
                table {
                    thead { tr { th { scope: "col", if weekly { "Week of" } else { "Day" } } th { scope: "col", "{name}" } } }
                    tbody {
                        for d in dots.iter().rev().filter(|d| d.value.is_some()) {
                            tr { key: "{d.day}", td { if weekly { "{d.day.said(\"%-d %b %Y\")}" } else { "{d.day.said(\"%a %-d %b\")}" } } td { "{d.text}" } }
                        }
                    }
                }
            }
        }
    }
}

/// The arrows from day to day.
#[component]
pub fn DayPick(day: Signal<NaiveDate>) -> Element {
    let mut day = day;
    let shown = *day.read();
    let last = shown >= today();
    rsx! {
        div { class: "day-pick",
            button { class: "icon-button", "aria-label": "Day before", onclick: move |_| day.set(shown - Days::new(1)), Glyph { icon: Icon::Back, size: 20 } }
            h2 { "aria-live": "polite", "{day_name(shown)}" }
            button { class: "icon-button", "aria-label": "Day after", disabled: last, onclick: move |_| day.set(shown + Days::new(1)), Glyph { icon: Icon::Next, size: 20 } }
        }
    }
}

/// The big number of a score.
#[component]
pub fn ScoreHead(score: Score, #[props(default)] tone: String, #[props(default)] sub: String) -> Element {
    let value = score.figure.value;
    rsx! {
        div { class: "hero",
            Ring { part: value.unwrap_or(0.0) / 100.0, size: 132, tone,
                if let Some(v) = value { b { "{v:.0}" } span { "of 100" } } else { b { "–" } span { "no score" } }
            }
            div { class: "hero-side",
                h2 { if value.is_some() { "{score.word}" } else { "Not known yet" } }
                if !sub.is_empty() { p { class: "muted", "{sub}" } }
                if value.is_some() && score.figure.estimate { p { class: "fine", "An estimate, not a measurement." } }
            }
        }
    }
}

/// What a score is made of.
#[component]
pub fn PartList(parts: Vec<Part>, #[props(default)] tone: String) -> Element {
    rsx! {
        ul { class: "score-parts {tone}",
            for p in parts {
                li { key: "{p.key}",
                    div { b { "{p.name}" } span { "{p.points:.0} of {p.of:.0}" } }
                    div { class: "meter", "aria-hidden": "true", i { style: "width:{(p.points / p.of.max(1e-6) * 100.0).clamp(0.0, 100.0):.0}%" } }
                    p { "{p.text}" }
                }
            }
        }
    }
}

#[component]
pub fn MissingList(missing: Vec<Missing>, #[props(default)] title: String) -> Element {
    if missing.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "missing",
            h3 { if title.is_empty() { "Not counted" } else { "{title}" } }
            ul { for m in missing { li { key: "{m.what}{m.why}", "{m.text()}" } } }
        }
    }
}

/// Opens the page that says how a value is worked out.
#[component]
pub fn Why(topic: String, #[props(default)] text: String) -> Element {
    let app = use_context::<App>();
    let title = if text.is_empty() { "How this is worked out".to_string() } else { text };
    rsx! {
        button { class: "text-button why", onclick: move |_| open(app, Page::Explain(topic.clone())),
            Glyph { icon: Icon::Info, size: 18 }
            "{title}"
        }
    }
}

/// A figure as a tile, or the reason why there is none.
#[component]
pub fn FigureTile(
    name: String,
    figure: Figure,
    #[props(default)] text: String,
    #[props(default)] note: String,
) -> Element {
    let app = use_context::<App>();
    let topic = figure.topic;
    let why = figure.missing.first().map(|m| m.text()).unwrap_or_default();
    rsx! {
        button { class: "tile", onclick: move |_| open(app, Page::Explain(topic.into())),
            span { class: "tile-name", "{name}" }
            if figure.value.is_some() {
                b { "{text}" }
                span { if note.is_empty() { "{figure.label()}" } else { "{note}" } }
            } else {
                b { "–" }
                span { "{why}" }
            }
        }
    }
}

/// A field for a number or a word.
#[component]
pub fn Field(
    label: String,
    value: Signal<String>,
    #[props(default)] unit: String,
    #[props(default)] number: bool,
    #[props(default)] kind: String,
    #[props(default)] hint: String,
) -> Element {
    let kind = if kind.is_empty() { "text".to_string() } else { kind };
    // Other languages have one word for how long and another for when.
    let clock = kind == "time" && label == "Time" && chosen() != Lang::English;
    let label = if clock { t("Time of day").to_string() } else { label };
    rsx! {
        label { class: "field",
            span { "{label}" if !unit.is_empty() { " ({unit})" } }
            Typed { value, kind, number }
            if !hint.is_empty() { small { class: "fine", "{hint}" } }
        }
    }
}

/// The part that is typed into. The page keeps its own text while somebody types, because a slow phone
/// would otherwise write an older text over the newest letters. Only a change from outside, such as
/// emptying it after saving, makes the field anew.
#[component]
pub fn Typed(
    value: Signal<String>,
    #[props(default = "text".to_string())] kind: String,
    #[props(default)] number: bool,
    /// More than none makes it a field for several lines.
    #[props(default)]
    rows: u32,
    #[props(default)] placeholder: String,
) -> Element {
    let mut value = value;
    let mut typed = use_signal(|| value.peek().clone());
    let mut turn = use_signal(|| 0u32);
    use_effect(move || {
        if *value.read() != *typed.peek() {
            typed.set(value.peek().clone());
            turn += 1;
        }
    });
    let mut take = move |text: String| {
        typed.set(text.clone());
        value.set(text);
    };
    let begin = typed.peek().clone();
    rsx! {
        for n in [*turn.read()] {
            if rows > 0 {
                textarea { key: "{n}", rows, placeholder: "{placeholder}", initial_value: "{begin}", oninput: move |e| take(e.value()) }
            } else {
                input { key: "{n}", r#type: "{kind}", inputmode: if number { "decimal" }, autocomplete: "off", placeholder: "{placeholder}", initial_value: "{begin}", oninput: move |e| take(e.value()) }
            }
        }
    }
}

/// The text of a field once somebody pauses. Reading a whole sentence again at every letter would hold up the
/// letters that follow. An emptied field counts at once.
pub fn use_settled(text: Signal<String>) -> Signal<String> {
    let mut settled = use_signal(|| text.peek().clone());
    let mut turn = use_signal(|| 0u32);
    use_effect(move || {
        let new = text.read().clone();
        let mine = turn.peek().wrapping_add(1);
        turn.set(mine);
        if new.is_empty() {
            return settled.set(new);
        }
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            if *turn.peek() == mine && *settled.peek() != new {
                settled.set(new);
            }
        });
    });
    settled
}

/// Several of many words.
#[component]
pub fn Words(label: String, options: Vec<String>, chosen: Signal<Vec<String>>) -> Element {
    let mut chosen = chosen;
    rsx! {
        div { class: "words", role: "group", "aria-label": "{label}",
            for option in options {
                button { key: "{option}", class: "chip", "aria-pressed": "{chosen.read().contains(&option)}",
                    onclick: {
                        let option = option.clone();
                        move |_| chosen.with_mut(|c| match c.iter().position(|x| *x == option) {
                            Some(i) => { c.remove(i); }
                            None => c.push(option.clone()),
                        })
                    },
                    "{option}"
                }
            }
        }
    }
}

/// Shown while the numbers are worked out for the first time.
#[component]
pub fn Wait() -> Element {
    rsx! {
        div { class: "loading", role: "status", span { class: "sr", "Working out your numbers" } i {} i {} i {} }
    }
}

/// `From This phone and Sample data`, with the names of apps as the phone shows them.
pub fn from_line(f: &Figure) -> String {
    let names: Vec<String> = f.origins.iter().map(|o| crate::system::origin_name(o)).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => say!("From {one}."),
        [rest @ .., last] => say!("From {} and {last}.", rest.join(", ")),
    }
}

/// One of a list of words.
#[component]
pub fn Choice(label: String, options: Vec<String>, chosen: Option<usize>, onchange: EventHandler<usize>) -> Element {
    rsx! {
        div { class: "words", role: "group", "aria-label": "{label}",
            for (i, option) in options.iter().enumerate() {
                button { key: "{option}", class: "chip", "aria-pressed": "{chosen == Some(i)}", onclick: move |_| onchange.call(i), "{option}" }
            }
        }
    }
}

/// A field for several lines.
#[component]
pub fn Area(label: String, value: Signal<String>, #[props(default = 3)] rows: u32) -> Element {
    rsx! {
        label { class: "field", span { "{label}" } Typed { value, rows } }
    }
}
