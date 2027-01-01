// SPDX-License-Identifier: Apache-2.0
//! Lines over days with one axis. A finger, a mouse or the arrow keys choose the day, and its values
//! stand above the chart as text.

use dioxus::prelude::*;
use paceborne_words::{rsx, value};
use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub name: String,
    /// `one`, `two` or a colour of data such as `heart`.
    pub tone: &'static str,
    pub values: Vec<Option<f64>>,
    /// Shown for the chosen place.
    pub texts: Vec<String>,
}

/// Three to five round values that lie between two others.
pub fn ticks(low: f64, high: f64) -> Vec<f64> {
    let span = (high - low).max(1e-9);
    let rough = span / 4.0;
    let size = 10f64.powf(rough.log10().floor());
    // Steps of two and a half would be shown as 3, 5, 8.
    let fits = |s: &f64| *s >= rough && *s != 2.5;
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|s| s * size).find(fits).unwrap_or(size * 10.0);
    let first = (low / step).ceil() as i64;
    let last = (high / step + 1e-9).floor() as i64;
    (first..=last).map(|i| i as f64 * step).collect()
}

fn paths(values: &[Option<f64>], y: impl Fn(f64) -> f64, from: usize, to: usize) -> String {
    let step = 600.0 / (values.len() - 1).max(1) as f64;
    let (mut d, mut open) = (String::new(), false);
    for (i, v) in values.iter().enumerate().take(to + 1).skip(from) {
        match v {
            Some(v) => {
                let _ = write!(d, "{}{:.1} {:.1}", if open { "L" } else { "M" }, i as f64 * step, y(*v));
                open = true;
            }
            None => open = false,
        }
    }
    d
}

#[component]
pub fn Curves(
    label: String,
    series: Vec<Series>,
    /// The name of every place, such as a date.
    names: Vec<String>,
    /// Names below the chart with their places.
    marks: Vec<(usize, String)>,
    /// Values on the axis with their text.
    grid: Vec<(f64, String)>,
    /// From this place on the values are a look ahead.
    #[props(default)]
    ahead: Option<usize>,
    /// The place that is chosen at first.
    #[props(default)]
    start: Option<usize>,
    #[props(default = 170)] height: u32,
) -> Element {
    let count = names.len();
    let mut chosen = use_signal(|| None::<usize>);
    if count < 2 {
        return rsx! {};
    }
    let at = chosen.read().or(start).unwrap_or(count - 1).min(count - 1);
    let known = || series.iter().flat_map(|s| s.values.iter().flatten().copied());
    let on_grid = || grid.iter().map(|g| g.0);
    let low = known().chain(on_grid()).fold(f64::INFINITY, f64::min);
    let high = known().chain(on_grid()).fold(f64::NEG_INFINITY, f64::max);
    if !low.is_finite() {
        return rsx! {};
    }
    let span = (high - low).max(1e-6);
    let y = move |v: f64| 2.0 + (1.0 - (v - low) / span) * 96.0;
    let left = move |i: usize| i as f64 / (count - 1) as f64 * 100.0;
    let turn = ahead.unwrap_or(count - 1).min(count - 1);
    let side = (grid.iter().map(|g| g.1.chars().count()).max().unwrap_or(0) as f64 * 0.42 + 0.5).max(2.25);
    rsx! {
        div { class: "curves", style: "--side:{side:.2}rem",
            div { class: "curves-read", "aria-live": "polite",
                span { class: "muted", "{names[at]}" if ahead.is_some_and(|a| at > a) { ", planned" } }
                div {
                    for s in &series {
                        span { key: "{s.name}", class: "curve-name",
                            i { class: "dot {s.tone}" }
                            "{s.name} "
                            b { {s.texts.get(at).filter(|_| s.values.get(at).is_some_and(Option::is_some)).map_or("\u{2013}".into(), |t| value(t).into_owned())} }
                        }
                    }
                }
            }
            div { class: "curves-plot", style: "height:{height}px",
                for (v, text) in &grid {
                    div { key: "{text}", class: "grid-line", style: "top:{y(*v):.1}%", span { "{text}" } }
                }
                svg { view_box: "0 0 600 100", preserve_aspect_ratio: "none", "aria-hidden": "true",
                    for s in &series {
                        path { key: "{s.name}", class: "curve {s.tone}", d: "{paths(&s.values, y, 0, turn)}" }
                        if ahead.is_some() {
                            path { key: "{s.name}-ahead", class: "curve ahead {s.tone}", d: "{paths(&s.values, y, turn, count - 1)}" }
                        }
                    }
                }
                div { class: "curves-at", style: "left:{left(at):.2}%" }
                for s in &series {
                    if let Some(Some(v)) = s.values.get(at) {
                        i { key: "{s.name}", class: "curves-dot {s.tone}", style: "left:{left(at):.2}%;top:{y(*v):.1}%" }
                    }
                }
                input { r#type: "range", min: "0", max: "{count - 1}", value: "{at}", "aria-label": "{label}", "aria-valuetext": "{names[at]}",
                    oninput: move |e| if let Ok(i) = e.value().parse() { chosen.set(Some(i)) }
                }
            }
            div { class: "curves-names", "aria-hidden": "true",
                for (i, name) in &marks {
                    span { key: "{i}", style: "left:{left(*i):.1}%", class: if left(*i) > 88.0 { "end" } else if left(*i) < 6.0 { "begin" }, "{name}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_are_round_and_inside() {
        assert_eq!(ticks(0.0, 47.0), [0.0, 20.0, 40.0]);
        assert_eq!(ticks(38.2, 44.9), [40.0, 42.0, 44.0]);
        assert_eq!(ticks(0.0, 10.0), [0.0, 5.0, 10.0]);
        for (low, high) in [(0.0, 1.0), (-30.0, 25.0), (100.0, 100.5), (0.0, 9000.0)] {
            let t = ticks(low, high);
            assert!((2..=6).contains(&t.len()), "{t:?}");
            assert!(t.iter().all(|v| (low - 1e-6..=high + 1e-6).contains(v)), "{t:?}");
        }
    }

    #[test]
    fn gaps_stay_gaps() {
        let v = [Some(0.0), Some(1.0), None, Some(1.0), Some(0.0)];
        assert_eq!(paths(&v, |v| v, 0, 4), "M0.0 0.0L150.0 1.0M450.0 1.0L600.0 0.0");
        assert_eq!(paths(&v, |v| v, 3, 4), "M450.0 1.0L600.0 0.0");
    }
}
