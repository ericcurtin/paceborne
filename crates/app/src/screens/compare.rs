// SPDX-License-Identifier: Apache-2.0
//! Two times on a segment beside each other: where one won and lost against the other.

use super::segments::day;
use crate::{
    model::App,
    segments::{Mine, Try},
    ui::{
        icons::{Glyph, Icon},
        map::Layers,
    },
};
use dioxus::prelude::*;
use paceborne_core::{geo::Pos, units::clock};
use paceborne_map::Overlay;
use paceborne_words::{rsx, say};
use std::fmt::Write as _;

/// A line with the seconds of two passes at each of its places.
#[derive(Clone, Debug, Default, PartialEq)]
struct Pair {
    line: Vec<Pos>,
    /// Metres from the start.
    far: Vec<f64>,
    a: Vec<f32>,
    b: Vec<f32>,
}

impl Pair {
    fn new(line: &[Pos], a: Vec<f32>, b: Vec<f32>) -> Option<Pair> {
        let mut far = Vec::with_capacity(line.len());
        for (i, p) in line.iter().enumerate() {
            far.push(if i == 0 { 0.0 } else { far[i - 1] + line[i - 1].distance(*p) });
        }
        (line.len() > 1 && a.len() == line.len() && b.len() == line.len()).then(|| Pair {
            line: line.to_vec(),
            far,
            a,
            b,
        })
    }

    fn long(&self) -> f64 {
        self.far.last().copied().unwrap_or(0.0)
    }

    /// The seconds of the slower one.
    fn last(&self) -> f64 {
        [&self.a, &self.b].iter().filter_map(|t| t.last()).fold(0.0, |most, t| most.max(f64::from(*t)))
    }

    /// Metres and place of a pass after some seconds.
    fn at(&self, times: &[f32], seconds: f64) -> (f64, Pos) {
        let i = times.partition_point(|t| f64::from(*t) <= seconds).clamp(1, times.len() - 1);
        let (from, to) = (f64::from(times[i - 1]), f64::from(times[i]));
        let part = if to > from { ((seconds - from) / (to - from)).clamp(0.0, 1.0) } else { 1.0 };
        let (p, q) = (self.line[i - 1], self.line[i]);
        (self.far[i - 1] + (self.far[i] - self.far[i - 1]) * part, p.moved(p.bearing(q), p.distance(q) * part))
    }

    /// Seconds that the second pass is behind the first at each place.
    fn behind(&self) -> Vec<f64> {
        self.a.iter().zip(&self.b).map(|(a, b)| f64::from(b - a)).collect()
    }
}

/// Seconds behind over the way. The line in the middle is level.
#[component]
fn Behind(pair: Pair) -> Element {
    let all = pair.behind();
    let (low, high) = all.iter().fold((0.0f64, 0.0f64), |m, v| (m.0.min(*v), m.1.max(*v)));
    let span = (high - low).max(4.0);
    // Behind goes down, ahead goes up.
    let y = |v: f64| 4.0 + (v - low) / span * 92.0;
    let level = y(0.0);
    let mut line = String::new();
    for (i, (far, v)) in pair.far.iter().zip(&all).enumerate() {
        let _ =
            write!(line, "{}{:.1} {:.1}", if i == 0 { 'M' } else { 'L' }, far / pair.long().max(1.0) * 600.0, y(*v));
    }
    let end = all.last().copied().unwrap_or(0.0);
    let text = say!("At the end B is {:.0} seconds {}", end.abs(), if end < 0.0 { "ahead" } else { "behind" });
    rsx! {
        svg { class: "line-chart water", view_box: "0 0 600 100", preserve_aspect_ratio: "none", height: "64", role: "img", "aria-label": "{text}",
            path { class: "area", d: "{line}L600 {level:.1}L0 {level:.1}Z" }
            path { class: "level", d: "M0 {level:.1}H600" }
            path { class: "line", d: "{line}" }
        }
    }
}

/// Lets two times be chosen and compares them. `over` gets the two places on the map.
#[component]
pub fn Compare(mine: Mine, over: Signal<Layers>, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let tries = mine.tries.clone();
    let latest = tries.iter().enumerate().max_by_key(|(_, t)| (t.start_ms, t.from)).map_or(1, |(i, _)| i.max(1));
    let first = use_signal(|| 0usize);
    let second = use_signal(move || latest);
    let mut at = use_signal(|| 0.0f64);
    let segment = mine.segment.clone();
    let list = tries.clone();
    let pair = use_memo(move || {
        let pass = |t: Option<&Try>| -> Option<Vec<f32>> {
            let t = t?;
            let points = app.store().borrow().points(&t.activity).ok()?;
            segment.efforts(&points).into_iter().find(|e| e.from == t.from).map(|e| e.at)
        };
        Pair::new(&segment.line, pass(list.get(first()))?, pass(list.get(second()))?)
    });
    use_effect(move || {
        let mut over = over;
        let pins = pair.read().as_ref().map_or_else(Vec::new, |p| {
            let pin = |times, text: &str| Overlay::Pin { pos: p.at(times, at()).1, text: text.into() };
            vec![pin(&p.b, "B"), pin(&p.a, "A")]
        });
        over.set(Layers::new(pins));
    });
    use_drop(move || {
        let mut over = over;
        over.set(Layers::default());
    });
    let choice = |name: &'static str, mut chosen: Signal<usize>| {
        rsx! {
            label { class: "field versus",
                b { "{name}" }
                select { onchange: move |e| if let Ok(i) = e.value().parse() { chosen.set(i); at.set(0.0); },
                    for (i, t) in tries.iter().enumerate() {
                        option { key: "{i}", value: "{i}", selected: i == chosen(), "{clock(t.seconds)}, {day(app, t)}" }
                    }
                }
            }
        }
    };
    rsx! {
        div { class: "pair-head",
            h2 { "Two times compared" }
            button { class: "icon-button", "aria-label": "Close the comparison", onclick: move |_| onclose.call(()), Glyph { icon: Icon::Close, size: 22 } }
        }
        {choice("A", first)}
        {choice("B", second)}
        if let Some(p) = pair.read().clone() {
            p { class: "pair-now", role: "status", "{told(&p, at(), units)}" }
            div { class: "graph",
                Behind { pair: p.clone() }
                input { r#type: "range", min: "0", max: "{p.last():.0}", step: "1", value: "{at()}", "aria-label": "Time since the start of the segment", "aria-valuetext": "{clock(at())}",
                    style: "--part:{at() / p.last().max(1.0) * 100.0:.1}%",
                    oninput: move |e| if let Ok(v) = e.value().parse() { at.set(v); } }
            }
        } else {
            p { class: "muted", "One of the two can no longer be read." }
        }
    }
}

fn told(p: &Pair, seconds: f64, units: paceborne_core::units::Units) -> String {
    let end = seconds >= p.last() - 1.0 || seconds < 1.0;
    if end {
        let gap = p.behind().last().copied().unwrap_or(0.0);
        let how = if gap < 0.0 { "faster" } else { "slower" };
        return if gap.abs() < 0.5 {
            "Both took the same time.".into()
        } else {
            say!("B was {:.0} s {how}.", gap.abs())
        };
    }
    let lead = p.at(&p.b, seconds).0 - p.at(&p.a, seconds).0;
    let how = if lead < 0.0 { "behind" } else { "ahead" };
    if lead.abs() < 1.0 {
        return say!("After {} both are level.", clock(seconds));
    }
    say!("After {} B is {} {how}.", clock(seconds), units.height(lead.abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_passes_beside_each_other() {
        let start = Pos::new(-48.9, -12.3);
        let line: Vec<Pos> = (0..11).map(|i| start.moved(20.0, f64::from(i) * 50.0)).collect();
        let even = |s: f32| (0..11).map(|i| i as f32 * s).collect::<Vec<_>>();
        let p = Pair::new(&line, even(10.0), even(12.5)).unwrap();
        assert_eq!((p.last(), p.behind()[10]), (125.0, 25.0));
        let (a, b) = (p.at(&p.a, 50.0), p.at(&p.b, 50.0));
        assert!((a.0 - 250.0).abs() < 0.5 && (b.0 - 200.0).abs() < 0.5, "{a:?} {b:?}");
        assert!((a.1.distance(b.1) - 50.0).abs() < 0.5);
        // The faster one waits at the end.
        assert!((p.at(&p.a, 120.0).0 - p.long()).abs() < 0.01);
        assert_eq!(told(&p, 50.0, Default::default()), "After 0:50 B is 50 m behind.");
        assert_eq!(told(&p, 0.0, Default::default()), "B was 25 s slower.");
        assert!(Pair::new(&line, even(10.0), Vec::new()).is_none());
    }
}
