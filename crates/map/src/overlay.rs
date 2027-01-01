// SPDX-License-Identifier: Apache-2.0
//! What lies on top of the map, as SVG path data in the pixels of a camera: routes in one colour or
//! coloured by a value, and the marks along them.

use crate::{style::Theme, tile::between, view::Camera};
use paceborne_core::{geo::Pos, units::Units};
use std::fmt::Write as _;

/// A piece of a line in one colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub color: String,
    /// The `d` of an SVG path.
    pub d: String,
}

/// Room around the screen that is drawn as well, so that a small move shows no gap.
const AROUND: f64 = 200.0;

/// The line as SVG path data. Places nearer than a pixel or so are left out, and so are the parts
/// far outside of the screen. `None` breaks the line, as after a pause in another place.
pub fn line(camera: &Camera, way: impl IntoIterator<Item = Option<Pos>>) -> String {
    let mut out = String::new();
    let mut pen = Pen::new(camera);
    for pos in way {
        match pos {
            Some(p) => pen.go(&mut out, camera.screen(p)),
            None => pen.lift(&mut out),
        }
    }
    pen.lift(&mut out);
    out
}

struct Pen {
    width: f64,
    height: f64,
    /// The last place that was written, and the last one that was seen.
    drawn: Option<(f64, f64)>,
    seen: Option<(f64, f64)>,
    down: bool,
}

impl Pen {
    fn new(camera: &Camera) -> Pen {
        Pen { width: camera.width, height: camera.height, drawn: None, seen: None, down: false }
    }

    fn is_near(&self, a: (f64, f64), b: (f64, f64)) -> bool {
        a.0.max(b.0) > -AROUND
            && a.1.max(b.1) > -AROUND
            && a.0.min(b.0) < self.width + AROUND
            && a.1.min(b.1) < self.height + AROUND
    }

    fn go(&mut self, out: &mut String, to: (f64, f64)) {
        let Some(drawn) = self.drawn else {
            (self.drawn, self.seen) = (Some(to), Some(to));
            return;
        };
        self.seen = Some(to);
        if (to.0 - drawn.0).hypot(to.1 - drawn.1) < 1.2 {
            return;
        }
        if self.is_near(drawn, to) {
            if !self.down {
                let _ = write!(out, "M{:.1} {:.1}", drawn.0, drawn.1);
                self.down = true;
            }
            let _ = write!(out, "L{:.1} {:.1}", to.0, to.1);
        } else {
            self.down = false;
        }
        self.drawn = Some(to);
    }

    /// Ends the line at the last place that was seen.
    fn lift(&mut self, out: &mut String) {
        if let (Some(a), Some(b), true) = (self.drawn, self.seen, self.down) {
            if a != b {
                let _ = write!(out, "L{:.1} {:.1}", b.0, b.1);
            }
        }
        (self.drawn, self.seen, self.down) = (None, None, false);
    }
}

/// Colours from a low to a high value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramp {
    pub low: f64,
    pub high: f64,
    pub colors: [u32; 5],
}

/// Which colours a value gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    /// Slow is cool and fast is warm.
    Speed,
    /// Calm is cool and hard is warm.
    Heart,
    /// Down is cool, flat is grey, up is warm. The value is the slope, height over distance.
    Slope,
}

impl Ramp {
    /// Fits the ramp to the values. A few wild ones at both ends do not count.
    pub fn fit(shade: Shade, theme: Theme, values: impl IntoIterator<Item = f64>) -> Ramp {
        let colors = match (shade, theme) {
            (Shade::Speed, Theme::Light) => [0x3b5fc0, 0x2b8fc4, 0x2a9d78, 0xe08a1e, 0xd0402b],
            (Shade::Speed, Theme::Dark) => [0x6f8ff0, 0x4fb6e6, 0x4fc79b, 0xf2a33a, 0xf4694f],
            (Shade::Heart, Theme::Light) => [0x3c86c6, 0x2a9d78, 0xd9a21b, 0xe0662a, 0xc22f45],
            (Shade::Heart, Theme::Dark) => [0x62b0ee, 0x4fc79b, 0xf0c04a, 0xf58450, 0xf0596e],
            (Shade::Slope, Theme::Light) => [0x2374b8, 0x2b8fc4, 0x2a9d78, 0xe08a1e, 0xc22f45],
            (Shade::Slope, Theme::Dark) => [0x4f9fe0, 0x4fb6e6, 0x4fc79b, 0xf2a33a, 0xf0596e],
        };
        if shade == Shade::Slope {
            return Ramp { low: -0.12, high: 0.12, colors };
        }
        let mut all: Vec<f64> = values.into_iter().filter(|v| v.is_finite()).collect();
        all.sort_by(f64::total_cmp);
        let at = |part: f64| all.get(((all.len().max(1) - 1) as f64 * part) as usize).copied().unwrap_or(0.0);
        let (low, high) = (at(0.05), at(0.95));
        // An even run is one colour and not a carnival.
        let least = high.abs() * 0.12;
        let middle = (low + high) / 2.0;
        let half = ((high - low) / 2.0).max(least).max(1e-6);
        Ramp { low: middle - half, high: middle + half, colors }
    }

    pub fn color(&self, value: f64) -> u32 {
        let at = ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0) * (self.colors.len() - 1) as f64;
        let i = (at as usize).min(self.colors.len() - 2);
        mix(self.colors[i], self.colors[i + 1], at - i as f64)
    }
}

pub fn mix(a: u32, b: u32, part: f64) -> u32 {
    let one = |shift: u32| {
        let (a, b) = (f64::from(a >> shift & 255), f64::from(b >> shift & 255));
        ((a + (b - a) * part).round() as u32) << shift
    };
    one(16) | one(8) | one(0)
}

/// Different colours on one line. More would make the page slow and nobody would see them.
const STEPS: f64 = 14.0;

/// A line coloured by a value at each place. Places without a value are grey.
pub fn colored(camera: &Camera, way: &[(Pos, Option<f64>)], ramp: &Ramp, theme: Theme) -> Vec<Run> {
    let grey = if theme == Theme::Light { 0x8a9199 } else { 0x7f8a96 };
    let step = |v: Option<f64>| {
        v.filter(|v| v.is_finite())
            .map(|v| (((v - ramp.low) / (ramp.high - ramp.low)).clamp(0.0, 1.0) * STEPS).round() as i32)
    };
    let mut out: Vec<Run> = Vec::new();
    let mut from = 0;
    while from + 1 < way.len() {
        let kind = step(way[from + 1].1);
        let mut to = from + 1;
        while to + 1 < way.len() && step(way[to + 1].1) == kind {
            to += 1;
        }
        let d = line(camera, way[from..=to].iter().map(|w| Some(w.0)));
        if !d.is_empty() {
            let color = kind.map_or(grey, |k| ramp.color(ramp.low + (ramp.high - ramp.low) * f64::from(k) / STEPS));
            out.push(Run { color: crate::style::css(color), d });
        }
        from = to;
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub enum MarkKind {
    Start,
    Finish,
    /// Start and finish at the same place.
    Loop,
    /// The number of whole kilometres or miles.
    Distance(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: MarkKind,
    pub x: f64,
    pub y: f64,
    /// The direction of travel in degrees clockwise from north.
    pub heading: f64,
}

/// How far a point is from a piece of a line.
fn to_line(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let part = if long > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / long).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - a.0 - dx * part).hypot(p.1 - a.1 - dy * part)
}

/// Start, finish and distance marks for places with their distance in metres. Distance marks are
/// left out until they are at least `room` pixels apart: 1, 2, 5, 10, 20 and so on.
pub fn marks(camera: &Camera, way: &[(Pos, f64)], units: Units, room: f64) -> Vec<Mark> {
    let (Some(first), Some(last)) = (way.first(), way.last()) else { return vec![] };
    let long = units.long();
    let whole = ((last.1 - first.1) / long).floor() as u32;
    let px = long / camera.meters_per_px();
    let step = [1, 2, 5, 10, 20, 50, 100, 200, 500].into_iter().find(|s| f64::from(*s) * px >= room).unwrap_or(1000);
    let mut out = Vec::new();
    let mut taken = Vec::new();
    let mut i = 1;
    // The way on the screen without steps too small to see, to find the places it passes again.
    let mut seen: Vec<(f64, f64, f64)> = Vec::new();
    for w in way {
        let (x, y) = camera.screen(w.0);
        if seen.last().is_none_or(|s| (s.0 - x).hypot(s.1 - y) >= 4.0) {
            seen.push((x, y, w.1));
        }
    }
    let near = (20.0 / camera.meters_per_px()).clamp(8.0, (room * 0.6).max(8.0));
    let on = |x: f64, y: f64| x > -20.0 && y > -20.0 && x < camera.width + 20.0 && y < camera.height + 20.0;
    let mut put = |kind, pos: Pos, heading: f64, always: bool| {
        let (x, y) = camera.screen(pos);
        if always || on(x, y) {
            out.push(Mark { kind, x, y, heading });
        }
    };
    for n in (step..=whole).step_by(step as usize) {
        let want = first.1 + f64::from(n) * long;
        while i + 1 < way.len() && way[i].1 < want {
            i += 1;
        }
        let (a, b) = (way[i - 1], way[i]);
        let part = if b.1 > a.1 { ((want - a.1) / (b.1 - a.1)).clamp(0.0, 1.0) } else { 0.0 };
        // The very end has its own mark.
        let pos = between(a.0, b.0, part);
        let (x, y) = camera.screen(pos);
        // On more laps or the way back, marks between those of the first lap would be a mess.
        let free = taken.iter().all(|t: &(f64, f64, f64)| (t.0 - x).hypot(t.1 - y) >= room * 0.6);
        let again = || {
            let gap = f64::from(step) * long;
            seen.windows(2).take_while(|w| w[1].2 < want - gap / 2.0).any(|w| {
                to_line((x, y), (w[0].0, w[0].1), (w[1].0, w[1].1)) < near
                    && taken.iter().any(|t| t.2 > w[0].2 - gap && t.2 < w[1].2 + gap)
            })
        };
        if last.1 - want > long * 0.08 && free && !(on(x, y) && again()) {
            taken.push((x, y, want));
            put(MarkKind::Distance(n), pos, a.0.bearing(b.0), false);
        }
    }
    let start = way.iter().find(|w| w.0.distance(first.0) > 10.0).map_or(0.0, |w| first.0.bearing(w.0));
    let end = way.iter().rev().find(|w| w.0.distance(last.0) > 10.0).map_or(0.0, |w| w.0.bearing(last.0));
    let (a, b) = (camera.screen(first.0), camera.screen(last.0));
    if way.len() > 1 && (a.0 - b.0).hypot(a.1 - b.1) < 14.0 {
        put(MarkKind::Loop, first.0, start, true);
    } else {
        put(MarkKind::Finish, last.0, end, true);
        put(MarkKind::Start, first.0, start, true);
    }
    out
}

/// Small arrows along a line that show its direction, `gap` pixels apart, as one SVG path.
pub fn arrows(camera: &Camera, way: &[Pos], gap: f64) -> String {
    let mut out = String::new();
    let mut left = gap / 2.0;
    for w in way.windows(2) {
        let (a, b) = (camera.screen(w[0]), camera.screen(w[1]));
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        if long == 0.0 {
            continue;
        }
        let (dx, dy) = ((b.0 - a.0) / long, (b.1 - a.1) / long);
        while left <= long {
            let (x, y) = (a.0 + dx * left, a.1 + dy * left);
            if x > -10.0 && y > -10.0 && x < camera.width + 10.0 && y < camera.height + 10.0 {
                let wing = |side: f64| (x - dx * 2.6 - dy * 2.6 * side, y - dy * 2.6 + dx * 2.6 * side);
                let (l, r) = (wing(1.0), wing(-1.0));
                let tip = (x + dx * 1.6, y + dy * 1.6);
                let _ = write!(out, "M{:.1} {:.1}L{:.1} {:.1}L{:.1} {:.1}", l.0, l.1, tip.0, tip.1, r.0, r.1);
            }
            left += gap;
        }
        left -= long;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Pos = Pos { lat: -48.9, lon: -12.3 };

    fn camera() -> Camera {
        Camera::new(HOME, 15.0, 400.0, 600.0)
    }

    fn way(count: u32, step: f64) -> Vec<Pos> {
        (0..count).map(|i| HOME.moved(90.0, f64::from(i) * step)).collect()
    }

    #[test]
    fn a_line_is_as_short_as_it_can_be() {
        let c = camera();
        let d = line(&c, way(1000, 0.5).into_iter().map(Some));
        assert!(d.starts_with("M200.0 300.0L"), "{d}");
        assert!(d.matches('L').count() < 140, "{}", d.matches('L').count());
        // It goes on to the last place.
        let end = c.screen(way(1000, 0.5)[999]);
        assert!(d.ends_with(&format!("L{:.1} {:.1}", end.0, end.1)));
        // What is far away is not written, and a gap stays a gap.
        let far = HOME.moved(0.0, 50_000.0);
        assert_eq!(line(&c, [Some(far), Some(far.moved(90.0, 500.0))]), "");
        let two = line(
            &c,
            [
                Some(HOME),
                Some(HOME.moved(0.0, 90.0)),
                None,
                Some(HOME.moved(90.0, 90.0)),
                Some(HOME.moved(90.0, 200.0)),
            ],
        );
        assert_eq!(two.matches('M').count(), 2);
        assert_eq!(line(&c, []), "");
    }

    #[test]
    fn colours_follow_the_value() {
        let values: Vec<(Pos, Option<f64>)> = way(200, 5.0)
            .into_iter()
            .enumerate()
            .map(|(i, p)| (p, (i > 20).then_some(if i < 100 { 2.0 } else { 4.0 })))
            .collect();
        let ramp = Ramp::fit(Shade::Speed, Theme::Light, values.iter().filter_map(|v| v.1));
        let runs = colored(&camera(), &values, &ramp, Theme::Light);
        let colors: Vec<&str> = runs.iter().map(|r| r.color.as_str()).collect();
        assert_eq!(colors, ["#8a9199", "#3b5fc0", "#d0402b"]);
        let even = Ramp::fit(Shade::Heart, Theme::Dark, [150.0, 151.0, 149.0]);
        assert!(even.high - even.low > 30.0);
        assert_eq!(Ramp::fit(Shade::Slope, Theme::Light, []).color(0.0), 0x2a9d78);
        assert!(Ramp::fit(Shade::Speed, Theme::Light, []).low.is_finite());
    }

    #[test]
    fn marks_keep_apart() {
        let way: Vec<(Pos, f64)> =
            way(101, 100.0).into_iter().enumerate().map(|(i, p)| (p, i as f64 * 100.0)).collect();
        let c = Camera::fit(
            paceborne_core::geo::Bounds::of(way.iter().map(|w| w.0)).unwrap(),
            400.0,
            600.0,
            crate::view::Margin::all(30.0),
            17.0,
        );
        let m = marks(&c, &way, Units::Metric, 60.0);
        let kinds: Vec<&MarkKind> = m.iter().map(|m| &m.kind).collect();
        use MarkKind::{Distance, Finish, Start};
        assert_eq!(kinds, [&Distance(2), &Distance(4), &Distance(6), &Distance(8), &Finish, &Start]);
        assert!((m[0].heading - 90.0).abs() < 1.0);
        let round = [(HOME, 0.0), (HOME.moved(0.0, 900.0), 900.0), (HOME, 1800.0)];
        assert_eq!(marks(&camera(), &round, Units::Metric, 60.0).last().unwrap().kind, MarkKind::Loop);
        assert!(marks(&c, &[], Units::Metric, 60.0).is_empty());
        let twice: Vec<(Pos, f64)> =
            (0..=200_i32).map(|i| (way[(100 - (i - 100).abs()) as usize].0, f64::from(i) * 100.0)).collect();
        let there_and_back = marks(&c, &twice, Units::Metric, 60.0);
        assert_eq!(there_and_back.iter().filter(|m| matches!(m.kind, Distance(_))).count(), 5);
        // Five laps of 7 km: only the first has marks, whatever falls between them later.
        let side = |n: i32| match n % 4 {
            0 => HOME,
            1 => HOME.moved(0.0, 1750.0),
            2 => HOME.moved(0.0, 1750.0).moved(90.0, 1750.0),
            _ => HOME.moved(90.0, 1750.0),
        };
        let laps: Vec<(Pos, f64)> = (0..=20_i32).map(|n| (side(n), f64::from(n) * 1750.0)).collect();
        let camera = Camera::fit(
            paceborne_core::geo::Bounds::of(laps.iter().map(|w| w.0)).unwrap(),
            400.0,
            400.0,
            crate::view::Margin::all(30.0),
            17.0,
        );
        let numbers: Vec<u32> = marks(&camera, &laps, Units::Metric, 20.0)
            .iter()
            .filter_map(|m| if let Distance(n) = m.kind { Some(n) } else { None })
            .collect();
        assert_eq!(numbers, [1, 2, 3, 4, 5, 6]);
        assert!(arrows(&c, &way.iter().map(|w| w.0).collect::<Vec<_>>(), 60.0).matches('M').count() > 3);
    }
}
