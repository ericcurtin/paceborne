// SPDX-License-Identifier: Apache-2.0
//! Merrow, an island that does not exist, with a small harbour town. The sample mode shows it, so
//! that maps and routes can be tried without the network and without anybody's street. It is made
//! here from a few numbers, and looks to the rest of the app like the tiles of a server.

use paceborne_core::{geo::Pos, Sport};
use paceborne_formats::course::Course;
use paceborne_map::{
    mvt::{Geometry, Value, Writer},
    net::{Answer, Ask, Fetch},
    relief::{made_up, Encoding},
    source::{Content, Credit, Limits, Origin},
    tile::world,
    Settings, Source, Tile,
};
use std::{f64::consts::TAU, sync::OnceLock};

/// Open sea in the South Atlantic.
pub const PLACE: Pos = Pos { lat: -48.9, lon: -12.3 };
/// The house of the made-up person.
const HOME: usize = node(4, 2);

/// East and north of `PLACE` in metres.
type Spot = (f64, f64);

struct Street {
    name: &'static str,
    class: &'static str,
    detail: &'static str,
    nodes: Vec<usize>,
    line: Vec<Spot>,
    /// Where each node lies in the line.
    at: Vec<usize>,
}

struct Area {
    layer: &'static str,
    class: &'static str,
    detail: &'static str,
    ring: Vec<Spot>,
}

struct Town {
    nodes: Vec<Spot>,
    streets: Vec<Street>,
    areas: Vec<Area>,
    coast: Vec<Spot>,
    houses: Vec<Vec<Spot>>,
    /// Loops from the house, the shortest first, with the metres of each place.
    loops: Vec<Vec<(Spot, f64)>>,
}

const ACROSS: usize = 10;
const UP: usize = 7;

const fn node(across: usize, up: usize) -> usize {
    up * ACROSS + across
}

fn bump(angle: f64, at: f64, wide: f64) -> f64 {
    let mut off = (angle - at).rem_euclid(TAU);
    if off > TAU / 2.0 {
        off -= TAU;
    }
    (-(off / wide).powi(2)).exp()
}

/// Metres from the middle to the sea, counted from the east against the clock.
fn coast(angle: f64) -> f64 {
    2550.0 + 380.0 * (2.0 * angle + 0.6).sin() + 230.0 * (3.0 * angle + 2.1).sin() + 90.0 * (5.0 * angle + 0.4).sin()
        - 620.0 * bump(angle, 4.62, 0.2)
        - 260.0 * bump(angle, 0.9, 0.12)
        + 55.0 * (9.0 * angle).sin()
        + 18.0 * (23.0 * angle).sin()
}

fn round(angle: f64, meters: f64) -> Spot {
    (meters * angle.cos(), meters * angle.sin())
}

fn away(a: Spot, b: Spot) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Metres above the sea.
fn height(p: Spot) -> f64 {
    let r = p.0.hypot(p.1);
    let inland = coast(p.1.atan2(p.0)) - r;
    if inland <= 0.0 {
        return 0.0;
    }
    let hill = |x: f64, y: f64, high: f64, wide: f64| high * (-(away(p, (x, y)) / wide).powi(2)).exp();
    let rough = 5.0 * (p.0 / 190.0).sin() * (p.1 / 160.0).cos() + 2.0 * (p.0 / 61.0 + p.1 / 83.0).sin();
    2.0 + 22.0 * (1.0 - (-inland / 260.0).exp())
        + hill(250.0, 480.0, 168.0, 620.0)
        + hill(-1050.0, 820.0, 92.0, 560.0)
        + hill(1250.0, -150.0, 38.0, 480.0)
        + rough * (inland / 400.0).min(1.0)
}

/// A round curve through the places, and where each of them lies in it.
fn curve(places: &[Spot]) -> (Vec<Spot>, Vec<usize>) {
    const STEPS: usize = 6;
    let get = |i: isize| places[i.clamp(0, places.len() as isize - 1) as usize];
    let (mut line, mut at) = (vec![places[0]], vec![0]);
    for i in 0..places.len() as isize - 1 {
        let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        for step in 1..=STEPS {
            let t = step as f64 / STEPS as f64;
            let one = |a: f64, b: f64, c: f64, d: f64| {
                b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
            };
            line.push((one(a.0, b.0, c.0, d.0), one(a.1, b.1, c.1, d.1)));
        }
        at.push(line.len() - 1);
    }
    (line, at)
}

fn blob(middle: Spot, wide: f64, high: f64, seed: f64) -> Vec<Spot> {
    (0..48)
        .map(|i| {
            let a = f64::from(i) / 48.0 * TAU;
            let r = 1.0 + 0.12 * (3.0 * a + seed).sin() + 0.07 * (5.0 * a - seed).cos();
            (middle.0 + wide * r * a.cos(), middle.1 + high * r * a.sin())
        })
        .collect()
}

/// The same numbers between 0 and 1 each time.
fn chance(n: usize) -> f64 {
    let mut x = (n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    (x % 10_000) as f64 / 10_000.0
}

impl Town {
    fn get() -> &'static Town {
        static TOWN: OnceLock<Town> = OnceLock::new();
        TOWN.get_or_init(Town::new)
    }

    fn street(&mut self, name: &'static str, class: &'static str, detail: &'static str, nodes: Vec<usize>) {
        let places: Vec<Spot> = nodes.iter().map(|n| self.nodes[*n]).collect();
        let (line, at) = curve(&places);
        self.streets.push(Street { name, class, detail, nodes, line, at });
    }

    fn add(&mut self, spots: impl IntoIterator<Item = Spot>) -> Vec<usize> {
        let from = self.nodes.len();
        self.nodes.extend(spots);
        (from..self.nodes.len()).collect()
    }

    fn near(&self, among: &[usize], to: usize) -> usize {
        let to = self.nodes[to];
        among.iter().copied().min_by(|a, b| away(self.nodes[*a], to).total_cmp(&away(self.nodes[*b], to))).unwrap_or(0)
    }

    fn new() -> Town {
        let mut t = Town {
            nodes: vec![],
            streets: vec![],
            areas: vec![],
            coast: (0..360).map(|i| f64::from(i) / 360.0 * TAU).map(|a| round(a, coast(a))).collect(),
            houses: vec![],
            loops: vec![],
        };
        t.grid();
        t.country();
        t.build();
        let ways: [&[usize]; 6] = [
            &[HOME, node(4, 0), node(9, 0), node(9, 3), node(6, 4), HOME],
            &[HOME, node(1, 0), node(0, 3), node(3, 6), node(8, 6), node(9, 1), node(5, 0), HOME],
            &[HOME, node(4, 6), Town::SUMMIT, node(7, 6), node(8, 2), node(5, 1), HOME],
            &[HOME, node(9, 0), Town::EAST, Town::EAST_RING, node(9, 3), node(5, 5), HOME],
            &[HOME, node(0, 0), Town::WEST, Town::WEST_RING, Town::WOOD, node(0, 3), node(3, 1), HOME],
            &[HOME, node(9, 0), Town::EAST, Town::NORTH, Town::NORTH_RING, Town::SUMMIT, node(4, 6), HOME],
        ];
        t.loops = ways.iter().map(|w| t.way(w)).collect();
        t.loops.sort_by(|a, b| a[a.len() - 1].1.total_cmp(&b[b.len() - 1].1));
        t
    }

    /// The streets of the town: ten columns up from the harbour and seven rows along it.
    fn grid(&mut self) {
        let shore = |x: f64| {
            let mut y = -60.0;
            while f64::hypot(x, y) < coast(y.atan2(x)) {
                y -= 4.0;
            }
            y
        };
        let flat = shore(-160.0) + 40.0;
        for up in 0..UP {
            for across in 0..ACROSS {
                let (u, v) = (across as f64, up as f64);
                let x = (u - 5.2) * 158.0 + 20.0 * (v * 1.1 + u * 0.6).sin();
                let keep = (1.0 - v / 4.0).max(0.0);
                let y = shore((u - 5.2) * 158.0) * keep + flat * (1.0 - keep);
                self.nodes.push((x, y + 70.0 + v * 138.0 + 16.0 * (u * 0.9 + v).sin()));
            }
        }
        let rows = [
            ("Quay Road", "secondary", ""),
            ("Rope Walk", "path", "pedestrian"),
            ("Lantern Street", "minor", ""),
            ("Island Road", "secondary", ""),
            ("Orchard Street", "minor", ""),
            ("Meadow Lane", "minor", ""),
            ("Top Road", "tertiary", ""),
        ];
        for (up, (name, class, detail)) in rows.into_iter().enumerate() {
            let all = |from: usize, to: usize| (from..=to).map(|a| node(a, up)).collect();
            if up == 5 {
                // The park lies between.
                self.street(name, class, detail, all(0, 6));
                self.street(name, class, detail, all(8, 9));
            } else {
                self.street(name, class, detail, all(0, ACROSS - 1));
            }
        }
        let columns = [
            ("Gull Lane", "minor"),
            ("Cooper Street", "minor"),
            ("Bell Street", "minor"),
            ("Mill Street", "minor"),
            ("Market Street", "tertiary"),
            ("Harbour Hill", "minor"),
            ("School Lane", "minor"),
            ("Garden Street", "minor"),
            ("Kiln Street", "minor"),
            ("East Lane", "minor"),
        ];
        for (across, (name, class)) in columns.into_iter().enumerate() {
            let most = if across == 7 { 4 } else { UP - 1 };
            self.street(name, class, "", (0..=most).map(|up| node(across, up)).collect());
        }
        // Paths around the pond of the park.
        let corner = |a, u| self.nodes[node(a, u)];
        let middle = ((corner(6, 4).0 + corner(8, 6).0) / 2.0, (corner(7, 4).1 + corner(7, 6).1) / 2.0);
        self.areas.push(Area {
            layer: "landcover",
            class: "grass",
            detail: "park",
            ring: vec![
                corner(6, 4),
                corner(7, 4),
                corner(8, 4),
                corner(8, 5),
                corner(8, 6),
                corner(7, 6),
                corner(6, 6),
            ],
        });
        self.areas.push(Area { layer: "water", class: "lake", detail: "", ring: blob(middle, 62.0, 40.0, 1.0) });
        let ring = self.add((0..8).map(|i| f64::from(i) / 8.0 * TAU).map(|a| {
            let (x, y) = round(a, 1.0);
            (middle.0 + 92.0 * x, middle.1 + 70.0 * y)
        }));
        let mut around = ring.clone();
        around.push(ring[0]);
        self.street("Pond Path", "path", "footway", around);
        for gate in [node(7, 4), node(8, 5), node(7, 6), node(6, 5)] {
            let to = self.near(&ring, gate);
            self.street("", "path", "footway", vec![gate, to]);
        }
    }

    // Nodes of the country, in the order in which `country` adds them after the town and the park.
    const COUNTRY: usize = ACROSS * UP + 8;
    const RING: usize = 17;
    const COAST: usize = 33;
    const EAST: usize = Town::COUNTRY + Town::RING + 7;
    const EAST_RING: usize = Town::COUNTRY + 3;
    const NORTH: usize = Town::COUNTRY + Town::RING + 16;
    const NORTH_RING: usize = Town::COUNTRY + 8;
    const WEST: usize = Town::COUNTRY + Town::RING + 26;
    const WEST_RING: usize = Town::COUNTRY + 13;
    const SUMMIT: usize = Town::COUNTRY + Town::RING + Town::COAST;
    const WOOD: usize = Town::SUMMIT + 2;

    fn country(&mut self) {
        // From the east end of the town around the north to its west end.
        let (east, west) = (-0.62, 3.86);
        let angle = |i: usize, of: usize| east + (west - east) * i as f64 / (of - 1) as f64;
        let ring = self.add((0..Town::RING).map(|i| angle(i, Town::RING)).map(|a| round(a, coast(a) * 0.62)));
        let shore = self.add((0..Town::COAST).map(|i| angle(i, Town::COAST)).map(|a| {
            let r = coast(a) - 75.0 - 25.0 * (a * 11.0).sin();
            round(a, r)
        }));
        let summit = self.add([(250.0, 480.0), (120.0, -150.0), (-1050.0, 380.0), (-1080.0, 860.0), (-520.0, 700.0)]);
        let mut road = vec![node(9, 3)];
        road.extend(&ring);
        road.push(node(0, 3));
        self.street("Island Road", "secondary", "", road);
        let mut path = vec![node(9, 0)];
        path.extend(&shore);
        path.push(node(0, 0));
        self.street("Coast Path", "path", "path", path);
        let lanes = [
            ("Skerry Lane", 3, "minor"),
            ("Heron Lane", 5, "track"),
            ("Chapel Lane", 8, "minor"),
            ("Drover's Way", 10, "track"),
            ("Beach Lane", 13, "minor"),
        ];
        for (name, i, class) in lanes {
            let to = self.near(&shore, ring[i]);
            let (a, b) = (self.nodes[ring[i]], self.nodes[to]);
            let bend = self.add([((a.0 + b.0) / 2.0 + 40.0, (a.1 + b.1) / 2.0 - 30.0)]);
            self.street(name, class, "", vec![ring[i], bend[0], to]);
        }
        self.street("Summit Path", "path", "path", vec![node(4, 6), summit[1], summit[0], ring[8]]);
        self.street("", "path", "path", vec![node(7, 6), summit[0], summit[4], summit[3], ring[12]]);
        self.street("Wood Lane", "track", "", vec![node(0, 6), summit[2], ring[13]]);
        self.street("", "path", "path", vec![summit[2], summit[3]]);
        // A village in the north with three short streets.
        let (n, s) = (self.nodes[ring[8]], self.nodes[ring[7]]);
        let ends = self.add([
            (n.0 - 60.0, n.1 + 190.0),
            (s.0 - 30.0, s.1 + 170.0),
            (n.0 + 70.0, n.1 - 170.0),
            (s.0 - 20.0, s.1 - 160.0),
        ]);
        self.street("Church Row", "minor", "", vec![ring[8], ends[0], ends[1], ring[7]]);
        self.street("Well Lane", "minor", "", vec![ring[8], ends[2], ends[3], ring[7]]);

        let mut town: Vec<Spot> = (0..ACROSS).map(|a| self.nodes[node(a, 0)]).collect();
        town.extend((1..UP).map(|u| self.nodes[node(ACROSS - 1, u)]));
        town.extend((0..ACROSS - 1).rev().map(|a| self.nodes[node(a, UP - 1)]));
        town.extend((1..UP - 1).rev().map(|u| self.nodes[node(0, u)]));
        let middle = ((n.0 + s.0) / 2.0, (n.1 + s.1) / 2.0);
        let area = |layer, class, detail, ring| Area { layer, class, detail, ring };
        let mut areas = vec![
            area("landuse", "residential", "", town),
            area("landuse", "residential", "", blob(middle, 330.0, 260.0, 2.0)),
            area("landcover", "wood", "", blob((-1060.0, 640.0), 520.0, 430.0, 0.5)),
            area("landcover", "wood", "", blob((760.0, 830.0), 260.0, 180.0, 2.6)),
            area("landcover", "grass", "heath", blob((250.0, 500.0), 430.0, 300.0, 4.0)),
            area("landcover", "farmland", "", blob((1350.0, 200.0), 330.0, 380.0, 1.2)),
            area("landcover", "farmland", "", blob((-250.0, 1500.0), 360.0, 260.0, 3.2)),
            area("landcover", "wetland", "", blob((-1500.0, -150.0), 200.0, 130.0, 5.2)),
        ];
        // A beach along the western shore.
        let sand = |a: f64, off: f64| round(a, coast(a) - off);
        let part = |i: i32| 3.05 + 0.6 * f64::from(i) / 24.0;
        let mut beach: Vec<Spot> = (0..=24).map(|i| sand(part(i), 0.0)).collect();
        beach.extend((0..=24).rev().map(|i| sand(part(i), 48.0 * (f64::from(i) / 24.0 * TAU / 2.0).sin())));
        areas.push(area("landcover", "sand", "", beach));
        self.areas.splice(0..0, areas);
    }

    /// Houses along the streets.
    fn build(&mut self) {
        let park = self.areas.iter().find(|a| a.detail == "park").map(|a| a.ring.clone()).unwrap_or_default();
        let lines: Vec<(Spot, Spot)> =
            self.streets.iter().flat_map(|s| s.line.windows(2).map(|w| (w[0], w[1]))).collect();
        let mut middles: Vec<Spot> = Vec::new();
        let mut n = 0;
        for s in self.streets.iter().filter(|s| matches!(s.class, "minor" | "tertiary" | "secondary")) {
            let mut left = 14.0;
            for w in s.line.windows(2) {
                let (a, b, long) = (w[0], w[1], away(w[0], w[1]));
                let (x, y) = ((b.0 - a.0) / long, (b.1 - a.1) / long);
                while left < long {
                    n += 1;
                    let (wide, deep) = (5.5 + 4.0 * chance(n), 4.5 + 3.0 * chance(n + 7919));
                    for side in [-1.0, 1.0] {
                        let off = side * (deep + 9.0 + 3.0 * chance(n + 31));
                        let at = (a.0 + x * left - y * off, a.1 + y * left + x * off);
                        let free = middles.iter().all(|m| away(*m, at) > 17.0)
                            && lines.iter().all(|l| paceborne_core::geo::off_line(at, l.0, l.1) > deep + 6.0)
                            && at.0.hypot(at.1) + 25.0 < coast(at.1.atan2(at.0))
                            && !inside(&park, at);
                        let town =
                            s.name != "Island Road" || self.nodes[..ACROSS * UP].iter().any(|q| away(*q, at) < 120.0);
                        if free && town && chance(n * 3 + side as usize) > 0.12 {
                            middles.push(at);
                            let corner = |u: f64, v: f64| (at.0 + x * u - y * v, at.1 + y * u + x * v);
                            self.houses.push(vec![
                                corner(-wide, -deep),
                                corner(wide, -deep),
                                corner(wide, deep),
                                corner(-wide, deep),
                            ]);
                        }
                    }
                    left += 21.0 + 8.0 * chance(n + 101);
                }
                left -= long;
            }
        }
    }

    /// The shortest way over some nodes.
    fn way(&self, over: &[usize]) -> Vec<(Spot, f64)> {
        let mut links: Vec<Vec<(usize, f64, usize, usize)>> = vec![vec![]; self.nodes.len()];
        for (s, street) in self.streets.iter().enumerate() {
            for (i, pair) in street.nodes.windows(2).enumerate() {
                let line = &street.line[street.at[i]..=street.at[i + 1]];
                let long: f64 = line.windows(2).map(|w| away(w[0], w[1])).sum();
                links[pair[0]].push((pair[1], long, s, i));
                links[pair[1]].push((pair[0], long, s, i));
            }
        }
        let mut out: Vec<(Spot, f64)> = vec![(self.nodes[over[0]], 0.0)];
        for leg in over.windows(2) {
            let mut best = vec![(f64::INFINITY, None); self.nodes.len()];
            let mut done = vec![false; self.nodes.len()];
            best[leg[0]].0 = 0.0;
            while let Some(at) = (0..best.len())
                .filter(|i| !done[*i] && best[*i].0.is_finite())
                .min_by(|a, b| best[*a].0.total_cmp(&best[*b].0))
            {
                done[at] = true;
                if at == leg[1] {
                    break;
                }
                for (to, long, s, i) in &links[at] {
                    if best[at].0 + long < best[*to].0 {
                        best[*to] = (best[at].0 + long, Some((at, *s, *i)));
                    }
                }
            }
            let mut back = Vec::new();
            let mut at = leg[1];
            while let Some((from, s, i)) = best[at].1 {
                let street: &Street = &self.streets[s];
                let mut line = street.line[street.at[i]..=street.at[i + 1]].to_vec();
                if street.nodes[i] == from {
                    line.reverse();
                }
                line.pop();
                back.push((at, line));
                at = from;
            }
            for (_, line) in back.into_iter().rev() {
                for p in line.into_iter().rev() {
                    let (last, meters) = out[out.len() - 1];
                    let long = away(last, p);
                    // Long straight streets get places between, so that the heights are right there.
                    let parts = (long / 40.0).ceil().max(1.0) as u32;
                    for i in 1..=parts {
                        let part = f64::from(i) / f64::from(parts);
                        let q = (last.0 + (p.0 - last.0) * part, last.1 + (p.1 - last.1) * part);
                        out.push((q, meters + long * part));
                    }
                }
            }
        }
        out
    }
}

/// Whether a place lies in a ring.
fn inside(ring: &[Spot], p: Spot) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            odd = !odd;
        }
    }
    odd
}

/// The loop from the house that fits best to a length, or the next best.
pub fn loop_for(meters: f64, second: bool) -> usize {
    let loops = &Town::get().loops;
    let off = |i: usize| (loops[i][loops[i].len() - 1].1 - meters).abs();
    let mut order: Vec<usize> = (0..loops.len()).collect();
    order.sort_by(|a, b| off(*a).total_cmp(&off(*b)));
    order[usize::from(second)]
}

/// Where somebody is after some metres on a loop, and how high, with the small errors that
/// satellites make. Each seed has its own.
pub fn walk(meters: f64, which: usize, seed: f64) -> (Pos, f64) {
    let way = &Town::get().loops[which];
    let at = meters.rem_euclid(way[way.len() - 1].1);
    let i = way.partition_point(|w| w.1 <= at).clamp(1, way.len() - 1);
    let (a, b) = (way[i - 1], way[i]);
    let part = ((at - a.1) / (b.1 - a.1).max(1e-6)).clamp(0.0, 1.0);
    let wrong = |s: f64| 1.7 * (meters / 47.0 + seed * 9.0 + s).sin() + 0.9 * (meters / 17.0 + s * 3.0).sin();
    let p = (a.0 .0 + (b.0 .0 - a.0 .0) * part, a.0 .1 + (b.0 .1 - a.0 .1) * part);
    (Pos::from_flat(PLACE, (p.0 + wrong(0.0), p.1 + wrong(2.0))), height(p))
}

/// Puts the places of a made-up recording on the streets.
pub fn lay(points: &mut [paceborne_core::Point], seed: f64) {
    let Some(long) = points.last().map(|p| p.dist) else { return };
    let which = loop_for(long, seed.fract() > 0.6);
    for p in points {
        if p.pos.is_some() {
            p.pos = Some(walk(p.dist, which, seed).0);
        }
    }
}

/// Two routes that somebody might have kept.
pub fn routes() -> Vec<crate::ways::Saved> {
    let named =
        [("Up to the summit", loop_for(5000.0, false), true), ("The long way round", loop_for(11_000.0, false), false)];
    named
        .into_iter()
        .enumerate()
        .map(|(n, (name, which, starred))| {
            let way = &Town::get().loops[which];
            let places = way.iter().map(|w| (Pos::from_flat(PLACE, w.0), Some(height(w.0) as f32)));
            let course = Course::new(name, Sport::Run, places);
            crate::ways::Saved { id: format!("sample-{n}"), starred, ..crate::ways::Saved::from_course(course, n) }
        })
        .collect()
}

/// Two segments on ways that the made-up runs often take.
pub fn segments() -> Vec<paceborne_route::Segment> {
    let named =
        [("Up Lantern Hill", loop_for(5000.0, false), 0.12, 0.4), ("East shore", loop_for(11_000.0, false), 0.28, 0.4)];
    named
        .into_iter()
        .enumerate()
        .filter_map(|(n, (name, which, from, to))| {
            let way = &Town::get().loops[which];
            let long = way.last()?.1;
            let part = way.iter().filter(|w| w.1 >= long * from && w.1 <= long * to);
            let points: Vec<_> = part
                .map(|w| paceborne_core::Point {
                    pos: Some(Pos::from_flat(PLACE, w.0)),
                    dist: w.1,
                    alt: Some(height(w.0) as f32),
                    ..Default::default()
                })
                .collect();
            paceborne_route::Segment::cut(&format!("sample-{n}"), name, Sport::Run, &points, 0.0, f64::INFINITY)
        })
        .collect()
}

/// Writes places as the units of a tile.
struct Pen {
    left: f64,
    top: f64,
    side: f64,
}

const SIDE: f64 = 4096.0;
const EDGE: f64 = 96.0;

impl Pen {
    fn at(&self, p: Spot) -> (f64, f64) {
        let (x, y) = world(Pos::from_flat(PLACE, p));
        ((x - self.left) / self.side * SIDE, (y - self.top) / self.side * SIDE)
    }

    fn whole(p: (f64, f64)) -> (i32, i32) {
        (p.0.round() as i32, p.1.round() as i32)
    }

    fn ring(&self, ring: &[Spot]) -> Option<Vec<(i32, i32)>> {
        let all: Vec<(i32, i32)> = ring.iter().map(|p| Pen::whole(self.at(*p))).collect();
        let near = |get: fn(&(i32, i32)) -> i32| {
            let low = all.iter().map(get).min().unwrap_or(0);
            let high = all.iter().map(get).max().unwrap_or(0);
            f64::from(low) < SIDE + EDGE && f64::from(high) > -EDGE && high - low > 3
        };
        let far = all.iter().any(|p| p.0.abs().max(p.1.abs()) > 1 << 26);
        (!far && near(|p| p.0) && near(|p| p.1)).then_some(all)
    }

    /// The parts of a line that lie in the tile or close to it.
    fn line(&self, line: &[Spot]) -> Vec<Vec<(i32, i32)>> {
        let all: Vec<(f64, f64)> = line.iter().map(|p| self.at(*p)).collect();
        let mut out: Vec<Vec<(i32, i32)>> = Vec::new();
        let mut open = false;
        for w in all.windows(2) {
            let ((ax, ay), (bx, by)) = (w[0], w[1]);
            let (mut from, mut to) = (0.0f64, 1.0f64);
            for (p, d) in [(ax, bx - ax), (ay, by - ay)] {
                if d.abs() < 1e-9 {
                    if !(-EDGE..=SIDE + EDGE).contains(&p) {
                        from = 2.0;
                    }
                } else {
                    let (t0, t1) = ((-EDGE - p) / d, (SIDE + EDGE - p) / d);
                    from = from.max(t0.min(t1));
                    to = to.min(t0.max(t1));
                }
            }
            if from >= to {
                open = false;
                continue;
            }
            let on = |t: f64| Pen::whole((ax + (bx - ax) * t, ay + (by - ay) * t));
            if !open || from > 0.0 {
                out.push(vec![on(from)]);
            }
            if let Some(part) = out.last_mut() {
                if part.last() != Some(&on(to)) {
                    part.push(on(to));
                }
            }
            open = to >= 1.0;
        }
        out.retain(|p| p.len() > 1);
        out
    }
}

/// The vector tile, in the open layout that most servers use.
fn draw(tile: Tile) -> Vec<u8> {
    use Value::{Number, Text};
    let town = Town::get();
    let (left, top, side) = tile.square();
    let pen = Pen { left, top, side };
    let mut w = Writer::default();
    let z = tile.z;
    let (low, high) = (-EDGE as i32, (SIDE + EDGE) as i32);
    let mut sea = vec![vec![(low, low), (high, low), (high, high), (low, high)]];
    // The angle runs against the clock, so on the tile the island turns the other way than the sea.
    sea.extend(pen.ring(&town.coast));
    w.add("water", Geometry::Polygons, &[("class", Text("ocean"))], &sea);
    let tags = |class: &'static str, detail: &'static str| {
        let mut tags = vec![("class", Text(class))];
        if !detail.is_empty() {
            tags.push(("subclass", Text(detail)));
        }
        tags
    };
    if z >= 10 {
        for a in &town.areas {
            if let Some(ring) = pen.ring(&a.ring) {
                w.add(a.layer, Geometry::Polygons, &tags(a.class, a.detail), &[ring]);
            }
        }
    }
    for s in &town.streets {
        let from = match s.class {
            "secondary" => 9,
            "tertiary" => 11,
            _ if s.name == "Coast Path" => 11,
            _ => 13,
        };
        let trail = match (s.name, s.detail) {
            ("Coast Path", _) => Some(("rwn", "Merrow Coast Trail", "MCT")),
            ("Summit Path", _) | ("", "path") => Some(("lwn", "Lantern Hill Trail", "")),
            ("Island Road", _) => Some(("lcn", "Round the Island", "1")),
            _ => None,
        };
        let parts = if z < from && (trail.is_none() || z < 12) { vec![] } else { pen.line(&s.line) };
        if parts.is_empty() {
            continue;
        }
        let trail = trail.map_or(vec![], |t| {
            vec![("route_1_network", Text(t.0)), ("route_1_name", Text(t.1)), ("route_1_ref", Text(t.2))]
        });
        if z < from {
            w.add("transportation_name", Geometry::Lines, &trail, &parts);
            continue;
        }
        let mut tags = tags(s.class, s.detail);
        let rough = s.class == "track" || s.detail == "path";
        tags.push(("surface", Text(if rough { "unpaved" } else { "paved" })));
        let grade = [("Summit Path", "2"), ("Coast Path", "1-")].iter().find(|g| g.0 == s.name);
        let plain = tags.len();
        tags.extend(grade.map(|g| ("mtb_scale", Text(g.1))));
        w.add("transportation", Geometry::Lines, &tags, &parts);
        if !s.name.is_empty() || !trail.is_empty() {
            tags.truncate(plain - 1);
            tags.push(("name", Text(s.name)));
            tags.extend(trail);
            w.add("transportation_name", Geometry::Lines, &tags, &parts);
        }
    }
    if z >= 14 {
        for house in &town.houses {
            if let Some(ring) = pen.ring(house) {
                w.add("building", Geometry::Polygons, &[], &[ring]);
            }
        }
    }
    let mut point = |layer: &str, from: u8, tags: &[(&str, Value)], at: Spot| {
        let p = pen.at(at);
        if z >= from && (0.0..SIDE).contains(&p.0) && (0.0..SIDE).contains(&p.1) {
            w.add(layer, Geometry::Points, tags, &[vec![Pen::whole(p)]]);
        }
    };
    let place = |class, name, rank| [("class", Text(class)), ("name", Text(name)), ("rank", Number(rank))];
    let middle = |a: usize, b: usize| {
        let (a, b) = (town.nodes[a], town.nodes[b]);
        ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
    };
    point("place", 5, &place("island", "Merrow", 3.0), (-450.0, 250.0));
    point("place", 8, &place("town", "Merrow Quay", 5.0), middle(node(4, 3), node(5, 3)));
    point("place", 11, &place("village", "Northend", 8.0), middle(Town::NORTH_RING, Town::NORTH_RING - 1));
    let peak =
        [("class", Text("peak")), ("name", Text("Lantern Hill")), ("ele", Number(height((250.0, 480.0)).round()))];
    point("mountain_peak", 12, &peak, (250.0, 480.0));
    let view = [("class", Text("attraction")), ("subclass", Text("viewpoint"))];
    point("poi", 14, &view, (262.0, 470.0));
    for at in [middle(node(4, 0), node(5, 0)), town.nodes[node(7, 4)], town.nodes[Town::NORTH_RING]] {
        let tap = [("class", Text("drinking_water")), ("subclass", Text("drinking_water"))];
        point("poi", 14, &tap, (at.0 + 12.0, at.1 + 12.0));
    }
    let shops = [
        ("cafe", "Slipway Cafe", middle(node(3, 0), node(4, 0))),
        ("cafe", "The Warm Oven", town.nodes[node(6, 3)]),
        ("bicycle", "Quay Cycles", middle(node(5, 2), node(6, 2))),
        ("toilets", "", town.nodes[node(2, 1)]),
    ];
    for (class, name, at) in shops {
        point(
            "poi",
            14,
            &[("class", Text(class)), ("subclass", Text(class)), ("name", Text(name))],
            (at.0 - 12.0, at.1 + 12.0),
        );
    }
    let shore = coast(4.62);
    point("water_name", 12, &[("class", Text("bay")), ("name", Text("Harbour"))], round(4.62, shore + 330.0));
    w.finish()
}

/// Answers like a server, from the island above.
pub struct Island;

const MAP: &str = "https://sample.invalid/map/{z}/{x}/{y}";
const HEIGHTS: &str = "https://sample.invalid/heights/{z}/{x}/{y}";

impl Fetch for Island {
    fn fetch(&self, ask: &Ask) -> Result<Answer, String> {
        let mut parts = ask.url.rsplit('/');
        let mut number = || parts.next().and_then(|p| p.parse::<u32>().ok());
        let (y, x, z) = (number(), number(), number());
        let tile = match (z, x, y) {
            (Some(z), Some(x), Some(y)) => Tile::new(z as u8, x, y),
            _ => None,
        };
        let Some(tile) = tile else { return Ok(Answer { status: 404, ..Answer::default() }) };
        let body = if parts.next() == Some("heights") {
            made_up(tile, 128, |p| height(p.flat(PLACE))).write()
        } else {
            draw(tile)
        };
        Ok(Answer { status: 200, body, ..Answer::default() })
    }
}

/// The settings of the sample mode: this island and nothing else.
pub fn settings() -> Settings {
    let source = |id: &str, url: &str, content, deepest, text: &str| Source {
        id: id.into(),
        name: "Sample island".into(),
        origin: Origin::Tiles(url.into()),
        content,
        deepest,
        credits: vec![Credit { text: text.into(), link: String::new() }],
        offline: Some(Limits { tiles: 3000, bytes: 50_000_000 }),
        keep_days: 60,
        terms: String::new(),
    };
    Settings {
        online: true,
        map: source("sample-map", MAP, Content::Vector, 14, "Made-up island, sample data"),
        heights: Some(source(
            "sample-heights",
            HEIGHTS,
            Content::Heights(Encoding::Terrarium),
            13,
            "Made-up island, sample data",
        )),
        photos: None,
        ..Settings::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_map::{cache::Cache, Maps};
    use paceborne_route::{
        plan::{area_around, router, Land},
        Mode, Pace, Profile,
    };
    use std::sync::Arc;

    fn maps() -> Maps {
        Maps::with(Cache::in_memory(50 << 20).unwrap(), settings(), Arc::new(Island))
    }

    #[test]
    fn loops_stay_on_land_and_come_home() {
        let town = Town::get();
        assert_eq!(town.loops.len(), 6);
        assert!(town.houses.len() > 300, "{}", town.houses.len());
        for way in &town.loops {
            let long = way[way.len() - 1].1;
            assert!((2000.0..16_000.0).contains(&long), "{long}");
            assert!(away(way[0].0, way[way.len() - 1].0) < 1.0);
            let wet = |w: &(Spot, f64)| w.0 .0.hypot(w.0 .1) - coast(w.0 .1.atan2(w.0 .0));
            let wettest = way.iter().map(wet).fold(f64::MIN, f64::max);
            // A street may cut across a small cove.
            assert!(wettest < 30.0, "{wettest} m into the sea");
            let longest = way.windows(2).map(|w| away(w[0].0, w[1].0)).fold(0.0, f64::max);
            assert!(longest < 90.0, "{longest}");
        }
        assert!(height((250.0, 480.0)) > 150.0 && height((9000.0, 0.0)) == 0.0);
    }

    #[test]
    fn places_have_the_name_of_their_town() {
        let (maps, town) = (maps(), Town::get());
        let name = |n: usize| maps.whereabouts(Pos::from_flat(PLACE, town.nodes[n]));
        assert_eq!(name(HOME).as_deref(), Some("Merrow Quay"));
        assert_eq!(name(Town::NORTH_RING).as_deref(), Some("Northend"));
        assert_eq!(maps.whereabouts(Pos::from_flat(PLACE, (30_000.0, 0.0))), None);
    }

    #[test]
    fn trails_of_the_island() {
        let (low, high) = (Pos::from_flat(PLACE, (-3000.0, -3000.0)), Pos::from_flat(PLACE, (3000.0, 3000.0)));
        let area = paceborne_core::geo::Bounds { south: low.lat, west: low.lon, north: high.lat, east: high.lon };
        let found = paceborne_map::trails::find(&maps(), area).unwrap();
        assert_eq!(found.gaps, 0);
        let of = |name: &str| found.trails.iter().find(|t| t.name == name).unwrap();
        assert_eq!(found.trails.len(), 3);
        let coast = of("Merrow Coast Trail");
        assert_eq!((coast.lines.len(), coast.number.as_str()), (1, "MCT"));
        let path = Town::get().streets.iter().filter(|s| s.name == "Coast Path");
        let long: f64 = path.flat_map(|s| s.line.windows(2)).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
        assert!((coast.meters / long - 1.0).abs() < 0.02, "{} {long}", coast.meters);
        assert!(of("Round the Island").net.bike);
        assert!(!of("Lantern Hill Trail").lines.is_empty());
    }

    #[test]
    fn routes_can_be_planned_on_the_island() {
        let maps = maps();
        let town = Town::get();
        let at = |n: usize| Pos::from_flat(PLACE, town.nodes[n]);
        let places = [at(HOME), at(Town::SUMMIT), at(Town::EAST)];
        let land = Land::load(&maps, area_around(&places).unwrap()).unwrap();
        assert_eq!((land.gaps, land.has_heights), (0, true));
        let mut r = router(&land, Profile::new(Mode::Run), None);
        let plan = land.route(&maps, &mut r, &places, &Pace::usual(Sport::Run)).unwrap();
        assert!((2500.0..9000.0).contains(&plan.course.meters()), "{}", plan.course.meters());
        assert!(plan.profile.unwrap().up > 80.0);
        assert!(plan.course.cues.iter().any(|c| c.name == "Summit Path"), "{:?}", plan.course.cues);
        let loops = land.loops(&maps, &mut r, at(HOME), 5000.0, 3, &Pace::usual(Sport::Run)).unwrap();
        assert!(!loops.is_empty());
    }
}
