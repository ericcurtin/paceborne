// SPDX-License-Identifier: Apache-2.0
//! Something to reach once by a day: a time over a distance, a power or a time on a segment.

use crate::{
    atlas::Atlas,
    model::{today, App},
    screens::{
        daily::{
            data::{day_inside, number, Daily},
            parts::{Choice, Field},
        },
        training::Training,
    },
    segments::Mine,
    ui::{
        icons::{Glyph, Icon},
        parts::{Row, Segments, Sheet},
    },
};
use chrono::{Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_core::{units::clock, Sport};
use paceborne_drive::goals::{Target, Way};
use paceborne_health::Numbers;
use paceborne_train::{
    best::{self, Kind},
    insight::Insight,
};
use paceborne_words::{rsx, say};

/// The lengths of time that a power goal can have, in seconds.
const POWERS: [u32; 5] = [5, 60, 300, 1200, 3600];
/// A best of the last weeks says more about today than an old one.
const FRESH_DAYS: i64 = 120;

/// What a target measures. Its text form is the id of the target.
#[derive(Clone, Debug, PartialEq)]
enum What {
    Effort(Kind),
    Segment(String),
}

impl What {
    fn id(&self) -> String {
        match self {
            What::Effort(kind) => serde_json::to_string(kind).unwrap_or_default(),
            What::Segment(id) => format!("segment:{id}"),
        }
    }

    fn of(id: &str) -> Option<What> {
        match id.strip_prefix("segment:") {
            Some(s) => Some(What::Segment(s.into())),
            None => serde_json::from_str(id).ok().map(What::Effort),
        }
    }

    fn is_power(&self) -> bool {
        matches!(self, What::Effort(Kind::Power(_)))
    }

    fn text(&self, value: f64) -> String {
        if self.is_power() {
            say!("{value:.0} W")
        } else {
            clock(value)
        }
    }

    /// The best result of each day.
    fn results(&self, all: &[Insight], segments: &[Mine]) -> Numbers {
        let mut out = Numbers::new();
        let mut add = |day: NaiveDate, v: f64| {
            let best = |a: f64| if self.is_power() { a.max(v) } else { a.min(v) };
            out.entry(day).and_modify(|a| *a = best(*a)).or_insert(v);
        };
        match self {
            What::Effort(kind) => {
                for m in all.iter().flat_map(|i| &i.marks).filter(|m| m.kind == *kind) {
                    add(m.day, m.value);
                }
            }
            What::Segment(id) => {
                for t in segments.iter().filter(|m| m.segment.id == *id).flat_map(|m| &m.tries) {
                    add(crate::model::local(t.start_ms, crate::system::offset_min()).date_naive(), t.seconds);
                }
            }
        }
        out
    }

    fn best(&self, results: &Numbers, today: NaiveDate) -> Option<(NaiveDate, f64)> {
        let first = |fresh: bool| {
            let mine = results.iter().filter(|(d, _)| !fresh || (today - **d).num_days() <= FRESH_DAYS);
            let better = |a: &f64, b: &f64| if self.is_power() { b.total_cmp(a) } else { a.total_cmp(b) };
            mine.min_by(|a, b| better(a.1, b.1)).map(|(d, v)| (*d, *v))
        };
        first(true).or_else(|| first(false))
    }

    /// A small step from the best one: a hundredth for a time, a fiftieth for a power.
    fn idea(&self, best: f64) -> f64 {
        if self.is_power() {
            (best * 1.02).ceil()
        } else {
            ((best * 0.99).floor()).min(best - 1.0).max(1.0)
        }
    }

    fn read(&self, text: &str) -> Option<f64> {
        if self.is_power() {
            number(text).filter(|w| (1.0..=3000.0).contains(w))
        } else {
            time(text)
        }
    }
}

/// `24:30` or `1:45:00`; a number alone is minutes.
fn time(text: &str) -> Option<f64> {
    let parts: Vec<u32> = text.trim().split(':').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let s = match parts[..] {
        [m] => m.checked_mul(60)?,
        [m, s] if s < 60 => m.checked_mul(60)? + s,
        [h, m, s] if m < 60 && s < 60 => h.checked_mul(3600)?.checked_add(m * 60 + s)?,
        _ => return None,
    };
    (1..=7 * 86_400).contains(&s).then_some(f64::from(s))
}

/// What can be chosen, in groups with a name. The other sports are there once they have a result.
fn choices(all: &[Insight], segments: &[Mine]) -> Vec<(String, Vec<(What, String)>)> {
    let over = |sport: Sport| {
        let one =
            |(m, name): &(f64, &str)| (What::Effort(Kind::time_over(sport, m.round() as u32)), (*name).to_string());
        best::distances(sport).iter().map(one).collect::<Vec<_>>()
    };
    let mut out = vec![("Running".to_string(), over(Sport::Run)), ("Cycling".into(), over(Sport::Ride))];
    for sport in [Sport::Wheelchair, Sport::Handcycle, Sport::Velomobile] {
        if all.iter().any(|i| i.entry.sport == sport) {
            out.push((sport.name().into(), over(sport)));
        }
    }
    let span = |s: u32| match s {
        0..60 => say!("{s} s"),
        60..3600 => say!("{} min", s / 60),
        _ => say!("{} h", s / 3600),
    };
    let power = |s: u32| (What::Effort(Kind::Power(s)), span(s));
    out.push(("Power".into(), POWERS.map(power).to_vec()));
    let safe = segments.iter().filter(|m| !m.segment.dangerous);
    let mine: Vec<_> = safe.map(|m| (What::Segment(m.segment.id.clone()), m.segment.name.clone())).collect();
    if !mine.is_empty() {
        out.push(("Segments".into(), mine));
    }
    out
}

fn line(what: &What, t: &Target, way: &Way, best: Option<f64>) -> String {
    if let Some(day) = way.reached {
        return say!("Reached, {}", day_inside(day));
    }
    let so_far = best.map_or("No result yet".to_string(), |b| say!("Your best is {}", what.text(b)));
    match way.days_left {
        0 if t.by < today() => say!("{so_far}. The day is over."),
        0 => say!("{so_far}. Today is the last day."),
        1 => say!("{so_far}. 1 day left."),
        n => say!("{so_far}. {n} days left."),
    }
}

#[component]
pub fn Targets() -> Element {
    let daily = use_context::<Daily>();
    let training = use_context::<Training>();
    let atlas = use_context::<Atlas>();
    let mut edit = use_signal(|| None::<Option<String>>);
    let targets = daily.settings.read().targets.clone();
    let (all, segments) = (training.all.read(), atlas.segments.all.read());
    let rows: Vec<_> = targets
        .iter()
        .filter_map(|t| {
            let what = What::of(&t.id)?;
            let results = what.results(&all, &segments);
            let way = t.way(&results, today());
            let since = results.range(t.since..).map(|(_, v)| *v);
            let best = since.fold(t.from, if t.smaller { f64::min } else { f64::max });
            let known = !results.is_empty();
            let text = line(&what, t, &way, known.then_some(best));
            let value = what.text(t.value);
            let title = if what.is_power() { say!("{}: {value}", t.name) } else { say!("{} in {value}", t.name) };
            Some((t.id.clone(), title, text, way))
        })
        .collect();
    rsx! {
        section {
            div { class: "section-head sub", h2 { "To reach by a day" }
                button { class: "icon-button", "aria-label": "Add a time or a power to reach", onclick: move |_| edit.set(Some(None)), Glyph { icon: Icon::Plus } }
            }
            div { class: "rows",
                if rows.is_empty() {
                    Row { icon: Icon::Flag, title: "A time or a power", text: "Such as 5 km in 25 minutes by the summer", onclick: move |()| edit.set(Some(None)) }
                }
                for (id, title, text, way) in rows {
                    button { key: "{id}", class: "row goal", onclick: move |_| edit.set(Some(Some(id.clone()))),
                        span { class: "row-text",
                            b { "{title}" }
                            span { "{text}" }
                            span { class: "meter", "aria-hidden": "true", i { class: if way.reached.is_some() { "full" }, style: "width:{way.share * 100.0:.0}%" } }
                        }
                        if way.reached.is_some() { span { class: "done-mark", Glyph { icon: Icon::Check, size: 24 } } }
                    }
                }
            }
        }
        if let Some(id) = edit() { TargetSheet { id, onclose: move |()| edit.set(None) } }
    }
}

/// Makes a target, or changes the one with the id. An id without a target starts a new one.
#[component]
fn TargetSheet(id: Option<String>, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let training = use_context::<Training>();
    let atlas = use_context::<Atlas>();
    let (all, segments) = (training.all.read(), atlas.segments.all.read());
    let old = daily.settings.read().targets.iter().find(|t| Some(&t.id) == id.as_ref()).cloned();
    let groups = choices(&all, &segments);
    let first = use_hook(|| {
        let start = id.as_deref().and_then(What::of).unwrap_or(What::Effort(Kind::RunTime(5000)));
        let places = groups.iter().map(|group| group.1.iter().position(|(w, _)| *w == start));
        places.enumerate().find_map(|(g, i)| Some((g, i?))).unwrap_or((0, 0))
    });
    let mut at = use_signal(|| first);
    let group = &groups[at().0.min(groups.len() - 1)];
    let (what, name) = group.1[at().1.min(group.1.len() - 1)].clone();
    let results = what.results(&all, &segments);
    let best = what.best(&results, today());
    let show = |what: &What, v: f64| if what.is_power() { format!("{v:.0}") } else { clock(v) };
    let mut value = use_signal(|| {
        let start = old.as_ref().map(|t| t.value).or(best.map(|b| what.idea(b.1)));
        start.map(|v| show(&what, v)).unwrap_or_default()
    });
    let mut by = use_signal(|| old.as_ref().map_or(today() + Days::new(56), |t| t.by).to_string());
    let mut choose = {
        let (groups, all, segments) = (groups.clone(), training.all, atlas.segments.all);
        move |g: usize, i: usize| {
            at.set((g, i));
            let what = &groups[g].1[i].0;
            let best = what.best(&what.results(&all.peek(), &segments.peek()), today());
            value.set(best.map(|b| show(what, what.idea(b.1))).unwrap_or_default());
        }
    };
    let save = {
        let (what, name, old) = (what.clone(), name.clone(), old.clone());
        move |_| {
            let Some(v) = what.read(&value.peek()) else {
                let how = if what.is_power() { "a power in watts" } else { "a time such as 24:30 or 1:45:00" };
                return app.warn(say!("Enter {how}."));
            };
            let Some(by) = by.peek().parse::<NaiveDate>().ok().filter(|d| *d >= today()) else {
                return app.warn("Choose a day from today on.");
            };
            let better = |b: f64| if what.is_power() { b >= v } else { b <= v };
            if let Some((day, b)) = best.filter(|(_, b)| better(*b)) {
                return app.warn(say!("You did {} already, {}. Aim a little higher.", what.text(b), day_inside(day)));
            }
            let name = match &what {
                What::Effort(kind) => kind.name(),
                What::Segment(_) => name.clone(),
            };
            let from = best.map_or(if what.is_power() { 0.0 } else { v * 1.25 }, |b| b.1);
            let kept = old.as_ref().filter(|t| t.id == what.id());
            let new = Target {
                id: what.id(),
                name,
                value: v,
                smaller: !what.is_power(),
                from: kept.map_or(from, |t| t.from),
                since: kept.map_or(today(), |t| t.since),
                by,
            };
            let gone = old.as_ref().map(|t| t.id.clone());
            daily.set(|s| {
                s.targets.retain(|t| t.id != new.id && Some(&t.id) != gone.as_ref());
                s.targets.push(new);
            });
            onclose.call(());
        }
    };
    let drop_it = {
        let id = old.as_ref().map(|t| t.id.clone());
        move |_| {
            daily.set(|s| s.targets.retain(|t| Some(&t.id) != id.as_ref()));
            onclose.call(());
        }
    };
    rsx! {
        Sheet { title: if old.is_some() { "Change what to reach" } else { "To reach by a day" }, onclose,
            Segments { label: "Kind", options: groups.iter().map(|g| g.0.clone()).collect::<Vec<_>>(), chosen: at().0, onchange: { let mut choose = choose.clone(); move |g| choose(g, 0) } }
            Choice { label: "What", options: group.1.iter().map(|c| c.1.clone()).collect::<Vec<_>>(), chosen: Some(at().1), onchange: move |i| choose(at().0, i) }
            if let Some((day, b)) = best { p { class: "muted", "Your best of the last months: {what.text(b)}, {day_inside(day)}." } }
            else { p { class: "muted", "You have no result for this yet." } }
            Field { label: if what.is_power() { "Power" } else { "Time" }, unit: if what.is_power() { "W" } else { "" }, number: what.is_power(), value, hint: if what.is_power() { "" } else { "Minutes and seconds, such as 24:30" } }
            label { class: "field", span { "By" } input { r#type: "date", min: "{today()}", value: "{by}", oninput: move |e| by.set(e.value()) } }
            div { class: "actions",
                if old.is_some() { button { class: "button bad", onclick: drop_it, "Delete" } }
                button { class: "button lamp", onclick: save, "Save" }
            }
        }
    }
}

/// The own best results as something to beat.
#[component]
pub fn Beat() -> Element {
    let daily = use_context::<Daily>();
    let training = use_context::<Training>();
    let mut ask = use_signal(|| None::<String>);
    let mut more = use_signal(|| false);
    let all = training.all.read();
    let taken = daily.settings.read().targets.clone();
    let rows: Vec<(String, String, String)> = choices(&all, &[])
        .into_iter()
        .flat_map(|(_, list)| list)
        .filter_map(|(what, _)| {
            let (day, best) = what.best(&what.results(&all, &[]), today())?;
            let What::Effort(kind) = &what else { return None };
            (!taken.iter().any(|t| t.id == what.id()))
                .then(|| (what.id(), kind.name(), say!("{}, {}", what.text(best), day_inside(day))))
        })
        .collect();
    if rows.is_empty() {
        return rsx! {};
    }
    let shown = if more() { rows.len() } else { 5 };
    let hidden = rows.len().saturating_sub(shown);
    rsx! {
        section {
            div { class: "section-head sub", h2 { "Beat your own best" } }
            div { class: "rows",
                for (id, name, text) in rows.into_iter().take(shown) {
                    Row { key: "{id}", icon: Icon::Flag, title: name, text, onclick: move |()| ask.set(Some(id.clone())) }
                }
            }
            if hidden > 0 { button { class: "text-button", onclick: move |_| more.set(true), "{hidden} more" } }
        }
        if let Some(id) = ask() { TargetSheet { id: Some(id), onclose: move |()| ask.set(None) } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_go_there_and_back() {
        for what in [
            What::Effort(Kind::RunTime(5000)),
            What::Effort(Kind::Power(1200)),
            What::Effort(Kind::SportTime(Sport::Handcycle, 10_000)),
            What::Segment("a:b".into()),
        ] {
            assert_eq!(What::of(&what.id()), Some(what));
        }
        assert_eq!(What::of("other"), None);
    }

    #[test]
    fn reads_times() {
        assert_eq!((time("4:30"), time("25"), time("1:45:00")), (Some(270.0), Some(1500.0), Some(6300.0)));
        assert_eq!((time("4:70"), time(""), time("0"), time("a")), (None, None, None, None));
    }

    #[test]
    fn a_fresh_best_comes_before_an_old_one() {
        let day = |d: &str| d.parse::<NaiveDate>().unwrap();
        let what = What::Effort(Kind::RunTime(5000));
        let mut results: Numbers = [(day("2025-01-01"), 1200.0), (day("2026-03-01"), 1300.0)].into();
        assert_eq!(what.best(&results, day("2026-04-01")), Some((day("2026-03-01"), 1300.0)));
        results.remove(&day("2026-03-01"));
        assert_eq!(what.best(&results, day("2026-04-01")), Some((day("2025-01-01"), 1200.0)));
        assert_eq!((what.idea(1300.0), what.idea(40.0)), (1287.0, 39.0));
        assert_eq!(What::Effort(Kind::Power(60)).idea(300.0), 306.0);
    }
}
