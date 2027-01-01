// SPDX-License-Identifier: Apache-2.0
//! The parts that the person wrote down. Free notes are private and stay out of the report.

use crate::{chart, safe, sections::table, Input};
use paceborne_core::units::counted;
use paceborne_diary::{
    cycle,
    glucose::{self, Moment, Range},
    medicine::{self, Due, Medicine, Rhythm},
    mood, pressure,
    record::{Record, What},
    Entry, Item,
};
use paceborne_health::{stats, Numbers};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Newest rows of a long list. The charts show all of it.
const MOST: usize = 60;

fn within<'a>(i: &Input<'a>) -> impl Iterator<Item = &'a Entry> {
    let (from, to, entries) = (i.from, i.to, i.entries);
    entries.iter().filter(move |e| (from..=to).contains(&e.day()))
}

fn when(e: &Entry) -> String {
    format!("{} {:02}:{:02}", e.day(), e.clock() / 60, e.clock() % 60)
}

/// The newest first, and a line when some were left out.
fn list(head: &[&str], numbers: usize, mut rows: Vec<(i64, Vec<String>)>) -> String {
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    let all = rows.len();
    let shown: Vec<Vec<String>> = rows.into_iter().take(MOST).map(|r| r.1).collect();
    let mut out = table(head, numbers, &shown);
    if all > MOST {
        let _ = writeln!(out, "<p class=\"small\">The newest {MOST} of {all} readings.</p>");
    }
    out
}

fn daily(values: impl Iterator<Item = (chrono::NaiveDate, f64)>) -> Numbers {
    let mut all: BTreeMap<_, Vec<f64>> = BTreeMap::new();
    for (day, v) in values {
        all.entry(day).or_default().push(v);
    }
    all.into_iter().filter_map(|(d, v)| Some((d, stats::mean(&v)?))).collect()
}

pub fn pressure(i: &Input) -> Option<String> {
    let all: Vec<_> = within(i)
        .filter_map(|e| match &e.item {
            Item::Pressure(p) => Some((e, *p)),
            _ => None,
        })
        .collect();
    if all.is_empty() {
        return None;
    }
    let mean = |f: fn(&pressure::Pressure) -> f64| stats::mean(&all.iter().map(|a| f(&a.1)).collect::<Vec<_>>());
    let (upper, lower) = (mean(|p| p.upper)?, mean(|p| p.lower)?);
    let mut out =
        format!("<p>Mean of {}: {upper:.0} / {lower:.0} mmHg.</p>\n", counted(all.len(), "reading", "readings"));
    if let Some(week) = pressure::week(i.entries, i.to) {
        let class = week.class.map_or(String::new(), |c| {
            format!(" Class for home values of the European Society of Cardiology, 2024: {}.", c.name().to_lowercase())
        });
        let _ = writeln!(
            out,
            "<p>Last seven days, {} on {}: {:.0} / {:.0} mmHg.{class}</p>",
            counted(week.readings, "reading", "readings"),
            counted(week.days, "day", "days"),
            week.upper,
            week.lower
        );
    }
    out.push_str("<div class=\"charts\">\n");
    for (name, f) in [("Upper value", (|p| p.upper) as fn(&pressure::Pressure) -> f64), ("Lower value", |p| p.lower)] {
        let days = daily(all.iter().map(|(e, p)| (e.day(), f(p))));
        out.push_str(&chart::line(name, "mmHg", &days, i.from, i.to, None));
    }
    out.push_str("</div>\n");
    let rows = all.iter().map(|(e, p)| {
        let pulse = p.pulse.map_or(String::new(), |b| b.to_string());
        (e.at_ms, vec![when(e), format!("{:.0} / {:.0}", p.upper, p.lower), pulse])
    });
    out.push_str(&list(&["Time", "mmHg", "Pulse"], 1, rows.collect()));
    Some(out)
}

pub fn glucose(i: &Input) -> Option<String> {
    let all: Vec<_> = within(i)
        .filter_map(|e| match &e.item {
            Item::Glucose(g) => Some((e, *g)),
            _ => None,
        })
        .collect();
    let range = Range::default();
    let mut rows = Vec::new();
    for moment in Moment::ALL {
        let mine: Vec<f64> = all.iter().filter(|a| a.1.moment == moment).map(|a| a.1.mmol).collect();
        let Some(s) = glucose::shares(&mine, range) else { continue };
        let percent = |v: f64| format!("{:.0}%", v * 100.0);
        rows.push(vec![
            moment.name().to_string(),
            s.count.to_string(),
            format!("{:.1} mmol/l ({:.0} mg/dl)", s.mean, s.mean * glucose::MG),
            percent(s.below),
            percent(s.within),
            percent(s.above),
        ]);
    }
    if rows.is_empty() {
        return None;
    }
    let mut out = table(&["When", "Readings", "Mean", "Below", "In range", "Above"], 1, &rows);
    let _ = writeln!(
        out,
        "<p class=\"small\">The range here is {} to {} mmol/l, the one that a consensus of 2019 names for most adults with \
         diabetes. Single readings show only their own moment.</p>",
        range.low, range.high
    );
    out.push_str(&chart::line(
        "Mean of the day",
        "mmol/l",
        &daily(all.iter().map(|(e, g)| (e.day(), g.mmol))),
        i.from,
        i.to,
        None,
    ));
    let rows = all.iter().map(|(e, g)| (e.at_ms, vec![when(e), g.moment.name().into(), format!("{:.1}", g.mmol)]));
    out.push_str(&list(&["Time", "When", "mmol/l"], 2, rows.collect()));
    Some(out)
}

pub fn symptoms(i: &Input) -> Option<String> {
    // Days, strongest, first and last day.
    let mut all: BTreeMap<&str, BTreeMap<chrono::NaiveDate, u8>> = BTreeMap::new();
    for e in within(i) {
        if let Item::Symptom(s) = &e.item {
            let day = all.entry(&s.name).or_default().entry(e.day()).or_default();
            *day = (*day).max(s.strength);
        }
    }
    let mut rows: Vec<_> = all.into_iter().collect();
    rows.sort_by_key(|(name, days)| (std::cmp::Reverse(days.len()), *name));
    let rows: Vec<Vec<String>> = rows
        .iter()
        .filter_map(|(name, days)| {
            let word = ["", "mild", "clear", "strong"][usize::from(*days.values().max()?).min(3)];
            let ends = (days.keys().next()?, days.keys().last()?);
            Some(vec![name.to_string(), word.into(), ends.0.to_string(), ends.1.to_string(), days.len().to_string()])
        })
        .collect();
    let mut out = String::new();
    if !rows.is_empty() {
        out.push_str(&table(&["Symptom", "Strongest", "First day", "Last day", "Days"], 4, &rows));
    }
    let moods: Numbers =
        mood::by_day(i.entries, false).into_iter().filter(|(d, _)| (i.from..=i.to).contains(d)).collect();
    if !moods.is_empty() {
        let mean = stats::mean(&moods.values().copied().collect::<Vec<_>>())?;
        let _ = writeln!(
            out,
            "<p>Mood on {}, mean {mean:.1} on a scale of 1 to 5.</p>",
            counted(moods.len(), "day", "days")
        );
        out.push_str(&chart::line("Mood", "1 to 5", &moods, i.from, i.to, None));
    }
    (!out.is_empty()).then_some(out)
}

pub fn cycle(i: &Input) -> Option<String> {
    let periods: Vec<_> =
        cycle::periods(&cycle::flows(i.entries)).into_iter().filter(|p| (i.from..=i.to).contains(&p.start)).collect();
    if periods.is_empty() {
        return None;
    }
    let rows: Vec<Vec<String>> = periods
        .iter()
        .enumerate()
        .map(|(n, p)| {
            let next = periods.get(n + 1).map_or("".into(), |q| (q.start - p.start).num_days().to_string());
            vec![p.start.to_string(), p.end.to_string(), p.days().to_string(), next]
        })
        .collect();
    Some(table(&["First day", "Last day", "Days", "Days to the next one"], 2, &rows))
}

fn rhythm(m: &Medicine) -> String {
    let mut out = match &m.rhythm {
        Rhythm::Daily => "Every day".to_string(),
        Rhythm::Weekdays(days) => days.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(", "),
        Rhythm::Every(n) => format!("Every {n} days"),
        Rhythm::Cycle { on, off } => format!("{on} days with, {off} without"),
        Rhythm::AsNeeded => return "As needed".into(),
    };
    for t in &m.times {
        let _ = write!(out, " {:02}:{:02}", t / 60, t % 60);
    }
    out
}

pub fn medicines(i: &Input) -> Option<String> {
    let rows: Vec<Vec<String>> = i
        .medicines
        .iter()
        .filter(|m| m.from <= i.to && m.to.is_none_or(|t| t >= i.from))
        .map(|m| {
            let end = Due { day: i.to.min(m.to.unwrap_or(i.to)), minute: 1440 };
            let kept = medicine::kept(m, i.entries, i.from, end);
            let taken = if m.rhythm == Rhythm::AsNeeded {
                let n = within(i).filter(|e| matches!(&e.item, Item::Dose(d) if d.medicine == m.id && d.taken)).count();
                format!("{n} times")
            } else if m.times.is_empty() {
                "Not planned here".into()
            } else {
                format!("{} of {}", kept.taken, kept.planned)
            };
            let since = m.to.map_or(format!("since {}", m.from), |t| format!("{} to {t}", m.from));
            vec![m.name.clone(), m.dose.clone(), rhythm(m), since, taken]
        })
        .collect();
    if rows.is_empty() {
        return None;
    }
    let mut out = table(&["Medicine", "Dose", "When", "Time", "Marked as taken"], 4, &rows);
    out.push_str("<p class=\"small\">As the person typed it in. It is not a prescription.</p>\n");
    Some(out)
}

fn detail(r: &Record) -> String {
    let (words, day): (Vec<&str>, String) = match &r.what {
        What::Vaccination { dose, product, lot, again } => {
            (vec![dose, product, lot], again.map_or(String::new(), |d| format!("next one {d}")))
        }
        What::Allergy { reaction } => (vec![reaction], String::new()),
        What::Condition { until } => (vec![], until.map_or(String::new(), |d| format!("until {d}"))),
        What::Visit { with, .. } => (vec![with], String::new()),
        What::Lab { low, high, .. } => {
            let range = match (low, high) {
                (Some(l), Some(h)) => format!(" ({l} to {h})"),
                (Some(l), None) => format!(" (from {l})"),
                (None, Some(h)) => format!(" (up to {h})"),
                _ => String::new(),
            };
            (vec![], r.lab_text().unwrap_or_default() + &range)
        }
        What::Operation | What::Contact { .. } | What::Other => (vec![], String::new()),
    };
    words.into_iter().chain([day.as_str(), r.note.as_str()]).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
}

/// Allergies, vaccinations and conditions are always there. The rest only when it happened in the
/// time of the report. Phone numbers of other people never are.
pub fn records(i: &Input) -> Option<String> {
    let mut groups: BTreeMap<&str, Vec<&Record>> = BTreeMap::new();
    for r in i.records {
        let always = matches!(r.what, What::Allergy { .. } | What::Vaccination { .. } | What::Condition { .. });
        let in_time = r.day.is_none_or(|d| (i.from..=i.to).contains(&d));
        if !matches!(r.what, What::Contact { .. }) && (always || in_time) {
            groups.entry(r.group()).or_default().push(r);
        }
    }
    let mut out = String::new();
    for (name, mut list) in groups {
        list.sort_by_key(|r| std::cmp::Reverse(r.day));
        let rows: Vec<Vec<String>> = list
            .iter()
            .map(|r| vec![r.title.clone(), r.day.map_or(String::new(), |d| d.to_string()), detail(r)])
            .collect();
        let _ = write!(out, "<h3>{}</h3>\n{}", safe(name), table(&["", "Day", ""], 3, &rows));
    }
    (!out.is_empty()).then_some(out)
}
