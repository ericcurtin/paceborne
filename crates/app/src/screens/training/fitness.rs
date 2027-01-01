// SPDX-License-Identifier: Apache-2.0
use super::{
    curves::{ticks, Curves, Series},
    parts::{Nothing, Why, Working},
    Training,
};
use crate::{
    model::{today, use_view, week_of},
    ui::{
        charts::{Bar, Bars},
        icons::Icon,
        parts::{Empty, Head, Segments, Stat},
    },
};
use chrono::{Datelike as _, Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_train::{
    effort::Method,
    fitness::{self, balance, curve, form_word},
    insight,
};

/// The first days of months, or of weeks when there are few of them, as names below a chart.
pub fn date_marks(from: NaiveDate, days: usize) -> Vec<(usize, String)> {
    let all = (0..days).map(|i| (i, from + Days::new(i as u64)));
    if days < 70 {
        let mondays: Vec<_> = all.filter(|(_, d)| d.weekday().num_days_from_monday() == 0).collect();
        let each = mondays.len().div_ceil(4).max(1);
        return mondays.into_iter().step_by(each).map(|(i, d)| (i, d.format("%-d %b").to_string())).collect();
    }
    let months: Vec<_> = all.filter(|(_, d)| d.day() == 1).collect();
    let each = months.len().div_ceil(5).max(1);
    months.into_iter().step_by(each).map(|(i, d)| (i, d.format("%b").to_string())).collect()
}

#[component]
pub fn Fitness() -> Element {
    let training = use_context::<Training>();
    let mut span = use_view("span", || 1usize);
    let now = today();
    let all = training.all.read();
    let loads = insight::loads(&all);
    let Some(first) = loads.keys().next().copied() else {
        return rsx! {
            Head { title: "Fitness and form" }
            Working {}
            Nothing { div { class: "card",
                Empty { icon: Icon::Pulse, title: "Nothing to go by yet",
                    text: "Every activity counts here: by its heart rate, its power or its pace, or by your word on how hard it felt." }
            } }
        };
    };
    let days = [42u64, 91, 365][*span.read()];
    // Two weeks at least, or there would be no line yet.
    let from = (now - Days::new(days)).max(first).min(now - Days::new(13));
    // A look ahead is only as good as the plan, so it stays short.
    let course = training.course.read();
    let planned = course.plan.as_ref().map(|p| p.loads()).unwrap_or_default();
    let to = planned.keys().next_back().map_or(now, |last| (*last).min(now + Days::new(days / 3)).max(now));
    let days = curve(&loads, &planned, from, to, now);
    let at = days.iter().position(|d| d.day == now).unwrap_or(days.len().saturating_sub(1));
    let high = days.iter().map(|d| d.fitness.max(d.fatigue)).fold(10.0, f64::max);
    let grid = ticks(0.0, high).into_iter().map(|v| (v, format!("{v:.0}"))).collect::<Vec<_>>();
    let series = |name: &str, tone, value: fn(&fitness::Day) -> f64| Series {
        name: name.into(),
        tone,
        values: days.iter().map(|d| Some(value(d))).collect(),
        texts: days.iter().map(|d| format!("{:.0}", value(d))).collect(),
    };
    let names: Vec<String> = days.iter().map(|d| d.day.format("%-d %B").to_string()).collect();
    let marks = date_marks(from, days.len());
    let form =
        vec![Series { texts: days.iter().map(|d| signed(d.form)).collect(), ..series("Form", "one", |d| d.form) }];
    let lines = vec![series("Fitness", "one", |d| d.fitness), series("Fatigue", "two", |d| d.fatigue)];
    let (deep, tall) = days.iter().fold((0.0f64, 0.0f64), |(a, b), d| (a.min(d.form), b.max(d.form)));
    let form_grid = ticks(deep.min(-5.0), tall.max(5.0)).into_iter().map(|v| (v, signed(v))).collect::<Vec<_>>();
    let state = days.get(at).copied();
    let load = balance(&loads, now);
    let monday = week_of(now);
    let weeks: Vec<Bar> = (0..12u64)
        .rev()
        .map(|back| {
            let start = monday - Days::new(back * 7);
            let value = loads.range(start..start + Days::new(7)).map(|(_, l)| l).sum::<f64>() + 0.0;
            Bar {
                value,
                label: if back % 3 == 0 { start.format("%-d %b").to_string() } else { String::new() },
                text: format!("{value:.0}"),
                strong: back == 0,
            }
        })
        .collect();
    let range = fitness::week_range(&loads, monday);
    let lately: Vec<Method> =
        all.iter().filter(|i| i.entry.day + Days::new(42) > now).filter_map(|i| Some(i.effort?.method)).collect();
    let guessed = lately.iter().filter(|m| **m == Method::Sport).count();
    let guesses = match (guessed, lately.len()) {
        (1, 1) => "The effort of your activity is guessed from the sport and the time.".to_string(),
        (a, b) => format!("Effort guessed from the sport and the time: {a} of {b} activities of the last six weeks."),
    };
    rsx! {
        Head { title: "Fitness and form" }
        Working {}
        if let Some(d) = state {
            section { class: "card",
                div {
                    p { class: "muted", "Today" }
                    p { class: "big", "{form_word(&d)}" }
                }
                dl { class: "stats three",
                    Stat { name: "Fitness", value: "{d.fitness:.0}" }
                    Stat { name: "Fatigue", value: "{d.fatigue:.0}" }
                    Stat { name: "Form", value: signed(d.form) }
                }
                if d.settling {
                    p { class: "fine", "These numbers grow from nothing over about six weeks, so early ones look too low. Older activities that you bring in count too." }
                } else {
                    p { class: "fine", "Fitness is what the last six weeks left in you, fatigue the last week. Form is their difference on the evening before: well above zero you are rested, far below you are tired." }
                }
                if guessed * 4 > lately.len() {
                    p { class: "fine", "{guesses} Nothing told how hard it was." }
                }
            }
        }
        section { class: "card",
            Segments { label: "Time", options: vec!["6 weeks".into(), "3 months".into(), "1 year".into()], chosen: *span.read(), onchange: move |i| span.set(i) }
            // A key only counts at the root of a template.
            {rsx! { Curves { key: "lines-{span}", label: "Fitness and fatigue by day", series: lines, names: names.clone(), marks: marks.clone(), grid, ahead: (to > now).then_some(at), start: at } }}
            h2 { "Form" }
            {rsx! { Curves { key: "form-{span}", label: "Form by day", series: form, names, marks, grid: form_grid, ahead: (to > now).then_some(at), start: at, height: 110 } }}
            if to > now { p { class: "fine", "Dashed: what your plan would bring." } }
            Why { topic: "fitness" }
        }
        section { class: "card",
            h2 { "Training load" }
            dl { class: "stats",
                Stat { name: "Last 7 days", value: "{load.week:.0}" }
                Stat { name: "Usual week", value: "{load.usual:.0}" }
                if let Some((low, high)) = range { Stat { name: "Range for this week", value: "{low:.0} to {high:.0}" } }
            }
            p { "{load.trend.text()}" }
            if let Some(v) = fitness::sameness(&loads, now) { p { "{fitness::sameness_text(v)}" } }
            Bars { bars: weeks, height: 96, goal: range.map(|r| r.1) }
            if range.is_some() { p { class: "fine", "The dashed line is the upper end of the range for this week." } }
            Why { topic: "load-balance" }
            Why { topic: "effort", text: "What an effort score is" }
        }
    }
}

/// With its sign, but zero is only zero.
pub fn signed(v: f64) -> String {
    let v = v.round();
    match v as i64 {
        0 => "0".into(),
        n if n < 0 => format!("\u{2212}{}", -n),
        n => format!("+{n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_below_a_chart_are_few() {
        let from: NaiveDate = "2026-01-05".parse().unwrap();
        assert_eq!(date_marks(from, 42).len(), 3);
        assert_eq!(date_marks(from, 91)[0], (27, "Feb".into()));
        assert!(date_marks(from, 366).len() <= 5);
    }
}
