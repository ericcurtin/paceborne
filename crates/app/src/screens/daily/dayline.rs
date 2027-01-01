// SPDX-License-Identifier: Apache-2.0
//! One day from midnight to midnight: sleep, movement, heart rate, activities and what was written
//! down, one below the other on the same hours.

use super::{
    data::{clock_of, Daily},
    diary::line,
    night,
    parts::{DayPick, Wait},
    scores::hours_text,
};
use crate::{
    model::{local, midnight, App},
    ui::{
        charts,
        icons::{self, Glyph, Icon},
        parts::{Empty, Head},
    },
};
use chrono::Days;
use dioxus::prelude::*;
use paceborne_core::units::count;
use paceborne_diary::{mood::WORDS, Item};
use paceborne_words::{rsx, say};

/// Something with a beginning and an end, in percent of the day.
#[derive(Debug, Clone, PartialEq)]
struct Span {
    left: f64,
    width: f64,
}

#[derive(Clone, PartialEq)]
struct Event {
    at_ms: i64,
    icon: Icon,
    tone: &'static str,
    title: String,
    text: String,
    clock: String,
}

/// The part of a stretch of time that lies in the day, or nothing.
fn span(from: i64, to: i64, day: (i64, i64)) -> Option<Span> {
    let all = (day.1 - day.0) as f64;
    let (from, to) = (from.max(day.0), to.min(day.1));
    // Short things stay wide enough to be seen.
    (from < to).then(|| {
        let width = ((to - from) as f64 / all * 100.0).max(0.8);
        Span { left: ((from - day.0) as f64 / all * 100.0).min(100.0 - width), width }
    })
}

#[component]
fn Lane(name: String, value: String, children: Element) -> Element {
    rsx! {
        div { class: "lane",
            div { class: "lane-name", b { "{name}" } span { "{value}" } }
            div { class: "lane-track", {children} }
        }
    }
}

#[component]
fn Spans(spans: Vec<Span>, tone: String) -> Element {
    rsx! {
        for (i, s) in spans.iter().enumerate() {
            i { key: "{i}", class: "lane-span {tone}", "aria-hidden": "true", style: "left:{s.left:.2}%;width:{s.width:.2}%" }
        }
    }
}

#[component]
pub fn DayLinePage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let (from_ms, to_ms) = (midnight(day), midnight(day + Days::new(1)));
    let heart = use_memo(use_reactive!(|from_ms, to_ms| {
        let _ = app.news.read();
        night::read(app, from_ms, to_ms, 96)
    }));
    let heart = heart.read().clone();
    let known = daily.known.read();
    let Some(k) = known.as_ref() else { return rsx! { Head { title: "One day" } Wait {} } };
    let scales = app.profile.read().scales(daily.settings.read().mg);
    let diary = daily.diary.read();
    let bounds = (from_ms, to_ms);
    let mut events = Vec::new();

    let sleeps: Vec<_> = k.nights.iter().map(|n| &n.sleep).chain(&k.naps).collect();
    let mut asleep = Vec::new();
    for s in sleeps {
        let Some(part) = span(s.start_ms, s.end_ms, bounds) else { continue };
        asleep.push(part);
        let clock = |ms: i64| local(ms, s.offset_min).format("%-H:%M").to_string();
        if (from_ms..to_ms).contains(&s.start_ms) {
            let title = "Fell asleep".to_string();
            events.push(Event {
                at_ms: s.start_ms,
                icon: Icon::Moon,
                tone: "sleep",
                title,
                text: String::new(),
                clock: clock(s.start_ms),
            });
        }
        if (from_ms..to_ms).contains(&s.end_ms) {
            let text = say!("{} asleep", hours_text(s.asleep()));
            events.push(Event {
                at_ms: s.end_ms,
                icon: Icon::Moon,
                tone: "lamp",
                title: "Woke up".into(),
                text,
                clock: clock(s.end_ms),
            });
        }
    }

    let mut moved = Vec::new();
    for a in app.activities.read().iter() {
        let end = a.start_ms + (a.summary.elapsed_s * 1000.0) as i64;
        let Some(part) = span(a.start_ms, end, bounds) else { continue };
        moved.push(part);
        events.push(Event {
            at_ms: a.start_ms,
            icon: icons::sport(a.sport),
            tone: "move",
            title: a.title(),
            text: hours_text(a.summary.moving_s / 60.0),
            clock: local(a.start_ms, a.offset_min).format("%-H:%M").to_string(),
        });
    }

    let hides = crate::lock::hides_cycle(app, &diary.entries);
    let names = |id: &str| diary.medicines.iter().find(|m| m.id == id).map(|m| m.name.clone());
    let (mut moods, mut calm, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    for e in diary.entries.iter().filter(|e| (from_ms..to_ms).contains(&e.at_ms)) {
        if hides && matches!(e.item, Item::Cycle(_)) {
            continue;
        }
        let left = (e.at_ms - from_ms) as f64 / (to_ms - from_ms) as f64 * 100.0;
        match &e.item {
            Item::Mood(m) => moods.push((left, m.mood.clamp(1, 5))),
            Item::Calm(c) => calm.extend(span(e.at_ms, e.at_ms + (c.minutes * 60_000.0) as i64, bounds)),
            _ => notes.push(left),
        }
        let l = line(e, scales, &names);
        events.push(Event {
            at_ms: e.at_ms,
            icon: l.icon,
            tone: l.tone,
            title: l.title,
            text: l.text,
            clock: clock_of(e),
        });
    }
    events.sort_by_key(|e| e.at_ms);

    let steps = k.hours.get(&day).filter(|h| h.iter().any(|s| *s > 0.0)).cloned().unwrap_or_default();
    let most = steps.iter().copied().fold(1.0, f64::max);
    let all: f64 = steps.iter().sum();
    let has_heart = heart.lowest.is_some();
    let none = events.is_empty() && steps.is_empty() && !has_heart;
    let range = match (heart.lowest, heart.highest) {
        (Some(l), Some(h)) => say!("{:.0} to {:.0} bpm", l.1, h.1),
        _ => String::new(),
    };
    let mood_text = moods.iter().map(|(_, m)| WORDS[usize::from(*m) - 1]).collect::<Vec<_>>().join(", ");
    rsx! {
        Head { title: "One day" }
        DayPick { day: daily.day }
        if none {
            section { class: "card", Empty { icon: Icon::Clock, title: "Nothing on this day", text: "No source sent values and nothing was written down." } }
        } else {
            div { class: "columns",
                section { class: "card lanes",
                    if !asleep.is_empty() { Lane { name: "Sleep", value: "", Spans { spans: asleep, tone: "sleep" } } }
                    if !steps.is_empty() {
                        Lane { name: "Steps in each hour", value: "{count(all.round() as i64)}",
                            for (i, s) in steps.iter().enumerate() {
                                i { key: "{i}", class: "lane-step", "aria-hidden": "true", style: "left:{i as f64 / 24.0 * 100.0:.2}%;height:{s / most * 100.0:.0}%" }
                            }
                        }
                    }
                    if has_heart {
                        Lane { name: "Heart rate", value: "{range}",
                            charts::Line { values: heart.values.clone(), label: "Heart rate, {range}", tone: "heart", height: 56, fill: false }
                        }
                    }
                    if !moved.is_empty() { Lane { name: "Activities", value: "", Spans { spans: moved, tone: "move" } } }
                    if !calm.is_empty() { Lane { name: "Calm", value: "", Spans { spans: calm, tone: "water" } } }
                    if !moods.is_empty() {
                        Lane { name: "Mood", value: "{mood_text}",
                            for (i, (left, up)) in moods.iter().map(|(left, m)| (left, m * 20 - 10)).enumerate() {
                                i { key: "{i}", class: "lane-dot", "aria-hidden": "true", style: "left:{left:.2}%;bottom:{up}%" }
                            }
                        }
                    }
                    if !notes.is_empty() {
                        Lane { name: "Diary", value: "{notes.len()}",
                            for (i, left) in notes.iter().enumerate() {
                                i { key: "{i}", class: "lane-dot note-dot", "aria-hidden": "true", style: "left:{left:.2}%;bottom:50%" }
                            }
                        }
                    }
                    div { class: "chart-names lane-hours", "aria-hidden": "true", span { "0" } span { "6" } span { "12" } span { "18" } span { "24" } }
                    p { class: "fine", "Things that stand below each other happened at the same hour. That does not mean that one made the other." }
                }
                if !events.is_empty() {
                    section {
                        div { class: "section-head sub", h2 { "In order" } }
                        div { class: "rows entries",
                            for (i, e) in events.into_iter().enumerate() {
                                div { key: "{i}", class: "row",
                                    span { class: "badge {e.tone}", Glyph { icon: e.icon, size: 22 } }
                                    span { class: "row-text", b { "{e.title}" } if !e.text.is_empty() { span { "{e.text}" } } }
                                    span { class: "row-value muted", "{e.clock}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_part_inside_the_day_is_drawn() {
        let day = (0, 86_400_000);
        let hour = 3_600_000;
        assert_eq!(span(-2 * hour, 6 * hour, day), Some(Span { left: 0.0, width: 25.0 }));
        assert!(span(-2 * hour, 0, day).is_none() && span(24 * hour, 25 * hour, day).is_none());
        let late = span(24 * hour - 1000, 26 * hour, day).unwrap();
        assert!(late.width >= 0.8 && late.left + late.width <= 100.0);
    }
}
