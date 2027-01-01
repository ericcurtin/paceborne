// SPDX-License-Identifier: Apache-2.0
//! One line over the days, with the usual range as a band behind it. Days without a value are gaps.

use chrono::NaiveDate;
use paceborne_health::Numbers;
use std::fmt::Write as _;

const WIDTH: f64 = 340.0;
const HEIGHT: f64 = 120.0;
const LEFT: f64 = 38.0;
const RIGHT: f64 = 6.0;
const TOP: f64 = 8.0;
const BOTTOM: f64 = 18.0;
/// More days than this without a value break the line.
const GAP: i64 = 4;

/// A round step so that there are two to five lines.
fn step(range: f64) -> f64 {
    let ten = 10f64.powf((range / 3.0).log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|f| f * ten).find(|s| range / s <= 4.5).unwrap_or(range)
}

pub fn line(
    title: &str,
    unit: &str,
    values: &Numbers,
    from: NaiveDate,
    to: NaiveDate,
    usual: Option<(f64, f64)>,
) -> String {
    let days = (to - from).num_days().max(1) as f64;
    let shown: Vec<(f64, f64)> =
        values.range(from..=to).map(|(d, v)| ((*d - from).num_days() as f64, *v)).filter(|p| p.1.is_finite()).collect();
    let band = usual.into_iter().flat_map(|u| [u.0, u.1]);
    let (low, high) =
        shown.iter().map(|p| p.1).chain(band).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
    // Fewer look like an empty picture.
    if shown.len() < 4 {
        return String::new();
    }
    let grid = step((high - low).max(high.abs() * 0.02).max(0.5));
    let (low, high) =
        ((low / grid).floor() * grid, ((high / grid).ceil() * grid).max((low / grid).floor() * grid + grid));
    let x = |d: f64| LEFT + d / days * (WIDTH - LEFT - RIGHT);
    let y = |v: f64| TOP + (high - v) / (high - low) * (HEIGHT - TOP - BOTTOM);
    let title = crate::safe(title);
    let unit = if unit.is_empty() { String::new() } else { format!(", {}", crate::safe(unit)) };
    let mut out = format!(
        "<figure><figcaption>{title}{unit}</figcaption>\n<svg viewBox=\"0 0 {WIDTH} {HEIGHT}\" role=\"img\" \
aria-label=\"{title}\" font-family=\"system-ui, sans-serif\" font-size=\"9\" fill=\"#4b535d\">\n"
    );
    if let Some((l, h)) = usual {
        let (l, h) = (l.max(low), h.min(high));
        let _ = writeln!(
            out,
            "<rect x=\"{LEFT}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#dfe9f3\"/>",
            y(h),
            WIDTH - LEFT - RIGHT,
            (y(l) - y(h)).max(0.0)
        );
    }
    let digits = if grid >= 1.0 { 0 } else { 1 };
    for i in 0..=((high - low) / grid).round() as u32 {
        let v = low + grid * f64::from(i);
        let _ = writeln!(
            out,
            "<path d=\"M{LEFT} {0:.1}H{1}\" stroke=\"#d5dae0\" stroke-width=\"0.6\"/><text x=\"{2}\" y=\"{3:.1}\" \
text-anchor=\"end\">{v:.digits$}</text>",
            y(v),
            WIDTH - RIGHT,
            LEFT - 5.0,
            y(v) + 3.0
        );
    }
    let (mut path, mut last): (String, Option<f64>) = (String::new(), None);
    let mut dots = String::new();
    for (i, (d, v)) in shown.iter().enumerate() {
        let joined = last.is_some_and(|l| d - l <= GAP as f64);
        let _ = write!(path, "{}{:.1} {:.1}", if joined { "L" } else { "M" }, x(*d), y(*v));
        // A value alone would be no line at all.
        if !joined && shown.get(i + 1).is_none_or(|n| n.0 - d > GAP as f64) {
            let _ = writeln!(dots, "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"2\" fill=\"#1f5f99\"/>", x(*d), y(*v));
        }
        last = Some(*d);
    }
    let _ = writeln!(
        out,
        "<path d=\"{path}\" fill=\"none\" stroke=\"#1f5f99\" stroke-width=\"1.6\" stroke-linejoin=\"round\" \
stroke-linecap=\"round\"/>\n{dots}<text x=\"{LEFT}\" y=\"{0}\">{from}</text><text x=\"{1}\" y=\"{0}\" \
text-anchor=\"end\">{to}</text>\n</svg></figure>",
        HEIGHT - 5.0,
        WIDTH - RIGHT,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 4, n).unwrap()
    }

    #[test]
    fn gaps_stay_open() {
        let values = Numbers::from([(day(1), 60.0), (day(2), 62.0), (day(12), 61.0), (day(20), 59.0), (day(21), 60.0)]);
        let svg = line("Resting <heart>", "bpm", &values, day(1), day(30), Some((57.0, 63.0)));
        let path = svg.lines().find(|l| l.contains("#1f5f99") && l.starts_with("<path")).unwrap();
        assert_eq!((path.matches('M').count(), svg.matches("<circle").count()), (3, 1));
        assert!(svg.contains("Resting &lt;heart&gt;, bpm") && svg.contains("<rect"));
        assert!(line("x", "", &Numbers::new(), day(1), day(3), None).is_empty());
    }

    #[test]
    fn lines_are_round_numbers() {
        assert_eq!((step(12.0), step(3.0), step(9000.0)), (5.0, 1.0, 2000.0));
        let mut flat: Numbers = (1..4).map(|n| (day(n), 70.0)).collect();
        assert!(line("x", "", &flat, day(1), day(5), None).is_empty());
        flat.insert(day(4), 70.0);
        let svg = line("x", "", &flat, day(1), day(5), None);
        assert!(svg.contains("<path") && !svg.contains("NaN"));
    }
}
