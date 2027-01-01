// SPDX-License-Identifier: Apache-2.0
//! The own bests, each as something to beat by a date.

use crate::{
    atlas::Atlas,
    model::{local, today, App, Screen},
    screens::{
        daily::{
            data::{day_inside, number, Daily},
            parts::Field,
        },
        maps,
        training::state::Training,
    },
    ui::{
        icons::Icon,
        parts::{Empty, Head, Row, Segments, Sheet},
    },
};
use chrono::Days;
use dioxus::prelude::*;
use paceborne_core::{units::clock, Units};
use paceborne_drive::{
    goals::Target,
    targets::{subjects, Measure, Subject},
};
use paceborne_formats::time::clock as read_clock;
use paceborne_words::{rsx, say, Dated, Lang};

const TIMES: [(&str, u64); 4] = [("2 weeks", 14), ("1 month", 30), ("2 months", 61), ("3 months", 91)];
/// The powers and distances that people talk about. The rest is there on demand.
const USUAL: [&str; 14] = [
    "run:1000",
    "run:5000",
    "run:10000",
    "run:21098",
    "run:42195",
    "longest-run",
    "ride:20000",
    "ride:40000",
    "ride:100000",
    "longest-ride",
    "longest-walk",
    "power:300",
    "power:1200",
    "power:3600",
];

/// Everything with a best: what the records hold, then the segments.
fn all(training: Training, atlas: Atlas) -> Vec<Subject> {
    let insights = training.all.read();
    let mut out = subjects(insights.iter().flat_map(|i| &i.marks));
    for m in atlas.segments.all.read().iter().filter(|m| !m.segment.dangerous && !m.tries.is_empty()) {
        let times = m.tries.iter().map(|t| (local(t.start_ms, crate::system::offset_min()).date_naive(), t.seconds));
        out.push(Subject::segment(&m.segment.id, &m.segment.name, times));
    }
    out
}

/// The unit in which it is typed, and how much of the stored value that is.
fn unit(m: Measure, units: Units) -> (&'static str, f64) {
    match (m, units) {
        (Measure::Time, _) => ("minutes and seconds", 1.0),
        (Measure::Meters, u) => (if u == Units::Imperial { "mi" } else { "km" }, u.long()),
        (Measure::Height, Units::Imperial) => ("ft", 0.3048),
        (Measure::Height, Units::Metric) => ("m", 1.0),
        (Measure::Watts, _) => ("W", 1.0),
    }
}

fn typed(m: Measure, value: f64, units: Units) -> String {
    match m {
        Measure::Time => clock(value),
        _ => format!("{}", (value / unit(m, units).1 * 100.0).round() / 100.0),
    }
}

fn parse(m: Measure, text: &str, units: Units) -> Option<f64> {
    let value = match m {
        Measure::Time => read_clock(text.trim())?,
        _ => number(text)? * unit(m, units).1,
    };
    (value > 0.0).then_some(value)
}

/// Those under way, and the way to all.
#[component]
pub fn BeatRows(onopen: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let training = use_context::<Training>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let targets = daily.settings.read().targets.clone();
    let known = all(training, atlas);
    rsx! {
        div { class: "rows",
            for t in targets.iter() { TargetRow { key: "{t.id}", target: t.clone(), subject: known.iter().find(|s| s.key == t.id).cloned(), units, onclick: move |()| onopen.call(()) } }
            if targets.is_empty() { Row { icon: Icon::Flag, title: "Beat your own best", text: "A distance, a power or a segment, by a day that you choose", onclick: move |()| onopen.call(()) } }
        }
    }
}

#[component]
fn TargetRow(target: Target, subject: Option<Subject>, units: Units, onclick: EventHandler<()>) -> Element {
    let way = subject.as_ref().map(|s| (s.text(target.value, units), target.way(&s.values, today()), s));
    rsx! {
        button { class: "row goal", onclick: move |_| onclick.call(()),
            span { class: "row-text",
                if let Some((value, way, s)) = way {
                    b { "{target.name}: {value}" }
                    span { "{s.way_text(&target, &way, today(), units)}" }
                    span { class: "meter", "aria-hidden": "true", i { class: if way.reached.is_some() { "full" }, style: "width:{way.share * 100.0:.0}%" } }
                } else {
                    b { "{target.name}" }
                    span { "It is no longer among your records." }
                }
            }
        }
    }
}

#[component]
pub fn BeatPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let training = use_context::<Training>();
    let atlas = use_context::<Atlas>();
    use_hook(|| atlas.segments.refresh());
    let units = app.profile.read().units;
    let targets = daily.settings.read().targets.clone();
    let mut chosen = use_signal(|| None::<String>);
    let mut more = use_signal(|| false);
    let known = all(training, atlas);
    let free: Vec<&Subject> = known.iter().filter(|s| !targets.iter().any(|t| t.id == s.key)).collect();
    let (usual, rest): (Vec<_>, Vec<_>) =
        free.into_iter().partition(|s| s.key.starts_with("segment:") || USUAL.contains(&s.key.as_str()));
    let row = |s: &Subject| {
        let (day, best) = s.best()?;
        let key = s.key.clone();
        // "From" before a person and before a day are two words in other languages.
        let since = match paceborne_words::chosen() {
            Lang::English => format!("From {}", day_inside(day)),
            _ => say!("Best so far: {}", day_inside(day)),
        };
        Some(
            rsx! { Row { key: "{s.key}", icon: if s.key.starts_with("segment:") { Icon::Flag } else { Icon::Clock }, title: "{s.name}", text: since, value: s.text(best, units), onclick: move |()| chosen.set(Some(key.clone())) } },
        )
    };
    rsx! {
        Head { title: "Beat your own best" }
        if !targets.is_empty() {
            section {
                div { class: "section-head sub", h2 { "Yours" } }
                div { class: "rows",
                    for t in targets.iter() { TargetRow { key: "{t.id}", target: t.clone(), subject: known.iter().find(|s| s.key == t.id).cloned(), units, onclick: { let id = t.id.clone(); move |()| chosen.set(Some(id.clone())) } } }
                }
            }
        }
        if known.is_empty() {
            div { class: "card", Empty { icon: Icon::Clock, title: "No best times yet", text: "They are found by themselves in what you record or bring in. Then you can choose one to beat." } }
        } else {
            section {
                div { class: "section-head sub", h2 { "To choose from" } }
                div { class: "rows",
                    for s in usual { {row(s)} }
                    if !rest.is_empty() && !more() { Row { icon: Icon::Plus, title: "More distances and powers", onclick: move |()| more.set(true) } }
                    if more() { for s in rest { {row(s)} } }
                }
            }
            p { class: "fine", "Nobody but you sees this. A new best should not come with an old injury: build up over some weeks." }
        }
        if let Some(id) = chosen.read().clone() {
            BeatSheet { key: "{id}", id: id.clone(), subject: known.iter().find(|s| s.key == id).cloned(), onclose: move |()| chosen.set(None) }
        }
    }
}

#[component]
fn BeatSheet(id: String, subject: Option<Subject>, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let units = app.profile.read().units;
    let old = use_hook(|| daily.settings.peek().targets.iter().find(|t| t.id == id).cloned());
    let measure = subject.as_ref().map_or(Measure::Time, |s| s.measure);
    let text = use_signal(|| {
        let value = old.as_ref().map(|t| t.value).or_else(|| subject.as_ref()?.idea());
        value.map(|v| typed(measure, v, units)).unwrap_or_default()
    });
    let mut time = use_signal(|| 1usize);
    // The day stays as it was until another time is chosen.
    let mut moved = use_signal(|| old.is_none());
    let by = match &old {
        Some(t) if !moved() => t.by,
        _ => today() + Days::new(TIMES[time()].1),
    };
    let day = by.said("%-d %B %Y");
    let title = subject.as_ref().map(|s| s.name.clone()).or(old.as_ref().map(|t| t.name.clone())).unwrap_or_default();
    let remove = {
        let id = id.clone();
        move |_| {
            daily.set(|s| s.targets.retain(|t| t.id != id));
            onclose.call(());
        }
    };
    let save = {
        let (subject, old) = (subject.clone(), old.clone());
        move |_| {
            let Some(s) = &subject else { return onclose.call(()) };
            let Some(value) = parse(s.measure, &text.peek(), units) else {
                return app.warn(if s.measure == Measure::Time {
                    "Enter a time such as 24:30."
                } else {
                    "Enter a number above zero."
                });
            };
            if s.is_old(value) && old.as_ref().is_none_or(|t| t.value != value) {
                return app.warn("You did that already. Choose something beyond your best.");
            }
            let Some(mut target) = s.target(value, today(), by) else { return };
            if let Some(old) = &old {
                (target.from, target.since) = (old.from, old.since);
            }
            daily.set(|all| match all.targets.iter_mut().find(|t| t.id == target.id) {
                Some(t) => *t = target,
                None => all.targets.push(target),
            });
            onclose.call(());
        }
    };
    let segment = id.strip_prefix("segment:").map(String::from);
    rsx! {
        Sheet { title, onclose,
            if let Some(s) = subject.as_ref() {
                if let Some((day, best)) = s.best() {
                    p { "Your best: " b { "{s.text(best, units)}" } ", {day_inside(day)}." }
                    if let Some((_, now)) = s.lately(today()).filter(|l| l.0 != day) { p { class: "muted", "In the last three months: {s.text(now, units)}." } }
                }
                Field { label: "To reach", unit: unit(s.measure, units).0, number: s.measure != Measure::Time, value: text }
                div { class: "field", span { "By {day}" }
                    Segments { label: "Time for it", options: TIMES.map(|t| t.0.to_string()).to_vec(), chosen: time(), onchange: move |i| { time.set(i); moved.set(true); } }
                }
            }
            if let Some(segment) = segment { button { class: "text-button", onclick: move |_| app.open(Screen::Map(maps::Page::Segment(segment.clone()))), "Look at the segment" } }
            div { class: "actions",
                if old.is_some() { button { class: "button bad", onclick: remove, "Take off the list" } }
                if subject.is_some() { button { class: "button lamp", onclick: save, if old.is_some() { "Save" } else { "Take it on" } } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_writes() {
        for (m, v) in
            [(Measure::Time, 91.0), (Measure::Time, 5025.0), (Measure::Meters, 21_500.0), (Measure::Watts, 220.0)]
        {
            for units in [Units::Metric, Units::Imperial] {
                let back = parse(m, &typed(m, v, units), units).unwrap();
                assert!((back - v).abs() < 10.0, "{m:?} {v} {back}");
            }
        }
        assert_eq!(parse(Measure::Time, "soon", Units::Metric), None);
        assert_eq!(parse(Measure::Watts, "0", Units::Metric), None);
    }
}
