// SPDX-License-Identifier: Apache-2.0
//! All of it as one web page without scripts: what was done, where it led, and the values of the
//! body. It stands alone, so it can be looked at on a computer or put on a server of one's own.

use crate::{html_head, safe, sections, Input, Section};
use chrono::{Datelike as _, NaiveDate};
use paceborne_core::{
    geo::Pos,
    sport::Rate,
    track::Activity,
    units::{count, duration, Units},
};
use std::{collections::BTreeMap, fmt::Write as _};

/// More places than this make the page heavy and the small drawing no better.
const PLACES: usize = 150;
/// The side of the small drawing of a way.
const SIDE: f64 = 100.0;

pub struct Outing {
    pub activity: Activity,
    /// Where it led, as far as it may be seen. Empty when there is nothing to draw.
    pub way: Vec<Pos>,
}

fn day(a: &Activity) -> NaiveDate {
    let ms = a.start_ms + i64::from(a.offset_min) * 60_000;
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().date_naive()
}

/// Every so many places, and always the last one.
pub fn fewer(way: &[Pos]) -> Vec<Pos> {
    let every = way.len().div_ceil(PLACES).max(1);
    let mut out: Vec<Pos> = way.iter().step_by(every).copied().collect();
    if let Some(last) = way.last().filter(|l| out.last() != Some(l)) {
        out.push(*last);
    }
    out
}

fn drawing(way: &[Pos]) -> String {
    let Some(first) = way.first() else { return String::new() };
    let narrow = first.lat.to_radians().cos().max(0.01);
    let flat: Vec<(f64, f64)> = way.iter().map(|p| ((p.lon - first.lon) * narrow, first.lat - p.lat)).collect();
    let low = flat.iter().fold((f64::MAX, f64::MAX), |l, p| (l.0.min(p.0), l.1.min(p.1)));
    let high = flat.iter().fold((f64::MIN, f64::MIN), |h, p| (h.0.max(p.0), h.1.max(p.1)));
    let (wide, tall) = (high.0 - low.0, high.1 - low.1);
    let size = wide.max(tall);
    if way.len() < 2 || size <= 0.0 {
        return String::new();
    }
    let scale = (SIDE - 10.0) / size;
    let (left, top) = ((SIDE - wide * scale) / 2.0, (SIDE - tall * scale) / 2.0);
    let line: Vec<String> = flat
        .iter()
        .map(|p| format!("{:.1} {:.1}", left + (p.0 - low.0) * scale, top + (p.1 - low.1) * scale))
        .collect();
    format!(
        "<svg class=\"way\" viewBox=\"0 0 {SIDE} {SIDE}\" role=\"img\" aria-label=\"The way\"><path d=\"M{}\"/></svg>",
        line.join("L")
    )
}

fn month_name(year: i32, month: u32) -> String {
    NaiveDate::from_ymd_opt(year, month, 1).map_or(String::new(), |d| d.format("%B %Y").to_string())
}

/// A bar for each month, the empty ones too. Nothing for less than two months.
fn bars(outings: &[Outing], from: NaiveDate, to: NaiveDate) -> String {
    let mut hours = BTreeMap::<(i32, u32), f64>::new();
    let (mut year, mut month) = (from.year(), from.month());
    while (year, month) <= (to.year(), to.month()) {
        hours.insert((year, month), 0.0);
        (year, month) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    }
    for o in outings {
        let d = day(&o.activity);
        *hours.entry((d.year(), d.month())).or_default() += o.activity.summary.moving_s / 3600.0;
    }
    let most = hours.values().copied().fold(0.0, f64::max);
    if hours.len() < 2 || most <= 0.0 {
        return String::new();
    }
    let wide = 340.0 / hours.len() as f64;
    let mut out = format!(
        "<figure><figcaption>Hours of each month, at most {most:.1}</figcaption>\n<svg class=\"bars\" viewBox=\"0 0 340 78\" \
role=\"img\" aria-label=\"Hours of each month\">\n"
    );
    for (i, ((year, month), h)) in hours.iter().enumerate() {
        let high = h / most * 74.0;
        let _ = writeln!(
            out,
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{high:.1}\"><title>{}: {h:.1} h</title></rect>",
            i as f64 * wide + wide * 0.1,
            76.0 - high,
            wide * 0.8,
            month_name(*year, *month)
        );
    }
    let name = |k: Option<&(i32, u32)>| k.map_or(String::new(), |k| month_name(k.0, k.1));
    let _ = writeln!(
        out,
        "</svg>\n<p class=\"ends\"><span>{}</span><span>{}</span></p></figure>",
        name(hours.keys().next()),
        name(hours.keys().next_back())
    );
    out
}

fn facts(a: &Activity, units: Units) -> String {
    let s = &a.summary;
    let mut all = Vec::new();
    if s.meters >= 1.0 {
        all.push(units.distance_named(s.meters));
    }
    all.push(duration(s.moving_s));
    if s.meters >= 1.0 && s.moving_s >= 1.0 && a.sport.rate() != Rate::None {
        all.push(format!("{} {}", units.rate(a.sport, Some(s.meters / s.moving_s)), units.rate_name(a.sport)));
    }
    all.extend(s.ascent.filter(|m| *m >= 1.0).map(|m| format!("{} up", units.height(m))));
    all.extend(s.avg_heart.map(|h| format!("{h:.0} bpm")));
    all.join(" \u{b7} ")
}

fn sums(outings: &[Outing], units: Units) -> String {
    let sum = |f: &dyn Fn(&Activity) -> f64| outings.iter().map(|o| f(&o.activity)).sum::<f64>() + 0.0;
    let tiles = [
        ("Activities", count(outings.len() as i64)),
        ("Distance", units.distance_named(sum(&|a| a.summary.meters))),
        ("Time", duration(sum(&|a| a.summary.moving_s))),
        ("Climbed", units.height(sum(&|a| a.summary.ascent.unwrap_or(0.0)))),
    ];
    let mut out = String::from("<dl class=\"tiles\">");
    for (name, value) in tiles {
        let _ = write!(out, "<div><dt>{name}</dt><dd>{value}</dd></div>");
    }
    out + "</dl>\n"
}

/// The newest first, a part that can be closed for each year.
fn list(outings: &[Outing], units: Units) -> String {
    let mut sorted: Vec<&Outing> = outings.iter().collect();
    sorted.sort_by_key(|o| std::cmp::Reverse(o.activity.start_ms));
    let mut out = String::new();
    for (i, year) in sorted.chunk_by(|a, b| day(&a.activity).year() == day(&b.activity).year()).enumerate() {
        let _ = write!(
            out,
            "<details{}>\n<summary>{}, {} {}</summary>\n",
            if i == 0 { " open" } else { "" },
            day(&year[0].activity).year(),
            year.len(),
            if year.len() == 1 { "activity" } else { "activities" }
        );
        for month in year.chunk_by(|a, b| day(&a.activity).month() == day(&b.activity).month()) {
            let _ = writeln!(out, "<h3>{}</h3>\n<div class=\"outings\">", day(&month[0].activity).format("%B"));
            for o in month {
                let _ = writeln!(
                    out,
                    "<article>{}<div><b>{}</b><span>{}, {}</span><span>{}</span></div></article>",
                    drawing(&o.way),
                    safe(&o.activity.title()),
                    day(&o.activity).format("%a %-d %b"),
                    safe(o.activity.sport.name()),
                    facts(&o.activity, units)
                );
            }
            out.push_str("</div>\n");
        }
        out.push_str("</details>\n");
    }
    out
}

/// `values` puts the daily values and the sleep of the time on the page too.
pub fn page(input: &Input, outings: &[Outing], units: Units, values: bool) -> String {
    let mut body = String::new();
    if !outings.is_empty() {
        let _ = write!(
            body,
            "<section>\n<h2>What was done</h2>\n{}{}</section>\n",
            sums(outings, units),
            bars(outings, input.from, input.to)
        );
    }
    for section in [Section::Values, Section::Sleep].into_iter().filter(|_| values) {
        if let Some(text) = sections::write(section, input) {
            let _ = write!(body, "<section>\n<h2>{}</h2>\n{text}</section>\n", section.name());
        }
    }
    if !outings.is_empty() {
        let _ = write!(body, "<section>\n<h2>Activities</h2>\n{}</section>\n", list(outings, units));
    }
    if body.is_empty() {
        body.push_str("<p>There is nothing in this time.</p>\n");
    }
    let name = if input.person.trim().is_empty() { "Activities and health".into() } else { safe(input.person) };
    let sample = if input.sample { "<p class=\"sample\">Sample. This person is made up.</p>\n" } else { "" };
    format!(
        "{}<body>\n<header>\n<h1>{name}</h1>\n<p>{} to {}. Made on {} with Paceborne.</p>\n{sample}</header>\n{body}<footer>\n\
<p>This page loads nothing from the network and contains no scripts.</p>\n</footer>\n</body>\n</html>\n",
        html_head(&name, &format!("{}{CSS}", crate::style::CSS)),
        input.from.format("%-d %B %Y"),
        input.to.format("%-d %B %Y"),
        input.made.format("%-d %B %Y"),
    )
}

/// On top of the style for paper: a page for a screen, in the dark too.
const CSS: &str = "
:root { color-scheme: light dark; }
body { font-size: 16px; max-width: 900px; padding: 24px 16px 48px; }
.tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(140px, 1fr)); gap: 12px; margin: 12px 0; }
.tiles div { border: 1px solid #d5dae0; border-radius: 12px; padding: 12px; }
dt { color: #4b535d; font-size: 14px; } dd { margin: 0; font-size: 22px; font-weight: 700; font-variant-numeric: tabular-nums; }
svg.bars { max-width: none; } svg.bars rect { fill: #1f5f99; } .ends { display: flex; justify-content: space-between; margin: 4px 0; font-size: 14px; color: #4b535d; }
.charts svg { max-width: none; width: 100%; height: auto; }
summary { font-weight: 700; font-size: 18px; padding: 12px 0; cursor: pointer; }
.outings { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 8px 16px; margin: 8px 0 16px; }
article { display: flex; gap: 12px; align-items: center; padding: 8px 0; border-bottom: 1px solid #d5dae0; break-inside: avoid; }
article div { min-width: 0; } article b, article span { display: block; overflow-wrap: anywhere; } article span { font-size: 14px; color: #4b535d; }
svg.way { flex: none; width: 64px; height: 64px; } svg.way path { fill: none; stroke: #c2410c; stroke-width: 3; stroke-linejoin: round; stroke-linecap: round; }
@media screen and (prefers-color-scheme: dark) {
  body { background: #141210; color: #f3efe8; } h2 { border-color: #f3efe8; }
  th, dt, .small, footer, .ends, article span { color: #aaa297; } .tiles div, article, th, td, footer { border-color: #3a3530; }
  .charts svg { background: #f6f4ef; border-radius: 8px; } svg.bars rect { fill: #7db4e6; } svg.way path { stroke: #fb923c; }
}
";

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::{sport::Sport, track::Summary};

    fn outing(day: &str, name: &str, way: Vec<Pos>) -> Outing {
        let start = day.parse::<NaiveDate>().unwrap().and_hms_opt(7, 0, 0).unwrap().and_utc();
        let summary = Summary { meters: 5000.0, moving_s: 1500.0, avg_heart: Some(140.4), ..Summary::default() };
        let activity = Activity {
            sport: Sport::Run,
            name: name.into(),
            note: "a private note".into(),
            start_ms: start.timestamp_millis(),
            summary,
            ..Activity::default()
        };
        Outing { activity, way }
    }

    fn input<'a>() -> Input<'a> {
        let date = |t: &str| t.parse().unwrap();
        Input {
            from: date("2025-12-01"),
            to: date("2026-02-28"),
            made: date("2026-03-01"),
            person: "Mara <Sample>",
            histories: &[],
            nights: &[],
            entries: &[],
            medicines: &[],
            records: &[],
            sample: false,
        }
    }

    #[test]
    fn a_page_of_two_years() {
        let way = vec![Pos::new(53.0, -6.0), Pos::new(53.01, -6.0), Pos::new(53.01, -6.01)];
        let all = [
            outing("2025-12-30", "Old <year>", Vec::new()),
            outing("2026-01-02", "New year", way),
            outing("2026-02-02", "", Vec::new()),
        ];
        let page = page(&input(), &all, Units::Metric, true);
        let time = paceborne_core::units::duration(4500.0);
        for text in ["Mara &lt;Sample&gt;", "Old &lt;year&gt;", "15.00 km", &time, "5:00 /km", "140 bpm", "Morning run"]
        {
            assert!(page.contains(text), "{text}");
        }
        for text in ["<script", "a private note", "NaN", "http:", "https:"] {
            assert!(!page.contains(text), "{text}");
        }
        let at = |text: &str| page.find(text).unwrap();
        assert!(at("Morning run") < at("New year") && at("New year") < at("Old &lt;year"));
        assert_eq!((page.matches("<details").count(), page.matches("<details open>").count()), (2, 1));
        assert_eq!((page.matches("<rect").count(), page.matches("class=\"way\"").count()), (3, 1));
    }

    #[test]
    fn long_ways_get_shorter_and_keep_their_end() {
        let way: Vec<Pos> = (0..4001).map(|i| Pos::new(53.0 + f64::from(i) * 1e-5, -6.0)).collect();
        let less = fewer(&way);
        assert!(less.len() <= PLACES + 1 && less.last() == way.last() && less.first() == way.first());
        assert_eq!(fewer(&way[..3]).len(), 3);
        assert!(fewer(&[]).is_empty() && drawing(&way[..1]).is_empty());
    }

    #[test]
    fn nothing_is_said_plainly() {
        assert!(page(&input(), &[], Units::Metric, true).contains("There is nothing in this time."));
    }
}
