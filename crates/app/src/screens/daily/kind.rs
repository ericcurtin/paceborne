// SPDX-License-Identifier: Apache-2.0
//! One kind of value over time, against the person's own usual range.

use super::{
    data::Daily,
    parts::{dots, Dot, Trend, Wait, Why},
    scores::has_topic,
};
use crate::{
    model::{day_name, midnight, today, use_view, week_of, App, Screen},
    screens::health::{about, kind_icon, shown},
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Stat},
    },
};
use chrono::{Days, Weekday};
use dioxus::prelude::*;
use paceborne_core::units::{count, Units};
use paceborne_health::{change, energy, peers, usual, Kind, Numbers, Span};
use paceborne_store::Store;
use paceborne_train::totals::Period;
use paceborne_words::{rsx, say, Dated};

const SPANS: [(&str, u64); 4] = [("Week", 7), ("Month", 30), ("Quarter", 91), ("Year", 364)];

/// The days of a year are read only when somebody asks for them.
async fn year(app: App, order: Vec<String>, kind: Kind) -> Numbers {
    let read = move |store: &mut Store| {
        let first = today() - Days::new(SPANS[3].1 + 28);
        let spans: Vec<Span> = first
            .iter_days()
            .take_while(|d| *d <= today())
            .map(|day| Span { day, from_ms: midnight(day), to_ms: midnight(day + Days::new(1)) })
            .collect();
        store.history(kind, &spans, &order).map(|h| h.numbers()).unwrap_or_default()
    };
    app.aside(read).await.unwrap_or_default()
}

/// One dot for each week.
fn by_week(numbers: &Numbers, write: impl Fn(f64) -> String) -> Vec<Dot> {
    let first = week_of(today() - Days::new(SPANS[3].1 - 7));
    let means = usual::means(numbers, Period::Week, Weekday::Mon, today());
    (0..52)
        .map(|i| {
            let day = first + Days::new(7 * i);
            let value = means.iter().find(|m| m.start == day).map(|m| m.mean);
            Dot { day, value, text: value.map(&write).unwrap_or_default() }
        })
        .collect()
}

/// The resting pulse of other people of the same age.
#[component]
fn SameAge() -> Element {
    let app = use_context::<App>();
    let body = super::known::body(&app.profile.read(), today());
    let table = body.age.and_then(|age| peers::pulse(age as u32, body.male.map(|m| m > 0.5)));
    rsx! {
        section { class: "card",
            h2 { "People of your age" }
            match table {
                Some(t) => {
                    let [least, low, middle, high, most] = t.values;
                    rsx! {
                        p { "{t.who}, counted while sitting: the middle is {middle} bpm. Half of them lie between {low} and {high}, and 90 of 100 between {least} and {most}." }
                        p { class: "fine", "Trackers look for your lowest pulse, often in the night, so your number is mostly lower than one that is counted while sitting." }
                    }
                }
                None if body.age.is_none() => rsx! { p { class: "muted", "This needs your year of birth." } button { class: "button second small", onclick: move |_| app.open(Screen::Settings), "Enter it" } },
                None => rsx! { p { class: "muted", "The table begins at twelve years." } },
            }
            Why { topic: "same-age", text: "Where these numbers come from" }
        }
    }
}

/// The heart-rate variability of other people of the same age.
#[component]
fn SameVariability() -> Element {
    let app = use_context::<App>();
    let body = super::known::body(&app.profile.read(), today());
    let found = body.age.and_then(|age| peers::variability(age as u32));
    rsx! {
        section { class: "card",
            h2 { "People of your age" }
            match found {
                Some((ages, women, men)) => {
                    let say = |who: &str, (mean, apart): peers::Spread| say!("{who} aged {ages}: {mean:.0} ms on average, with a standard deviation of {apart:.0} ms.");
                    let lines = match body.male.map(|m| m > 0.5) {
                        Some(true) => vec![say("Men", men)],
                        Some(false) => vec![say("Women", women)],
                        None => vec![say("Women", women), say("Men", men)],
                    };
                    rsx! {
                        for line in lines { p { key: "{line}", "{line}" } }
                        p { class: "fine", "Measured with an ECG during five minutes of rest by day. Healthy people differ a lot, so your own weeks tell more than this." }
                    }
                }
                None if body.age.is_none() => rsx! { p { class: "muted", "This needs your year of birth." } button { class: "button second small", onclick: move |_| app.open(Screen::Settings), "Enter it" } },
                None => rsx! { p { class: "muted", "The study had people from 25 to 74 years." } },
            }
            Why { topic: "variability-age", text: "Where these numbers come from" }
        }
    }
}

#[component]
pub fn KindPage(kind: Kind) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let scales = app.profile.read().scales(daily.settings.read().mg);
    let mut span = use_view("span", || 1usize);
    let mut whole = use_signal(|| None::<Numbers>);
    let length = SPANS[*span.read()].1;
    let (icon, tone) = kind_icon(kind);
    let known = daily.known.read();
    let Some(k) = known.as_ref() else { return rsx! { Head { title: kind.name() } Wait {} } };
    let long = *span.read() == 3;
    if long && whole.read().is_none() {
        return rsx! { Head { title: kind.name() } Wait {} };
    }
    let numbers = if long { whole.read().clone().unwrap_or_default() } else { k.numbers(kind) };
    // A sum is not finished today, so today would look low. The same goes for the pulse: the night comes first.
    let grows = kind.is_sum() || kind == Kind::Heart;
    let mut full = numbers.clone();
    if grows {
        full.remove(&today());
    }
    let from = today() - Days::new(length - 1);
    let part: Numbers = full.range(from..).map(|(d, v)| (*d, *v)).collect();
    let show = |v: f64| {
        let (value, unit) = shown(kind, v, None, scales);
        format!("{value} {unit}").trim().to_string()
    };
    let mean = (!part.is_empty()).then(|| part.values().sum::<f64>() / part.len() as f64);
    let last = part.last_key_value().map(|(d, v)| (*d, *v));
    let notice = last.and_then(|(d, _)| usual::notice(kind, &full, d).ok());
    let least = part.values().copied().fold(f64::INFINITY, f64::min);
    let most = part.values().copied().fold(f64::NEG_INFINITY, f64::max);
    let recent = change::recent(&full, today() - Days::new(u64::from(grows)), length);
    let weeks = usual::means(&full, Period::Week, Weekday::Mon, today());
    let origins = k.histories.get(&kind).map(|h| h.origins()).unwrap_or_default();
    let origins = paceborne_health::origin_names(&origins, crate::system::origin_name);
    let goal = (kind == Kind::Steps).then(|| f64::from(app.profile.read().goals.steps));
    let line = match tone {
        "" => "ink",
        other => other,
    };
    rsx! {
        Head { title: kind.name() }
        if kind == Kind::Heart {
            super::night::HeartDay {}
            div { class: "rows", Row { icon: Icon::Pulse, tone: "heart", title: super::rhythm::NAME, text: "What your watch recorded and found", onclick: move |()| super::open(app, super::Page::Rhythm) } }
        }
        Segments { label: "Time", options: SPANS.iter().map(|s| s.0.to_string()).collect::<Vec<_>>(), chosen: *span.read(), onchange: move |i| {
            span.set(i);
            if i == 3 && whole.peek().is_none() {
                let order = daily.settings.peek().order.get(kind.key()).cloned().unwrap_or_else(|| app.profile.peek().origins.clone());
                spawn(async move {
                    let all = year(app, order, kind).await;
                    whole.set(Some(all));
                });
            }
        } }
        if let Some(mean) = mean {
            div { class: "columns",
                section { class: "card",
                    div { class: "hero",
                        span { class: "badge {tone}", Glyph { icon } }
                        div { p { class: "big mid", "{show(mean)}" } p { class: "muted", if kind.is_sum() { "A day, on average" } else { "On average" } } }
                    }
                    {rsx! { Trend { key: "{length}", name: kind.name(), dots: if long { by_week(&numbers, show) } else { dots(&numbers, length, show) }, bars: kind.is_sum(), grows, weekly: long, tone: line, goal,
                        usual: notice.as_ref().filter(|_| !kind.is_sum()).map(|n| (n.usual.low, n.usual.high)), height: 170 } }}
                    dl { class: "stats",
                        Stat { name: "Lowest", value: show(least) }
                        Stat { name: "Highest", value: show(most) }
                        Stat { name: "Days with a value", value: "{part.len()} of {length - u64::from(grows)}" }
                    }
                    p { class: "fine", if !origins.is_empty() { "From {origins.join(\", \")}." } }
                }
                div {
                    section { class: "card",
                        h2 { "Against your usual" }
                        match (&notice, usual::notice(kind, &full, today())) {
                            (Some(n), _) => rsx! {
                                p { if let Some((day, _)) = last.filter(|l| l.0 != today()) { "{day_name(day)}. " } {n.words(&shown(kind, n.usual.low, None, scales).0, &show(n.usual.high))} }
                                                if let Some(d) = n.doctor { p { class: "care", Glyph { icon: Icon::Info, size: 18 } "{d}" } }
                            },
                            (None, Err(m)) => rsx! { p { class: "muted", "{m.text()}" } },
                            (None, Ok(_)) => rsx! {},
                        }
                        Why { topic: "usual-range", text: "What usual means here" }
                    }
                    if kind == Kind::RestingHeart { SameAge {} }
                    if kind == Kind::Hrv { SameVariability {} }
                    if kind == Kind::Steps { StepLength { mean } }
                    section { class: "card",
                        h2 { "The last {length} days and the {length} before" }
                        match recent {
                            Ok(c) => rsx! {
                                p { "{show(c.before)} before, {show(c.after)} now." }
                                p { class: "muted", if c.sure { "This is more than chance would do." } else { "This can be chance. Values go up and down by that much anyway." } }
                            },
                            Err(m) => rsx! { p { class: "muted", "{m.text()}" } },
                        }
                        Why { topic: "comparison", text: "How it is compared" }
                    }
                    if weeks.len() > 1 {
                        section { class: "card",
                            h2 { "Week by week" }
                            table { class: "plain",
                                thead { tr { th { scope: "col", "Week from" } th { scope: "col", "Average" } th { scope: "col", "Days" } } }
                                tbody {
                                    for w in weeks.iter().rev().take(8) {
                                        tr { key: "{w.start}", td { if w.start == week_of(today()) { "This week" } else { "{w.start.said(\"%-d %b\")}" } } td { "{show(w.mean)}" } td { "{w.days} of {w.of}" } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else if let Some(now) = numbers.get(&today()) {
            section { class: "card",
                div { class: "hero",
                    span { class: "badge {tone}", Glyph { icon } }
                    div { p { class: "big mid", "{show(*now)}" } p { class: "muted", "{day_name(today())}" } }
                }
            }
        } else {
            section { class: "card",
                Empty { icon, title: "No values in this time", text: "No source has sent any. A longer time may have some." }
            }
        }
        p { class: "fine", "{about(kind)}" }
        if let Some(topic) = has_topic(kind).filter(|t| *t != "usual-range") { Why { topic } }
    }
}

/// How far the steps go: the way is worked out from them on days when nothing measured it.
#[component]
fn StepLength(mean: f64) -> Element {
    let app = use_context::<App>();
    let p = app.profile.read();
    let inch = if p.units == Units::Imperial { 2.54 } else { 1.0 };
    let body = super::known::body(&p, today());
    let step = energy::meters_of_steps(1.0, &body) * 100.0 / inch;
    let given = p.step_cm.map_or(String::new(), |c| format!("{:.0}", c / inch as f32));
    rsx! {
        section { class: "card form",
            h2 { "The length of your step" }
            p { "{count(mean.round() as i64)} steps are about {p.units.distance_named(energy::meters_of_steps(mean, &body))}." }
            label { class: "field", span { if inch > 1.0 { "Your step in inches" } else { "Your step in cm" } }
                input { r#type: "text", inputmode: "decimal", value: "{given}", placeholder: "{step:.0}",
                    onchange: move |e| {
                        let cm = e.value().trim().replace(',', ".").parse::<f32>().ok().map(|v| v * inch as f32);
                        app.set(|p| p.step_cm = cm.filter(|c| (20.0..=150.0).contains(c)));
                    } }
            }
            p { class: "fine", "Walk a way that you know, count the steps and divide. Left empty, it is learned from your walks with GPS, or else estimated from your height. It counts for days without a measured way." }
        }
    }
}
