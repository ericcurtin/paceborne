// SPDX-License-Identifier: Apache-2.0
//! Any two spans of days side by side.

use crate::{
    model::{today, use_view, App},
    ui::parts::Segments,
};
use chrono::{Datelike, Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_core::units::{count, duration};
use paceborne_train::totals::{sum, Entry, Totals};
use paceborne_words::{chosen, rsx, say, Dated, Lang};

type Span = (NaiveDate, NaiveDate);

/// The four ready choices: this span and the one it is held against, both with their last days.
fn ready(choice: usize, now: NaiveDate) -> (Span, Span) {
    let back = |d: NaiveDate, days: u64| d - Days::new(days);
    let year_ago = |d: NaiveDate| d.with_year(d.year() - 1).unwrap_or_else(|| back(d, 366));
    match choice {
        0 => ((back(now, 27), now), (back(now, 55), back(now, 28))),
        1 => ((back(now, 90), now), (back(now, 181), back(now, 91))),
        _ => {
            let first = now.with_ordinal(1).unwrap_or(now);
            ((first, now), (year_ago(first), year_ago(now)))
        }
    }
}

/// The change in percent, or a dash when there was nothing before.
fn change(now: f64, before: f64) -> String {
    if before <= 0.0 {
        return "\u{2013}".into();
    }
    match ((now / before - 1.0) * 100.0).round() as i64 {
        0 => "same".into(),
        n if n > 0 => say!("+{} %", count(n)),
        n => say!("\u{2212}{} %", -n),
    }
}

#[component]
pub fn Compare(entries: Vec<Entry>) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let mut choice = use_view("choice", || 0usize);
    let mut spans = use_view("spans", || ready(0, today()));
    let ((from, to), (old_from, old_to)) = *spans.read();
    let of = |from: NaiveDate, to: NaiveDate| sum(entries.iter().filter(|e| (from..=to).contains(&e.day)));
    let (now, before) = (of(from, to), of(old_from, old_to));
    let days = |from: NaiveDate, to: NaiveDate| (to - from).num_days() + 1;
    let mut rows: Vec<(&str, String, String, String)> = Vec::new();
    let mut row = |name, value: fn(&Totals) -> f64, text: &dyn Fn(f64) -> String| {
        let (a, b) = (value(&now), value(&before));
        if a > 0.0 || b > 0.0 {
            rows.push((name, text(a), text(b), change(a, b)));
        }
    };
    row("Activities", |t| f64::from(t.count), &|v| format!("{v:.0}"));
    row("Active days", |t| f64::from(t.days), &|v| format!("{v:.0}"));
    row("Distance", |t| t.meters, &|v| units.distance_named(v));
    row("Time", |t| t.moving_s, &duration);
    row("Climbed", |t| t.ascent, &|v| units.height(v));
    row("Energy, kcal", |t| t.kcal, &|v| count(v.round() as i64));
    row("Effort", |t| t.effort, &|v| count(v.round() as i64));
    row("Intensity minutes", |t| t.intensity, &|v| format!("{v:.0}"));
    let mut set = move |change: &dyn Fn(&mut (Span, Span), NaiveDate), text: String| {
        if let Ok(day) = text.parse::<NaiveDate>() {
            change(&mut spans.write(), day);
        }
    };
    // "Dates" alone is the fruit in the lists of the other languages.
    let dates = if chosen() == Lang::English { "Dates" } else { "Start and end" };
    rsx! {
        section { class: "card form",
            Segments { label: "Spans", options: vec!["4 weeks".into(), "3 months".into(), "This year".into(), dates.into()], chosen: *choice.read(), onchange: move |i| {
                choice.set(i);
                if i < 3 { spans.set(ready(i, today())); }
            } }
            if *choice.read() == 3 {
                div { class: "pair",
                    label { class: "field", span { "From" } input { r#type: "date", value: "{from}", onchange: move |e| set(&|s, d| s.0.0 = d, e.value()) } }
                    label { class: "field", span { "To" } input { r#type: "date", value: "{to}", onchange: move |e| set(&|s, d| s.0.1 = d, e.value()) } }
                }
                div { class: "pair",
                    label { class: "field", span { "Against, from" } input { r#type: "date", value: "{old_from}", onchange: move |e| set(&|s, d| s.1.0 = d, e.value()) } }
                    label { class: "field", span { "To" } input { r#type: "date", value: "{old_to}", onchange: move |e| set(&|s, d| s.1.1 = d, e.value()) } }
                }
            }
            if from > to || old_from > old_to {
                p { role: "alert", "A span ends before it begins." }
            } else if rows.is_empty() {
                p { "There is no activity in either span." }
            } else {
                div { style: "overflow-x:auto",
                    table { class: "plain",
                        thead { tr {
                            th { scope: "col", "" }
                            th { scope: "col", "{from.said(\"%-d %b\")} to {to.said(\"%-d %b %Y\")}" }
                            th { scope: "col", "{old_from.said(\"%-d %b\")} to {old_to.said(\"%-d %b %Y\")}" }
                        } }
                        tbody {
                            for (name, a, b, change) in rows {
                                tr { key: "{name}", th { scope: "row", "{name}" } td { "{a}" small { "{change}" } } td { "{b}" } }
                            }
                        }
                    }
                }
                if days(from, to) != days(old_from, old_to) {
                    p { class: "fine", "The spans are not equally long: {days(from, to)} and {days(old_from, old_to)} days." }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_spans_are_equally_long() {
        let now: NaiveDate = "2028-02-29".parse().unwrap();
        for choice in 0..2 {
            let ((a, b), (c, d)) = ready(choice, now);
            assert_eq!((b, b - a, d + Days::new(1)), (now, d - c, a));
        }
        let ((a, _), (c, d)) = ready(2, now);
        assert_eq!([a, c, d].map(|d| d.to_string()), ["2028-01-01", "2027-01-01", "2027-02-28"]);
    }

    #[test]
    fn changes_in_words() {
        assert_eq!(change(110.0, 100.0), "+10 %");
        assert_eq!(change(50.0, 100.0), "\u{2212}50 %");
        assert_eq!((change(100.1, 100.0), change(5.0, 0.0)), ("same".into(), "\u{2013}".into()));
    }
}
