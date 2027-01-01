// SPDX-License-Identifier: Apache-2.0
//! The parts about the body: daily values and sleep. The diary has its own file.

use crate::{chart, diary, safe, Input, Section};
use chrono::NaiveDate;
use paceborne_core::units::counted;
use paceborne_health::{
    change, origin_name, stats,
    usual::{write as value, Usual},
    History, Kind, Numbers, StageKind,
};
use std::fmt::Write as _;

/// Nothing when there is no data for it.
pub fn write(section: Section, i: &Input) -> Option<String> {
    match section {
        Section::Values => values(i),
        Section::Sleep => sleep(i),
        Section::Pressure => diary::pressure(i),
        Section::Glucose => diary::glucose(i),
        Section::Symptoms => diary::symptoms(i),
        Section::Cycle => diary::cycle(i),
        Section::Medicines => diary::medicines(i),
        Section::Records => diary::records(i),
    }
}

/// A table with escaped text. Columns from `numbers` on stand at the right.
pub fn table(head: &[&str], numbers: usize, rows: &[Vec<String>]) -> String {
    let cell = |tag: &str, i: usize, text: &str| {
        let class = if i >= numbers { " class=\"n\"" } else { "" };
        format!("<{tag}{class}>{}</{tag}>", safe(text))
    };
    // A short table stays on one page.
    let class = if rows.len() <= 12 { " class=\"short\"" } else { "" };
    let mut out = format!("<table{class}>\n<thead><tr>");
    out.extend(head.iter().enumerate().map(|(i, t)| cell("th", i, t)));
    out.push_str("</tr></thead>\n<tbody>\n");
    for row in rows {
        out.push_str("<tr>");
        out.extend(row.iter().enumerate().map(|(i, t)| cell("td", i, t)));
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody>\n</table>\n");
    out
}

/// These are worked out by devices and not measured.
fn is_estimate(kind: Kind) -> bool {
    matches!(kind, Kind::Vo2Max | Kind::BodyFat | Kind::Energy | Kind::ActiveEnergy | Kind::Distance)
}

/// The change over the whole time, or a dash when there is none that one can be sure of.
fn moved(kind: Kind, days: &Numbers, from: NaiveDate, to: NaiveDate) -> String {
    match change::change(days, from, to) {
        Err(_) => "too few days".into(),
        Ok(c) if !c.sure => "no clear change".into(),
        Ok(c) => format!("{}{}", if c.whole > 0.0 { "+" } else { "" }, value(kind, c.whole)),
    }
}

fn cut(history: &History, i: &Input) -> Numbers {
    history.numbers().range(i.from..=i.to).map(|(d, v)| (*d, *v)).collect()
}

fn values(i: &Input) -> Option<String> {
    let (mut rows, mut charts, mut origins) = (Vec::new(), String::new(), Vec::new());
    for h in i.histories {
        // Two numbers belong together there, and food is a diary.
        if matches!(h.kind, Kind::BloodPressure | Kind::Glucose | Kind::Food) {
            continue;
        }
        let days = cut(h, i);
        let all: Vec<f64> = days.values().copied().collect();
        let Some(mean) = stats::mean(&all) else { continue };
        let usual = Usual::from_values(h.kind, &all).ok();
        let name = if is_estimate(h.kind) { format!("{} (estimate)", h.kind.name()) } else { h.kind.name().into() };
        rows.push(vec![
            name,
            days.len().to_string(),
            value(h.kind, mean),
            usual.map_or("too few days".into(), |u| format!("{} to {}", value(h.kind, u.low), value(h.kind, u.high))),
            moved(h.kind, &days, i.from, i.to),
        ]);
        let band = usual.map(|u| (u.low, u.high));
        charts.push_str(&chart::line(h.kind.name(), h.kind.unit(), &days, i.from, i.to, band));
        let shown = History { kind: h.kind, days: h.days.range(i.from..=i.to).map(|(d, v)| (*d, v.clone())).collect() };
        for name in shown.origins().iter().map(|o| origin_name(o)) {
            if !origins.contains(&name) {
                origins.push(name);
            }
        }
    }
    if rows.is_empty() {
        return None;
    }
    let mut out = table(&["Value", "Days", "Mean", "Usual", "Change in this time"], 1, &rows);
    out.push_str("<p class=\"small\">The band in the charts is the usual range. A gap is a time without values.</p>\n");
    let _ = writeln!(out, "<div class=\"charts\">\n{charts}</div>");
    if !origins.is_empty() {
        let _ = writeln!(out, "<p class=\"small\">Sources: {}.</p>", safe(&origins.join(", ")));
    }
    Some(out)
}

pub fn hours(minutes: f64) -> String {
    let m = minutes.max(0.0).round() as u32;
    format!("{} h {:02} min", m / 60, m % 60)
}

fn sleep(i: &Input) -> Option<String> {
    let nights: Vec<_> = i.nights.iter().filter(|n| (i.from..=i.to).contains(&n.day)).collect();
    let asleep: Numbers = nights.iter().map(|n| (n.day, n.asleep() / 60.0)).collect();
    let all: Vec<f64> = nights.iter().map(|n| n.asleep()).collect();
    let mean = stats::mean(&all)?;
    let clock = |f: &dyn Fn(usize) -> f64| {
        let list: Vec<f64> = (0..nights.len()).map(f).collect();
        stats::clock_mean(&list).map_or("not clear".into(), |m| {
            let m = m.round() as u32 % 1440;
            format!("{:02}:{:02}", m / 60, m % 60)
        })
    };
    let mut rows = vec![
        vec!["Nights with a record".to_string(), nights.len().to_string()],
        vec!["Asleep, mean".into(), hours(mean)],
        vec!["To bed, mean".into(), clock(&|n| nights[n].bed_clock())],
        vec!["Up, mean".into(), clock(&|n| nights[n].wake_clock())],
        vec!["Nights below 6 hours".into(), all.iter().filter(|m| **m < 360.0).count().to_string()],
    ];
    let mut some = |name: &str, list: Vec<f64>, text: &dyn Fn(f64) -> String| {
        if let Some(m) = stats::mean(&list) {
            rows.push(vec![format!("{name}, {}", counted(list.len(), "night", "nights")), text(m)]);
        }
    };
    let percent = |v: f64| format!("{:.0}%", v * 100.0);
    some("Awake after falling asleep", nights.iter().filter_map(|n| n.awake_after()).collect(), &hours);
    for (kind, name) in [(StageKind::Deep, "Deep sleep (estimate)"), (StageKind::Rem, "REM sleep (estimate)")] {
        some(name, nights.iter().filter_map(|n| n.share(kind)).collect(), &percent);
    }
    let mut out = table(&["Value", "In this time"], 1, &rows);
    out.push_str(&chart::line("Asleep", "hours", &asleep, i.from, i.to, None));
    out.push_str(
        "<p class=\"small\">A device on the wrist tells sleep from the pulse and from movement. It often takes lying still \
         for sleep, and its stages are only roughly right.</p>\n",
    );
    Some(out)
}
