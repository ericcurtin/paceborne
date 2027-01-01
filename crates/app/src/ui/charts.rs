// SPDX-License-Identifier: Apache-2.0
//! Charts and the drawing of a route, as plain SVG.

use crate::{model::App, screens::training::curves::ticks};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{simplify, Bounds, Pos},
    sport::Rate,
    units::{clock, count},
    Sport, Units,
};
use paceborne_words::rsx;
use std::fmt::Write as _;

/// From the least to the most of the values, widened evenly until it covers enough.
pub fn reach(values: &[Option<f64>], covers: f64) -> Option<(f64, f64)> {
    let known = || values.iter().flatten().copied();
    let (least, most) = (known().fold(f64::INFINITY, f64::min), known().fold(f64::NEG_INFINITY, f64::max));
    let wider = ((covers - (most - least)) / 2.0).max(0.0);
    (known().count() > 1).then_some((least - wider, most + wider))
}

/// How the values of a line are shown beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scale {
    /// The value times this.
    Times(f64),
    /// The time for this many metres, from metres in a second.
    Time(f64),
}

impl Scale {
    pub fn of(sport: Sport, units: Units) -> Self {
        match sport.rate() {
            Rate::Speed => Scale::Times(3600.0 / units.long()),
            Rate::SwimPace => Scale::Time(if units == Units::Metric { 100.0 } else { 91.44 }),
            Rate::Pace | Rate::None => Scale::Time(units.long()),
        }
    }

    /// Round values between two others: how far down they stand in percent, and their texts.
    pub fn grid(self, least: f64, most: f64) -> Vec<(f64, String)> {
        let down = |v: f64| 4.0 + (most - v) / (most - least).max(1e-6) * 92.0;
        let marks: Vec<(f64, String)> = match self {
            Scale::Times(by) => ticks(least * by, most * by)
                .into_iter()
                .map(|v| {
                    (down(v / by), if v.fract().abs() > 1e-6 { format!("{v:.1}") } else { count(v.round() as i64) })
                })
                .rev()
                .collect(),
            Scale::Time(meters) => {
                let time = |speed: f64| meters / speed.max(0.2);
                // Slow parts lie close together, so the fast half decides.
                let rough = (time((least + most) / 2.0) - time(most)) / 2.0;
                let steps = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0];
                let first = |step: f64| (time(most) / step).ceil();
                let wide = steps.iter().position(|s| *s >= rough).unwrap_or(steps.len() - 1);
                // The fast part has most of the line, so it gets a mark too.
                let near = |step: &&f64| down(meters / (first(**step) * **step)) < 25.0;
                let step = *steps[..=wide].iter().rev().find(near).unwrap_or(&steps[wide]);
                let (first, last) = (first(step) as i64, (time(least) / step + 1e-9).floor() as i64);
                (first..=last).map(|i| i as f64 * step).map(|s| (down(meters / s), clock(s))).collect()
            }
        };
        let mut apart: Vec<(f64, String)> = Vec::new();
        for m in marks {
            if apart.last().is_none_or(|l| m.0 - l.0 >= 15.0) {
                apart.push(m);
            }
        }
        apart
    }
}

/// A line over time. Gaps in the values are gaps in the line.
#[component]
pub fn Line(
    values: Vec<Option<f64>>,
    label: String,
    #[props(default)] tone: String,
    #[props(default)] low: Option<f64>,
    #[props(default)] high: Option<f64>,
    /// The least that the picture covers from low to high, or small ups and downs look like mountains.
    #[props(default)]
    covers: f64,
    /// Small numbers are good, as with pace.
    #[props(default)]
    upside_down: bool,
    #[props(default = 120)] height: u32,
    #[props(default = true)] fill: bool,
) -> Element {
    let Some((least, most)) = reach(&values, covers) else {
        return rsx! {};
    };
    let (least, most) = (low.unwrap_or(least), high.unwrap_or(most));
    let span = (most - least).max(1e-6);
    let step = 600.0 / (values.len() - 1).max(1) as f64;
    let y = |v: f64| {
        // A value that never changes stands in the middle.
        let part = if most - least < 1e-6 { 0.5 } else { ((v - least) / span).clamp(0.0, 1.0) };
        4.0 + if upside_down { part } else { 1.0 - part } * 92.0
    };
    let (mut line, mut area, mut from) = (String::new(), String::new(), None);
    for (i, v) in values.iter().enumerate() {
        let x = i as f64 * step;
        match (v, from) {
            (Some(v), None) => {
                let _ = write!(line, "M{x:.1} {:.1}", y(*v));
                let _ = write!(area, "M{x:.1} 100L{x:.1} {:.1}", y(*v));
                from = Some(x);
            }
            (Some(v), Some(_)) => {
                let _ = write!(line, "L{x:.1} {:.1}", y(*v));
                let _ = write!(area, "L{x:.1} {:.1}", y(*v));
            }
            (None, Some(_)) => {
                let _ = write!(area, "L{:.1} 100Z", x - step);
                from = None;
            }
            (None, None) => {}
        }
    }
    if from.is_some() {
        area += "L600 100Z";
    }
    rsx! {
        svg { class: "line-chart {tone}", view_box: "0 0 600 100", preserve_aspect_ratio: "none", height: "{height}", role: "img", "aria-label": "{label}",
            if fill { path { class: "area", d: "{area}" } }
            path { class: "line", d: "{line}" }
        }
    }
}

/// Single values over days with the straight line through all of them. High is good.
#[component]
pub fn Dots(points: Vec<(f64, f64)>, chosen: usize, label: String) -> Element {
    let ends = |v: fn(&(f64, f64)) -> f64| {
        points.iter().map(v).fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(v), high.max(v)))
    };
    let ((left, right), (low, high)) = (ends(|p| p.0), ends(|p| p.1));
    if points.len() < 3 || right <= left {
        return rsx! {};
    }
    let across = |x: f64| (x - left) / (right - left) * 100.0;
    let down = |y: f64| if high - low < 1e-9 { 50.0 } else { (high - y) / (high - low) * 100.0 };
    let n = points.len() as f64;
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>()
        / points.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>();
    let line = |x: f64| down(my + slope * (x - mx));
    rsx! {
        div { class: "dots", role: "img", "aria-label": "{label}",
            svg { view_box: "0 0 100 100", preserve_aspect_ratio: "none", path { d: "M0 {line(left):.1}L100 {line(right):.1}" } }
            for (i, (x, y)) in points.iter().enumerate() {
                i { key: "{i}", class: if i == chosen { "on" }, style: "left:{across(*x):.1}%;top:{down(*y):.1}%" }
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub value: f64,
    pub label: String,
    pub text: String,
    pub strong: bool,
}

/// Bars with their names below.
#[component]
pub fn Bars(
    bars: Vec<Bar>,
    #[props(default)] tone: String,
    #[props(default = 96)] height: u32,
    #[props(default)] goal: Option<f64>,
) -> Element {
    let most = bars.iter().map(|b| b.value).fold(goal.unwrap_or(0.0), f64::max).max(1e-6);
    // The smallest value can still be seen.
    let tall = |v: f64| if v > 0.0 { (v / most * 100.0).max(3.0) } else { 0.0 };
    let line = goal.map(|g| 100.0 - g / most * 100.0);
    rsx! {
        div { class: "bars {tone}", role: "list",
            div { class: "bars-plot", style: "height:{height}px",
                if let Some(line) = line { i { class: "goal-line", style: "top:{line:.1}%" } }
                for (i, b) in bars.iter().enumerate() {
                    div { key: "{i}", class: if b.strong { "bar strong" } else { "bar" }, role: "listitem", "aria-label": "{b.label} {b.text}", title: "{b.text}",
                        i { style: "height:{tall(b.value):.1}%" }
                    }
                }
            }
            div { class: "bars-names", "aria-hidden": "true",
                for (i, b) in bars.iter().enumerate() {
                    span { key: "{i}", class: if b.strong { "strong" }, "{b.label}" }
                }
            }
        }
    }
}

/// The parts of a route between places where the position was lost: nobody knows the way there.
fn unbroken(points: &[Pos]) -> Vec<&[Pos]> {
    let mut steps: Vec<f64> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
    steps.sort_by(f64::total_cmp);
    let far = steps.get(steps.len() / 2).map_or(250.0, |m| (m * 20.0).max(250.0));
    points.chunk_by(|a, b| a.distance(*b) <= far).collect()
}

/// A segment, a way beside it and the place where they part. North is at the top.
#[component]
pub fn Beside(segment: Vec<Pos>, way: Vec<Pos>, at: Option<Pos>) -> Element {
    let Some(bounds) = Bounds::of(segment.iter().copied()).filter(|_| segment.len() > 1) else { return rsx! {} };
    let center = bounds.center();
    let (half_x, half_y) = Pos::new(bounds.north, bounds.east).flat(center);
    let scale = (130.0 / half_x.max(40.0)).min(60.0 / half_y.max(40.0));
    let place = |p: Pos| {
        let (x, y) = p.flat(center);
        (160.0 + x * scale, 80.0 - y * scale)
    };
    let draw = |line: &[Pos]| {
        let mut d = String::new();
        let mut last: Option<Pos> = None;
        for p in line {
            // A way that comes back later is another part of it.
            let begins = last.is_none_or(|l| l.distance(*p) > 120.0);
            let (x, y) = place(*p);
            let _ = write!(d, "{}{x:.1} {y:.1}", if begins { "M" } else { "L" });
            last = Some(*p);
        }
        d
    };
    let start = place(segment[0]);
    rsx! {
        svg { class: "beside", view_box: "0 0 320 160", role: "img", "aria-label": "The segment and your way beside it",
            path { class: "beside-segment", d: "{draw(&segment)}" }
            path { class: "beside-way", d: "{draw(&way)}" }
            circle { class: "beside-start", cx: "{start.0:.1}", cy: "{start.1:.1}", r: "5" }
            if let Some((x, y)) = at.map(place) { circle { class: "beside-at", cx: "{x:.1}", cy: "{y:.1}", r: "12" } }
        }
    }
}

/// The longest round length up to `most` metres, and its name.
fn scale_bar(units: Units, most: f64) -> (f64, String) {
    let (short, name) = if units == Units::Metric { (1.0, "m") } else { (0.3048, "ft") };
    let long =
        [0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0].map(|n| (n * units.long(), format!("{n} {}", units.long_name())));
    let near = [50.0, 100.0, 200.0, 500.0, 1000.0].map(|n| (n * short, format!("{n} {name}")));
    let fits = |b: &(f64, String)| b.0 < most;
    let long = long.into_iter().filter(|b| units == Units::Imperial || b.0 >= 1000.0).rfind(fits);
    long.or_else(|| near.iter().filter(|b| b.0 < units.long()).cloned().rfind(fits)).unwrap_or_else(|| near[0].clone())
}

/// A route on plain ground, with north at the top.
#[component]
pub fn RouteShape(
    points: Vec<Pos>,
    /// The way that these points are a part of.
    #[props(default)]
    whole: Vec<Pos>,
    #[props(default = 260)] height: u32,
    #[props(default)] small: bool,
    #[props(default)] live: bool,
) -> Element {
    let Some(bounds) = Bounds::of(points.iter().chain(&whole).copied()).filter(|_| points.len() > 1) else {
        return rsx! {};
    };
    let center = bounds.center();
    let (width, tall) = if small { (100.0, 100.0) } else { (640.0, f64::from(height) * 1.6) };
    let pad = if small { 10.0 } else { 34.0 };
    let (half_x, half_y) = Pos::new(bounds.north, bounds.east).flat(center);
    let scale = ((width / 2.0 - pad) / half_x.max(30.0)).min((tall / 2.0 - pad) / half_y.max(30.0));
    let place = |p: Pos| {
        let (x, y) = p.flat(center);
        (width / 2.0 + x * scale, tall / 2.0 - y * scale)
    };
    let path = |points: &[Pos]| {
        let mut d = String::new();
        for part in unbroken(points) {
            for (i, at) in simplify(part, 1.2 / scale).into_iter().enumerate() {
                let (x, y) = place(part[at]);
                let _ = write!(d, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" });
            }
        }
        d
    };
    let (all, d) = (path(&whole), path(&points));
    let (start, end) = (place(points[0]), place(points[points.len() - 1]));
    // A bar of a round length that is about a fifth of the width.
    let units = try_use_context::<App>().map_or(Units::Metric, |app| app.profile.read().units);
    let (bar, bar_name) = scale_bar(units, width * 0.28 / scale);
    let bar = bar * scale;
    rsx! {
        svg { class: if small { "route small" } else { "route" }, view_box: "0 0 {width} {tall:.0}", role: "img", "aria-label": "Your route",
            if !whole.is_empty() { path { class: "route-rest", d: "{all}" } }
            path { class: "route-edge", d: "{d}" }
            path { class: "route-line", d: "{d}" }
            if !small {
                circle { class: "route-start", cx: "{start.0:.1}", cy: "{start.1:.1}", r: "7" }
                circle { class: if live { "route-end live" } else { "route-end" }, cx: "{end.0:.1}", cy: "{end.1:.1}", r: "9" }
                g { class: "scale-bar",
                    path { d: "M20 {tall - 24.0:.0}v8h{bar:.0}v-8" }
                    text { x: "{26.0 + bar:.0}", y: "{tall - 15.0:.0}", "{bar_name}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scale_has_round_values() {
        let texts = |s: Scale, least, most| s.grid(least, most).into_iter().map(|g| g.1).collect::<Vec<_>>();
        assert_eq!(texts(Scale::Times(1.0), 76.0, 154.0), ["140", "120", "100", "80"]);
        assert_eq!(texts(Scale::Times(3.6), 2.8, 16.3), ["40", "20"]);
        assert_eq!(texts(Scale::Times(1.0), -12.0, 9.0), ["0", "-10"]);
        assert_eq!(texts(Scale::Time(1000.0), 2.4, 3.8), ["4:30", "5:00", "5:30", "6:00"]);
        // One slow moment does not take the marks away from the rest.
        assert_eq!(texts(Scale::Time(1000.0), 1.9, 3.28)[0], "5:30");
        let grid = Scale::Time(1000.0).grid(0.5, 4.0);
        assert!(grid.iter().all(|g| (4.0..=96.0).contains(&g.0)), "{grid:?}");
        assert!((2..=6).contains(&grid.len()), "{grid:?}");
    }

    #[test]
    fn a_scale_bar_has_a_round_length() {
        let name = |units, most| scale_bar(units, most).1;
        assert_eq!(name(Units::Metric, 30.0), "50 m");
        assert_eq!(name(Units::Metric, 900.0), "500 m");
        assert_eq!(name(Units::Metric, 2500.0), "2 km");
        assert_eq!(name(Units::Imperial, 500.0), "1000 ft");
        assert_eq!(name(Units::Imperial, 900.0), "0.5 mi");
        assert_eq!(name(Units::Imperial, 4000.0), "2 mi");
    }
}
