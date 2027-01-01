// SPDX-License-Identifier: Apache-2.0
use super::{
    compare::Compare,
    find::look_for,
    parts::{Nothing, Working},
    Training,
};
use crate::{
    model::{day_name, today, use_view, week_of, App, Screen},
    ui::{
        icons::{sport as sport_icon, Glyph, Icon},
        parts::{Empty, Head, Segments, Sheet, Stat},
    },
};
use chrono::{Datelike, Days, NaiveDate, Weekday};
use dioxus::prelude::*;
use paceborne_core::{units::duration, Sport, Units};
use paceborne_train::totals::{by_period, log, sum, week_streak, Entry, Period, Totals};
use paceborne_words::{rsx, say, Dated};

fn line(t: &Totals, units: Units) -> String {
    let mut out = format!("{} \u{b7} {}", units.distance_named(t.meters), duration(t.moving_s));
    if t.ascent >= 50.0 {
        out += &say!(" \u{b7} {} up", units.height(t.ascent));
    }
    out
}

/// The size of a dot grows with the time, so that its area fits.
fn size(seconds: f64) -> f64 {
    (0.75 + (seconds / 3600.0).max(0.0).sqrt() * 1.05).min(2.5)
}

/// Grams of carbon dioxide for a kilometre in an average car: UK government conversion factors, 2024.
const CAR_GRAMS: f64 = 167.0;

#[component]
fn Commutes(year: i32) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let activities = app.activities.read();
    let own = |s: Sport| s.is_run() || s.is_walk() || s.is_ride() || s == Sport::Wheelchair;
    let list = activities.iter().filter(|a| a.commute && own(a.sport) && crate::model::date_of(a).year() == year);
    let (n, meters) = list.fold((0, 0.0), |(n, m), a| (n + 1, m + a.summary.meters));
    if n == 0 {
        return rsx! {};
    }
    let times = if n == 1 { "Once".to_string() } else { say!("{n} times") };
    rsx! {
        section { class: "card",
            p { class: "muted", if year == today().year() { "Ways to work this year" } else { "Ways to work last year" } }
            p { "{times}, {units.distance_named(meters)}. In an average car that would have been about {meters / 1e6 * CAR_GRAMS:.0} kg of carbon dioxide, an estimate." }
        }
    }
}

#[component]
pub fn Log() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let units = app.profile.read().units;
    let mut view = use_view("view", || 0usize);
    let mut only = use_view("only", || None::<Sport>);
    let mut weeks = use_view("weeks", || 16u64);
    let mut open = use_view("open", || None::<NaiveDate>);
    let every = training.entries();
    let mut sports: Vec<(Sport, usize)> = Vec::new();
    for e in &every {
        match sports.iter_mut().find(|s| s.0 == e.sport) {
            Some(s) => s.1 += 1,
            None => sports.push((e.sport, 1)),
        }
    }
    sports.sort_by_key(|s| std::cmp::Reverse(s.1));
    let entries: Vec<Entry> = every.into_iter().filter(|e| only.read().is_none_or(|s| s == e.sport)).collect();
    let now = today();
    let Some(first) = entries.iter().map(|e| e.day).min() else {
        return rsx! {
            Head { title: "Training log" }
            Working {}
            Nothing { div { class: "card", Empty { icon: Icon::Clock, title: "The log is empty", text: "Every activity becomes a dot here. The larger the dot, the longer it took." } } }
        };
    };
    let from = (week_of(now) - Days::new((*weeks.read() - 1) * 7)).max(week_of(first));
    let list = log(&entries, from, now, Weekday::Mon);
    let streak = week_streak(&entries, Weekday::Mon, now);
    // The first days of a year have little to show, so the year before stays until something is in.
    let begins = Period::Year.start(now, Weekday::Mon);
    let fresh = entries.iter().any(|e| e.day >= begins) || begins <= first;
    let shown = if fresh { begins } else { Period::Year.start(begins - Days::new(1), Weekday::Mon) };
    let year = sum(entries.iter().filter(|e| e.day >= shown));
    let month = *view.read() == 1;
    let period = if month { Period::Month } else { Period::Year };
    let mut periods = by_period(&entries, period, Weekday::Mon, now);
    periods.sort_by_key(|p| std::cmp::Reverse(p.0));
    let most = periods.iter().map(|p| p.1.moving_s).fold(1.0, f64::max);
    rsx! {
        Head { title: "Training log" }
        Working {}
        section { class: "card",
            p { class: "muted", if fresh { "This year" } else { "Last year" } }
            dl { class: "stats",
                Stat { name: "Distance", value: units.distance(year.meters), unit: units.long_name() }
                Stat { name: "Time", value: if year.moving_s < 36_000.0 { duration(year.moving_s) } else { say!("{:.0} h", year.moving_s / 3600.0) } }
                Stat { name: "Activities", value: "{year.count}" }
                Stat { name: "Weeks in a row", value: "{streak.now}" }
                if streak.longest > streak.now { Stat { name: "Most weeks in a row", value: "{streak.longest}" } }
            }
            if streak.open && streak.now > 0 { p { class: "fine", "This week still needs one activity to count." } }
        }
        Commutes { year: shown.year() }
        if sports.len() > 1 {
            div { class: "chips", role: "group", "aria-label": "Sport",
                button { class: "chip", style: "padding-left:1rem", "aria-pressed": "{only.read().is_none()}", onclick: move |_| only.set(None), "All" }
                for (s, _) in sports {
                    button { key: "{s.key()}", class: "chip", "aria-pressed": "{*only.read() == Some(s)}", onclick: move |_| only.set(Some(s)),
                        Glyph { icon: sport_icon(s), size: 20 } "{s.name()}"
                    }
                }
            }
        }
        Segments { label: "View", options: vec!["Weeks".into(), "Months".into(), "Years".into(), "Compare".into()], chosen: *view.read(), onchange: move |i| view.set(i) }
        if *view.read() == 0 {
            section { class: "card log",
                div { class: "log-days", "aria-hidden": "true", for d in ["M", "T", "W", "T", "F", "S", "S"] { span { "{d}" } } }
                for week in list {
                    div { key: "{week.start}", class: "log-week",
                        div { class: "log-head",
                            b { if week.start == week_of(now) { "This week" } else { "{week.start.said(\"%-d %B\")}" } }
                            span { class: "fine", if week.totals.count > 0 { "{line(&week.totals, units)}" } else { "Rest" } }
                        }
                        div { class: "log-dots",
                            for (i, day) in week.days.iter().enumerate() {
                                {
                                    let date = week.start + Days::new(i as u64);
                                    let time: f64 = day.iter().map(|n| entries[*n].moving_s).sum();
                                    rsx! {
                                        if day.is_empty() {
                                            span { key: "{i}", class: if date == now { "today" }, i { class: "none" } }
                                        } else {
                                            button { key: "{i}", class: if date == now { "today" }, "aria-label": "{day_name(date)}, {duration(time)}", onclick: move |_| open.set(Some(date)),
                                                i { style: "width:{size(time):.2}rem" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if from > week_of(first) { button { class: "button second full", onclick: move |_| weeks += 26, "Show earlier weeks" } }
        } else if *view.read() == 3 {
            Compare { entries: entries.clone() }
        } else {
            section { class: "card",
                for (start, t) in periods {
                    button { key: "{start}", class: "log-period", onclick: move |_| look_for(app, training, start.format(if month { "%B %Y" } else { "%Y" }).to_string(), *only.peek()),
                        span { class: "section-head", style: "margin:0",
                            b { if month { "{start.said(\"%B %Y\")}" } else { "{start.format(\"%Y\")}" } }
                            span { class: "fine",
                                match t.count { 0 => "No activity".into(), 1 => "1 activity".into(), n => say!("{n} activities") }
                            }
                        }
                        span { class: "meter", i { style: "width:{t.moving_s / most * 100.0:.0}%" } }
                        if t.count > 0 { span { class: "muted", "{line(&t, units)}" } }
                    }
                }
            }
        }
        if let Some(day) = *open.read() {
            Sheet { title: day_name(day), onclose: move |()| open.set(None),
                div { class: "rows",
                    for a in app.activities.read().iter().filter(|a| crate::model::date_of(a) == day) {
                        crate::screens::train::ActivityRow { key: "{a.id}", activity: a.clone() }
                    }
                }
                button { class: "text-button", onclick: move |_| { open.set(None); app.open(Screen::Train); }, "All activities" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longer_days_have_larger_dots() {
        assert!(size(600.0) < size(3600.0) && size(3600.0) < size(7200.0));
        assert!(size(40_000.0) <= 2.5);
    }
}
