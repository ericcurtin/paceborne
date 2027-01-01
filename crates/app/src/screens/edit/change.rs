// SPDX-License-Identifier: Apache-2.0
use super::when;
use crate::{
    model::{App, Screen},
    screens::activity::thin,
    ui::{
        charts::{Line, RouteShape},
        icons::{Glyph, Icon},
        parts::{Empty, Head, Segments, Stat, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    edit::{correct, crop, ends, join, split, Part, BY_STEPS},
    geo::Pos,
    sport::Rate,
    units::clock,
    Activity, Point,
};
use paceborne_map::{Maps, Missing};
use paceborne_words::rsx;

/// The height of the map at every point that has a position.
fn from_map(maps: &Maps, points: &[Point]) -> Result<Vec<Option<f32>>, String> {
    let line: Vec<Pos> = points.iter().filter_map(|p| p.pos).collect();
    let profile = maps.profile(&line).map_err(|e| match e {
        Missing::Off => "Loading maps from the network is switched off. See Settings, Maps.".to_string(),
        Missing::NoNetwork => {
            "There is no connection, and the heights of this place are not on this device.".to_string()
        }
        _ => "The heights of this place could not be loaded.".to_string(),
    })?;
    let mut last: Option<Pos> = None;
    let mut dist = 0.0;
    let height = |p: &Point| {
        let pos = p.pos?;
        dist += last.map_or(0.0, |l| l.distance(pos));
        last = Some(pos);
        profile.at(dist).map(|h| h as f32)
    };
    Ok(points.iter().map(height).collect())
}

/// Cut off the ends, divide into two, join with others, or put distance and heights right. The original goes to the bin.
#[component]
pub fn Change(id: String) -> Element {
    let mut app = use_context::<App>();
    let key = id.clone();
    let points = use_memo(move || app.store().borrow().points(&key).unwrap_or_default());
    let length = points.read().last().map_or(0, |p| p.t / 1000);
    let mut mode =
        use_signal(|| if app.activity(&id).is_some_and(|a| a.extra.contains_key(BY_STEPS)) { 3 } else { 0usize });
    let mut from = use_signal(|| 0u32);
    let mut to = use_signal(|| length);
    let mut at = use_signal(|| length / 2);
    let mut others = use_signal(Vec::<String>::new);
    let mut meters = use_signal(|| None::<f64>);
    let mut heights = use_signal(|| None::<Vec<Option<f32>>>);
    let mut busy = use_signal(|| false);
    let atlas = use_context::<crate::atlas::Atlas>();
    let units = app.profile.read().units;
    let Some(a) = app.activity(&id) else {
        return rsx! {
            Head { title: "Change" }
            Empty { icon: Icon::Info, title: "This activity is gone", text: "It was deleted." }
        };
    };
    if length < 10 && a.summary.elapsed_s >= 10.0 {
        return rsx! {
            Head { title: "Change", sub: a.title() }
            Empty { icon: Icon::Info, title: "Nothing to cut", text: "Only the totals of this activity are known, not how it went from minute to minute." }
        };
    }
    let near: Vec<Activity> = app
        .activities
        .read()
        .iter()
        .filter(|b| b.id != a.id && b.sport == a.sport && (b.start_ms - a.start_ms).abs() < 24 * 3_600_000)
        .cloned()
        .collect();
    let parts: Vec<Part> = {
        let points = points.read();
        match *mode.read() {
            0 => crop(&a, &points, *from.read() * 1000, to.read().saturating_mul(1000).saturating_add(999))
                .filter(|_| *from.read() > 0 || *to.read() < length)
                .into_iter()
                .collect(),
            1 => split(&a, &points, *at.read() * 1000).map(|(x, y)| vec![x, y]).unwrap_or_default(),
            3 => (meters.read().is_some() || heights.read().is_some())
                .then(|| correct(&a, &points, *meters.read(), heights.read().as_deref()))
                .into_iter()
                .collect(),
            _ => {
                let store = app.store();
                let store = store.borrow();
                let chosen = near.iter().filter(|b| others.read().contains(&b.id));
                let mut all: Vec<Part> = chosen.map(|b| (b.clone(), store.points(&b.id).unwrap_or_default())).collect();
                all.push((a.clone(), points.to_vec()));
                join(all).into_iter().collect()
            }
        }
    };
    let found = use_hook(|| ends(&a, &points.peek()));
    let clash = *mode.read() == 2 && !others.read().is_empty() && parts.is_empty();
    let whole: Vec<Pos> = points.read().iter().filter_map(|p| p.pos).collect();
    let ready = !parts.is_empty();
    let save = {
        let parts = parts.clone();
        let id = id.clone();
        let a = a.clone();
        move |_| {
            let mut old = vec![id.clone()];
            if *mode.peek() == 2 {
                old.extend(others.peek().iter().cloned());
            }
            app.replace_activities(&old, &parts);
            let right = meters.peek().filter(|_| *mode.peek() == 3);
            if right.is_some_and(|m| app.profile.peek().clone().learn_from_corrected(&a, m)) {
                app.set(|p| {
                    p.learn_from_corrected(&a, right.unwrap_or_default());
                });
                app.toast(
                    "Saved. Later distances indoors go by this one.".into(),
                    false,
                    parts.first().map(|p| p.0.id.clone()),
                );
            }
        }
    };
    rsx! {
        Head { title: "Change", sub: a.title() }
        Segments {
            label: "What to do",
            options: vec!["Crop".into(), "Divide".into(), "Join".into(), "Correct".into()],
            chosen: *mode.read(),
            onchange: move |i: usize| mode.set(i),
        }
        match *mode.read() {
            0 => rsx! {
                section { class: "card",
                    if let Some(e) = found.filter(|e| (e.from, e.to) != (from(), to())) {
                        button { class: "button small second", onclick: move |_| { from.set(e.from); to.set(e.to); },
                            "Cut to {clock(f64::from(e.from))} \u{2013} {clock(f64::from(e.to))}, "
                            if e.driven { "without the drive" } else { "without standing still" }
                        }
                    }
                    Along { activity: a.clone(), points, marks: vec![(0, from()), (to(), length)], length }
                    Slide { name: "Starts at", value: *from.read(), max: length, onchange: move |v: u32| from.set(v.min(to.peek().saturating_sub(1))) }
                    Slide { name: "Ends at", value: *to.read(), max: length, onchange: move |v: u32| to.set(v.max(*from.peek() + 1)) }
                }
            },
            1 => rsx! {
                section { class: "card",
                    Along { activity: a.clone(), points, marks: vec![(at(), at())], length }
                    Slide { name: "Divide at", value: *at.read(), max: length, onchange: move |v: u32| at.set(v) }
                }
            },
            3 => rsx! {
                section { class: "card",
                    label { class: "field",
                        span { "Distance in {units.long_name()}" }
                        input { r#type: "text", inputmode: "decimal", initial_value: units.distance(a.summary.meters), disabled: a.summary.meters < 10.0,
                            oninput: move |e| meters.set(e.value().trim().replace(',', ".").parse::<f64>().ok().filter(|v| *v > 0.0 && *v < 2000.0).map(|v| v * units.long())) }
                    }
                    p { class: "fine", "For a treadmill, or when GPS was wrong. Pace, laps and energy change with it."
                        if !a.sport.is_outdoor() && a.sport.has_steps() { " The length of your steps indoors is learned from it." }
                    }
                    if whole.len() > 1 {
                        button { class: "button second", disabled: busy() || heights.read().is_some(), onclick: move |_| {
                            let maps = atlas.shelf().maps();
                            let points = points.peek().clone();
                            busy.set(true);
                            spawn(async move {
                                let found = tokio::task::spawn_blocking(move || from_map(&maps, &points)).await;
                                busy.set(false);
                                match found {
                                    Ok(Ok(list)) => heights.set(Some(list)),
                                    Ok(Err(why)) => app.warn(why),
                                    Err(_) => app.warn("The heights could not be read."),
                                }
                            });
                        }, if busy() { "Loading heights\u{2026}" } else if heights.read().is_some() { "Heights of the map taken" } else { "Take the heights from the map" } }
                    }
                }
            },
            _ => rsx! {
                if near.is_empty() {
                    Empty { icon: Icon::Info, title: "Nothing to join", text: "No other activity of this sport is within a day of this one." }
                } else {
                    div { class: "rows",
                        for b in near {
                            Switch {
                                key: "{b.id}",
                                title: b.title(),
                                text: format!("{} \u{b7} {}", when(&b), clock(b.summary.moving_s)),
                                on: others.read().contains(&b.id),
                                onchange: move |on| {
                                    others.write().retain(|o| *o != b.id);
                                    if on { others.write().push(b.id.clone()); }
                                },
                            }
                        }
                    }
                }
                if clash { p { class: "muted", role: "status", "Two of these happened at the same time, so they cannot be joined." } }
            },
        }
        for (i, (part, list)) in parts.iter().enumerate() {
            section { class: "card", key: "{i}",
                if parts.len() > 1 { h2 { if i == 0 { "First part" } else { "Second part" } } }
                if whole.len() > 1 { RouteShape { points: list.iter().filter_map(|p| p.pos).collect::<Vec<_>>(), whole: if *mode.read() < 2 { whole.clone() } else { Vec::new() }, height: 160 } }
                Totals { activity: part.clone() }
            }
        }
        p { class: "fine", "The original goes to the deleted activities. Its page has a button to bring it back." }
        div { class: "dock",
            button { class: "button full", disabled: !ready, onclick: save, "Save the change" }
        }
    }
}

#[component]
fn Slide(name: String, value: u32, max: u32, onchange: EventHandler<u32>) -> Element {
    let text = clock(f64::from(value));
    rsx! {
        div { class: "field slide",
            span { "{name} " b { "{text}" } }
            div {
                button { class: "round-button", "aria-label": "{name} one second less", disabled: value == 0, onclick: move |_| onchange.call(value.saturating_sub(1)), Glyph { icon: Icon::Minus, size: 20 } }
                input { r#type: "range", min: "0", max: "{max}", step: "1", value: "{value}", "aria-label": "{name}", "aria-valuetext": "{text}",
                    oninput: move |e| if let Ok(v) = e.value().parse() { onchange.call(v) } }
                button { class: "round-button", "aria-label": "{name} one second more", disabled: value >= max, onclick: move |_| onchange.call((value + 1).min(max)), Glyph { icon: Icon::Plus, size: 20 } }
            }
        }
    }
}

/// How fast it went, or else the heart rate, with the parts that go.
#[component]
fn Along(activity: Activity, points: Memo<Vec<Point>>, marks: Vec<(u32, u32)>, length: u32) -> Element {
    let sport = activity.sport;
    let lines = use_memo(move || {
        let points = points.read();
        let speed = thin(&points, |p| p.speed.map(f64::from));
        let heart = thin(&points, |p| p.heart.map(f64::from));
        let known = |v: &Vec<Option<f64>>| v.iter().flatten().count() > 3;
        if sport.rate() != Rate::None && known(&speed) {
            Some(("Speed", "lamp", speed))
        } else {
            known(&heart).then_some(("Heart rate", "heart", heart))
        }
    });
    let Some((name, tone, values)) = lines.read().clone() else { return rsx! {} };
    let share = |s: u32| f64::from(s) / f64::from(length.max(1)) * 100.0;
    rsx! {
        div { class: "scrub along",
            Line { values, label: name, tone, height: 90 }
            for (i, (a, b)) in marks.into_iter().enumerate().filter(|(_, (a, b))| *b > 0 && *a < length) {
                b { key: "{i}", style: "left:{share(a):.2}%;width:{share(b - a):.2}%" }
            }
        }
        p { class: "fine", "{name} from the start to the end" }
    }
}

#[component]
fn Totals(activity: Activity) -> Element {
    let units = use_context::<App>().profile.read().units;
    let s = &activity.summary;
    rsx! {
        dl { class: "stats",
            if s.meters > 10.0 { Stat { name: "Distance", value: units.distance(s.meters), unit: units.long_name() } }
            Stat { name: "Moving time", value: clock(s.moving_s) }
            if s.elapsed_s - s.moving_s > 30.0 { Stat { name: "Elapsed", value: clock(s.elapsed_s) } }
            if s.meters > 10.0 { Stat { name: "Average", value: units.rate(activity.sport, s.avg_speed), unit: units.rate_name(activity.sport) } }
            if let Some(h) = s.avg_heart { Stat { name: "Heart rate", value: "{h.round()}", unit: "bpm" } }
            if let Some(up) = s.ascent { Stat { name: "Climbed", value: units.height(up) } }
        }
    }
}

impl App {
    pub fn replace_activities(self, old: &[String], new: &[Part]) {
        let saved = self.store().borrow_mut().replace(old, new, paceborne_tracker::link::now_ms());
        if saved.is_err() {
            return self.warn("The change could not be saved. Is the storage full?");
        }
        self.reload();
        let mut app = self;
        if let Some((first, _)) = new.first() {
            // The page of the old activity lies below this one.
            app.back();
            app.replace(Screen::Activity(first.id.clone()));
            app.toast("Saved. The original is kept.".into(), false, Some(first.id.clone()));
        }
    }
}
