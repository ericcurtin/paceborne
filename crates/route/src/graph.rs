// SPDX-License-Identifier: Apache-2.0
//! The network of roads and paths, made on the device from the vector tiles of the map.
//!
//! Tiles are made for looking at, so three things have to be mended: lines are cut at the edges of
//! tiles, corners on straight lines are left out even where another way begins there, and names
//! lie in a layer of their own.

use paceborne_core::geo::Pos;
use paceborne_map::{
    draw::surroundings,
    features::{Access, Features, LineName, Road, Surface, Way, SIDE},
    tile::{place, world, Tile},
};
use std::collections::HashMap;

/// The zoom of the tiles that have every path.
pub const ZOOM: u8 = 14;

/// Units of the network: 4096 along one side of a tile at zoom 14, less than a metre each.
type Pt = (i32, i32);

/// What the parts of one way have in common.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub road: Road,
    pub surface: Surface,
    /// A drive or a parking aisle.
    pub minor: bool,
    pub bridge: bool,
    pub tunnel: bool,
    /// 1 along the line, -1 against it, 0 for both ways.
    pub oneway: i8,
    pub access: Access,
    pub foot: Access,
    pub bicycle: Access,
    /// How rough a path is, from 0 to 6, where the map says it.
    pub grade: Option<u8>,
}

/// A way between two nodes, with nothing to decide on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub a: u32,
    pub b: u32,
    pub meters: f32,
    pub info: u32,
    /// A number for `Graph::name`, or `u32::MAX`.
    pub name: u32,
    /// In a park, a wood or a field, and at the water.
    pub green: bool,
    pub water: bool,
    from: u32,
    to: u32,
}

#[derive(Default)]
pub struct Graph {
    /// The corner that all units are counted from, in tiles.
    origin: (u32, u32),
    /// Metres of one unit in the middle.
    unit: f64,
    nodes: Vec<Pt>,
    /// Metres above the sea at each node, when known.
    heights: Vec<f32>,
    pub edges: Vec<Edge>,
    points: Vec<Pt>,
    infos: Vec<Info>,
    names: Vec<String>,
    /// For each node a range in `links`.
    starts: Vec<u32>,
    links: Vec<u32>,
    /// Edges by squares of the ground, to find what is near.
    squares: HashMap<Pt, Vec<u32>>,
}

/// The side of a square of the index in units.
const SQUARE: i32 = 512;
/// Two ends this near in units are the same place.
const NEAR: i32 = 3;

/// A piece of a way that is still to be cut.
struct Piece {
    points: Vec<Pt>,
    info: u32,
    deck: (bool, bool, i8),
}

fn square(p: Pt, side: i32) -> Pt {
    (p.0.div_euclid(side), p.1.div_euclid(side))
}

/// All squares that a line touches, or a few more.
fn squares(a: Pt, b: Pt, side: i32, room: i32) -> impl Iterator<Item = Pt> {
    let (x0, x1) = (a.0.min(b.0) - room, a.0.max(b.0) + room);
    let (y0, y1) = (a.1.min(b.1) - room, a.1.max(b.1) + room);
    let (from, to) = (square((x0, y0), side), square((x1, y1), side));
    (from.1..=to.1).flat_map(move |y| (from.0..=to.0).map(move |x| (x, y)))
}

/// How far `p` is from the line, and at which part of it.
fn off_line(p: Pt, a: Pt, b: Pt) -> (f64, f64) {
    let (dx, dy) = (f64::from(b.0 - a.0), f64::from(b.1 - a.1));
    let (px, py) = (f64::from(p.0 - a.0), f64::from(p.1 - a.1));
    let long = dx * dx + dy * dy;
    let t = if long == 0.0 { 0.0 } else { ((px * dx + py * dy) / long).clamp(0.0, 1.0) };
    ((px - t * dx).hypot(py - t * dy), t)
}

/// Where two lines cross, as parts of both.
fn crossing(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<(f64, f64)> {
    let v = |p: Pt, q: Pt| (f64::from(q.0 - p.0), f64::from(q.1 - p.1));
    let (r, s, q) = (v(a, b), v(c, d), v(a, c));
    let cross = r.0 * s.1 - r.1 * s.0;
    if cross.abs() < 1e-9 {
        return None;
    }
    let t = (q.0 * s.1 - q.1 * s.0) / cross;
    let u = (q.0 * r.1 - q.1 * r.0) / cross;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u))
}

/// Cuts a line at the edges of its tile. The buffer around a tile belongs to the neighbours.
fn clip(part: &[Pt], mut each: impl FnMut(Vec<Pt>)) {
    let mut line: Vec<Pt> = Vec::new();
    for w in part.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dy) = (f64::from(b.0 - a.0), f64::from(b.1 - a.1));
        let (mut from, mut to) = (0.0f64, 1.0f64);
        let mut inside = true;
        for (p, d) in [(f64::from(a.0), dx), (f64::from(a.1), dy)] {
            let side = f64::from(SIDE);
            if d == 0.0 {
                inside &= (0.0..=side).contains(&p);
            } else {
                let (t0, t1) = ((0.0 - p) / d, (side - p) / d);
                from = from.max(t0.min(t1));
                to = to.min(t0.max(t1));
            }
        }
        if !inside || from > to {
            if line.len() > 1 {
                each(std::mem::take(&mut line));
            }
            line.clear();
            continue;
        }
        let at = |t: f64| ((f64::from(a.0) + dx * t).round() as i32, (f64::from(a.1) + dy * t).round() as i32);
        if from > 0.0 || line.is_empty() {
            if line.len() > 1 {
                each(std::mem::take(&mut line));
            }
            line = vec![at(from)];
        }
        let end = at(to);
        if line.last() != Some(&end) {
            line.push(end);
        }
        if to < 1.0 {
            if line.len() > 1 {
                each(std::mem::take(&mut line));
            }
            line.clear();
        }
    }
    if line.len() > 1 {
        each(line);
    }
}

fn info(w: &Way) -> Info {
    Info {
        road: w.road,
        surface: w.surface,
        minor: w.minor,
        bridge: w.bridge,
        tunnel: w.tunnel,
        oneway: w.oneway,
        access: w.access,
        foot: w.foot,
        bicycle: w.bicycle,
        grade: w.grade,
    }
}

impl Graph {
    /// Makes the network of all tiles. They have to be at `ZOOM`.
    pub fn new(tiles: &[(Tile, &Features)]) -> Graph {
        let tiles: Vec<&(Tile, &Features)> = tiles.iter().filter(|t| t.0.z == ZOOM).collect();
        let Some(x0) = tiles.iter().map(|t| t.0.x).min() else { return Graph::default() };
        let y0 = tiles.iter().map(|t| t.0.y).min().unwrap_or(0);
        let y1 = tiles.iter().map(|t| t.0.y).max().unwrap_or(0);
        let middle = Tile { z: ZOOM, x: x0, y: (y0 + y1) / 2 };
        let mut g = Graph { origin: (x0, y0), unit: middle.meters() / f64::from(SIDE), ..Graph::default() };

        let mut pieces = Vec::new();
        let mut infos: Vec<Info> = Vec::new();
        for (tile, features) in &tiles {
            let left = ((tile.x - x0) as i32 * SIDE, (tile.y - y0) as i32 * SIDE);
            for way in features.ways.iter().filter(|w| w.road.is_way()) {
                let i = info(way);
                let at = infos.iter().position(|k| *k == i).unwrap_or_else(|| {
                    infos.push(i);
                    infos.len() - 1
                });
                for part in features.parts(&way.parts) {
                    clip(part, |line| {
                        let points = line.into_iter().map(|p| (p.0 + left.0, p.1 + left.1)).collect();
                        pieces.push(Piece { points, info: at as u32, deck: (way.bridge, way.tunnel, way.level) });
                    });
                }
            }
        }
        g.infos = infos;
        join_at_edges(&mut pieces);
        cut_at_crossings(&mut pieces);
        g.connect(pieces);
        g.describe(&tiles);
        g
    }

    /// Makes nodes where ways meet or end, and edges between them.
    fn connect(&mut self, pieces: Vec<Piece>) {
        let mut uses: HashMap<Pt, u32> = HashMap::new();
        for p in &pieces {
            for (i, at) in p.points.iter().enumerate() {
                // An end always is a node.
                *uses.entry(*at).or_default() += if i == 0 || i + 1 == p.points.len() { 2 } else { 1 };
            }
        }
        let mut ids: HashMap<Pt, u32> = HashMap::new();
        for p in &pieces {
            let mut from = 0;
            for i in 1..p.points.len() {
                if uses[&p.points[i]] < 2 {
                    continue;
                }
                let line = &p.points[from..=i];
                let mut id = |at: Pt| {
                    *ids.entry(at).or_insert_with(|| {
                        self.nodes.push(at);
                        self.nodes.len() as u32 - 1
                    })
                };
                let (a, b) = (id(line[0]), id(line[line.len() - 1]));
                let start = self.points.len() as u32;
                self.points.extend_from_slice(line);
                let units: f64 =
                    line.windows(2).map(|w| f64::from(w[1].0 - w[0].0).hypot(f64::from(w[1].1 - w[0].1))).sum();
                self.edges.push(Edge {
                    a,
                    b,
                    meters: (units * self.unit) as f32,
                    info: p.info,
                    name: u32::MAX,
                    green: false,
                    water: false,
                    from: start,
                    to: self.points.len() as u32,
                });
                from = i;
            }
        }
        // The links of each node, one after the other in one list.
        let mut starts = vec![0u32; self.nodes.len() + 1];
        for e in &self.edges {
            starts[e.a as usize + 1] += 1;
            starts[e.b as usize + 1] += 1;
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let mut next = starts.clone();
        self.links = vec![0; self.edges.len() * 2];
        for (i, e) in self.edges.iter().enumerate() {
            for n in [e.a, e.b] {
                self.links[next[n as usize] as usize] = i as u32;
                next[n as usize] += 1;
            }
        }
        self.starts = starts;
        for i in 0..self.edges.len() {
            let line = self.points[self.edges[i].from as usize..self.edges[i].to as usize].to_vec();
            for w in line.windows(2) {
                for s in squares(w[0], w[1], SQUARE, 0) {
                    let list = self.squares.entry(s).or_default();
                    if list.last() != Some(&(i as u32)) {
                        list.push(i as u32);
                    }
                }
            }
        }
    }

    /// Finds the names of the edges and what is around them.
    fn describe(&mut self, tiles: &[&(Tile, &Features)]) {
        const GRID: usize = 128;
        let around: HashMap<(u32, u32), Vec<u8>> =
            tiles.iter().map(|(t, f)| ((t.x, t.y), surroundings(f, GRID))).collect();
        let mut names: HashMap<Pt, Vec<(Pt, Pt, Road, u32)>> = HashMap::new();
        let mut known: HashMap<String, u32> = HashMap::new();
        for (tile, features) in tiles {
            let left = ((tile.x - self.origin.0) as i32 * SIDE, (tile.y - self.origin.1) as i32 * SIDE);
            for name in &features.names {
                let LineName::Road(road) = name.line else { continue };
                let text = if name.text.is_empty() { &name.number } else { &name.text };
                let id = *known.entry(text.clone()).or_insert_with(|| {
                    self.names.push(text.clone());
                    self.names.len() as u32 - 1
                });
                for part in features.parts(&name.parts) {
                    for w in part.windows(2) {
                        let at = |p: Pt| (p.0 + left.0, p.1 + left.1);
                        let (a, b) = (at(w[0]), at(w[1]));
                        for s in squares(a, b, SQUARE, 8) {
                            names.entry(s).or_default().push((a, b, road, id));
                        }
                    }
                }
            }
        }
        for i in 0..self.edges.len() {
            let e = &self.edges[i];
            let line = &self.points[e.from as usize..e.to as usize];
            let (a, b) = (line[(line.len() - 1) / 2], line[(line.len() - 1) / 2 + 1]);
            let middle = ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
            let road = self.infos[e.info as usize].road;
            let long = f64::from(b.0 - a.0).hypot(f64::from(b.1 - a.1)).max(1.0);
            let name = names
                .get(&square(middle, SQUARE))
                .into_iter()
                .flatten()
                .filter(|n| n.2.is_path() == road.is_path())
                .filter_map(|n| {
                    let (off, _) = off_line(middle, n.0, n.1);
                    let (dx, dy) = (f64::from(n.1 .0 - n.0 .0), f64::from(n.1 .1 - n.0 .1));
                    let turn =
                        (f64::from(b.0 - a.0) * dy - f64::from(b.1 - a.1) * dx).abs() / (long * dx.hypot(dy).max(1.0));
                    (off < 6.0 && turn < 0.4).then_some((off, n.3))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let tile = square(middle, SIDE);
            let cell = |v: i32| (v.rem_euclid(SIDE) as usize) * GRID / SIDE as usize;
            let near = around
                .get(&(self.origin.0 + tile.0.max(0) as u32, self.origin.1 + tile.1.max(0) as u32))
                .map_or(0, |g| g[cell(middle.1) * GRID + cell(middle.0)]);
            let e = &mut self.edges[i];
            e.name = name.map_or(u32::MAX, |n| n.1);
            (e.green, e.water) = (near & 1 != 0, near & 2 != 0);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn info(&self, edge: u32) -> &Info {
        &self.infos[self.edges[edge as usize].info as usize]
    }

    pub fn name(&self, edge: u32) -> Option<&str> {
        self.names.get(self.edges[edge as usize].name as usize).map(String::as_str)
    }

    /// True when the way from one edge into the next, each with its direction, is a clear corner.
    pub(crate) fn is_corner(&self, before: (u32, bool), after: (u32, bool)) -> bool {
        let ends = |(edge, forward): (u32, bool), first: bool| {
            let e = &self.edges[edge as usize];
            let p = &self.points[e.from as usize..e.to as usize];
            let (a, b) = if first == forward { (p[0], p[1]) } else { (p[p.len() - 2], p[p.len() - 1]) };
            let (a, b) = if forward { (a, b) } else { (b, a) };
            (f64::from(b.0 - a.0), f64::from(b.1 - a.1))
        };
        let (a, b) = (ends(before, false), ends(after, true));
        a.0 * b.0 + a.1 * b.1 < 0.75 * a.0.hypot(a.1) * b.0.hypot(b.1)
    }

    /// The edges at a node. A ring that begins and ends there is given twice.
    pub fn links(&self, node: u32) -> &[u32] {
        &self.links[self.starts[node as usize] as usize..self.starts[node as usize + 1] as usize]
    }

    fn pos_of(&self, p: Pt) -> Pos {
        let side = f64::from(SIDE) * f64::from(1u32 << ZOOM);
        let at = |v: i32, tiles: u32| (f64::from(v) + f64::from(tiles) * f64::from(SIDE)) / side;
        place((at(p.0, self.origin.0), at(p.1, self.origin.1)))
    }

    fn point_of(&self, pos: Pos) -> (f64, f64) {
        let (x, y) = world(pos);
        let side = f64::from(SIDE) * f64::from(1u32 << ZOOM);
        (x * side - f64::from(self.origin.0) * f64::from(SIDE), y * side - f64::from(self.origin.1) * f64::from(SIDE))
    }

    pub fn node(&self, node: u32) -> Pos {
        self.pos_of(self.nodes[node as usize])
    }

    /// Metres between two nodes as the crow flies.
    pub(crate) fn apart(&self, a: u32, b: u32) -> f32 {
        let (a, b) = (self.nodes[a as usize], self.nodes[b as usize]);
        // A little less than it is, because the unit differs from north to south.
        ((f64::from(a.0 - b.0)).hypot(f64::from(a.1 - b.1)) * self.unit * 0.995) as f32
    }

    /// The places of an edge from `a` to `b`.
    pub fn line(&self, edge: u32) -> Vec<Pos> {
        let e = &self.edges[edge as usize];
        self.points[e.from as usize..e.to as usize].iter().map(|p| self.pos_of(*p)).collect()
    }

    /// Looks up the height of every node. Without it hills do not count.
    pub fn set_heights(&mut self, mut height: impl FnMut(Pos) -> Option<f64>) {
        let heights: Option<Vec<f32>> = self.nodes.iter().map(|n| height(self.pos_of(*n)).map(|h| h as f32)).collect();
        self.heights = heights.unwrap_or_default();
    }

    pub fn has_heights(&self) -> bool {
        !self.heights.is_empty()
    }

    /// Metres up from `a` to `b`, below 0 when it goes down.
    pub fn rise(&self, edge: u32) -> f32 {
        let e = &self.edges[edge as usize];
        match (self.heights.get(e.a as usize), self.heights.get(e.b as usize)) {
            (Some(a), Some(b)) => b - a,
            _ => 0.0,
        }
    }

    /// The nearest place on an edge that `use_edge` allows, within `meters`.
    pub fn snap(&self, pos: Pos, meters: f64, use_edge: impl Fn(u32) -> bool) -> Option<Snap> {
        if self.is_empty() {
            return None;
        }
        let p = self.point_of(pos);
        let reach = meters / self.unit;
        if !(p.0.abs() < 1e8 && p.1.abs() < 1e8) {
            return None;
        }
        let at = (p.0.round() as i32, p.1.round() as i32);
        let mut best: Option<(f64, u32, f64)> = None;
        // Rings of squares, until nothing nearer can come.
        for ring in 0..=(reach / f64::from(SQUARE)).ceil() as i32 {
            if best.is_some_and(|b| b.0 < f64::from((ring - 1) * SQUARE)) {
                break;
            }
            let middle = square(at, SQUARE);
            for y in -ring..=ring {
                for x in -ring..=ring {
                    if x.abs().max(y.abs()) != ring {
                        continue;
                    }
                    for &i in self.squares.get(&(middle.0 + x, middle.1 + y)).into_iter().flatten() {
                        if best.is_some_and(|b| b.1 == i) || !use_edge(i) {
                            continue;
                        }
                        let e = &self.edges[i as usize];
                        let mut way = 0.0;
                        for w in self.points[e.from as usize..e.to as usize].windows(2) {
                            let long = f64::from(w[1].0 - w[0].0).hypot(f64::from(w[1].1 - w[0].1));
                            let (off, t) = off_line(at, w[0], w[1]);
                            if off <= reach && best.is_none_or(|b| off < b.0) {
                                best = Some((off, i, way + long * t));
                            }
                            way += long;
                        }
                    }
                }
            }
        }
        let (off, edge, way) = best?;
        let along = ((way * self.unit) as f32).min(self.edges[edge as usize].meters);
        Some(Snap { edge, along, pos: self.at(edge, along), off: off * self.unit })
    }

    /// The place some metres along an edge.
    pub fn at(&self, edge: u32, along: f32) -> Pos {
        let e = &self.edges[edge as usize];
        let mut left = f64::from(along) / self.unit;
        let line = &self.points[e.from as usize..e.to as usize];
        for w in line.windows(2) {
            let long = f64::from(w[1].0 - w[0].0).hypot(f64::from(w[1].1 - w[0].1));
            if left <= long && long > 0.0 {
                let (a, b) = (self.pos_of(w[0]), self.pos_of(w[1]));
                return paceborne_map::tile::between(a, b, left / long);
            }
            left -= long;
        }
        self.pos_of(line[line.len() - 1])
    }

    /// The edge that a track goes along at a place, for counting past visits.
    pub fn nearest(&self, pos: Pos, meters: f64) -> Option<u32> {
        self.snap(pos, meters, |_| true).map(|s| s.edge)
    }
}

/// A place on an edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snap {
    pub edge: u32,
    /// Metres from the node `a` of the edge.
    pub along: f32,
    pub pos: Pos,
    /// Metres from the wanted place.
    pub off: f64,
}

/// Ends on the edge of a tile that differ by the rounding of both tiles become one.
fn join_at_edges(pieces: &mut [Piece]) {
    let on_edge = |p: Pt| p.0.rem_euclid(SIDE) == 0 || p.1.rem_euclid(SIDE) == 0;
    let mut kept: HashMap<Pt, Vec<Pt>> = HashMap::new();
    for piece in pieces {
        let last = piece.points.len() - 1;
        for i in [0, last] {
            let p = piece.points[i];
            if !on_edge(p) {
                continue;
            }
            let found = squares(p, p, 16, NEAR)
                .filter_map(|s| kept.get(&s))
                .flatten()
                .copied()
                .find(|k| (k.0 - p.0).abs() <= NEAR && (k.1 - p.1).abs() <= NEAR);
            match found {
                Some(k) => piece.points[i] = k,
                None => kept.entry(square(p, 16)).or_default().push(p),
            }
        }
    }
}

/// Adds a point to both lines where two of them meet: where one ends on another, and where two on
/// the same level cross.
fn cut_at_crossings(pieces: &mut [Piece]) {
    const CELL: i32 = 256;
    let mut cells: HashMap<Pt, Vec<(u32, u32)>> = HashMap::new();
    for (i, p) in pieces.iter().enumerate() {
        for (k, w) in p.points.windows(2).enumerate() {
            for s in squares(w[0], w[1], CELL, 2) {
                cells.entry(s).or_default().push((i as u32, k as u32));
            }
        }
    }
    // For each segment the points to add, with their part of it.
    let mut cuts: HashMap<(u32, u32), Vec<(f64, Pt)>> = HashMap::new();
    let segment = |(i, k): (u32, u32)| {
        let p = &pieces[i as usize].points;
        (p[k as usize], p[k as usize + 1])
    };
    for (i, p) in pieces.iter().enumerate() {
        for end in [p.points[0], p.points[p.points.len() - 1]] {
            for &s in cells.get(&square(end, CELL)).into_iter().flatten() {
                let (a, b) = segment(s);
                if s.0 == i as u32 || a == end || b == end {
                    continue;
                }
                let (off, t) = off_line(end, a, b);
                if off <= 2.0 && t > 0.0 && t < 1.0 {
                    cuts.entry(s).or_default().push((t, end));
                }
            }
        }
    }
    for list in cells.values() {
        for (n, &s) in list.iter().enumerate() {
            let (a, b) = segment(s);
            for &o in &list[n + 1..] {
                let (c, d) = segment(o);
                if s.0 == o.0 && s.1.abs_diff(o.1) <= 1 || pieces[s.0 as usize].deck != pieces[o.0 as usize].deck {
                    continue;
                }
                if a == c || a == d || b == c || b == d {
                    continue;
                }
                if a.0.max(b.0) < c.0.min(d.0)
                    || c.0.max(d.0) < a.0.min(b.0)
                    || a.1.max(b.1) < c.1.min(d.1)
                    || c.1.max(d.1) < a.1.min(b.1)
                {
                    continue;
                }
                if let Some((t, u)) = crossing(a, b, c, d) {
                    let at = (
                        (f64::from(a.0) + f64::from(b.0 - a.0) * t).round() as i32,
                        (f64::from(a.1) + f64::from(b.1 - a.1) * t).round() as i32,
                    );
                    // A crossing next to a corner takes the corner, so that both lines share it.
                    let near = [a, b, c, d].into_iter().find(|p| (p.0 - at.0).abs() <= 1 && (p.1 - at.1).abs() <= 1);
                    let at = near.unwrap_or(at);
                    cuts.entry(s).or_default().push((t, at));
                    cuts.entry(o).or_default().push((u, at));
                }
            }
        }
    }
    for (i, p) in pieces.iter_mut().enumerate() {
        let mut points = Vec::with_capacity(p.points.len());
        for k in 0..p.points.len() {
            if points.last() != Some(&p.points[k]) {
                points.push(p.points[k]);
            }
            if let Some(cut) = cuts.get_mut(&(i as u32, k as u32)) {
                cut.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (_, at) in cut.iter() {
                    if points.last() != Some(at) && p.points.get(k + 1) != Some(at) {
                        points.push(*at);
                    }
                }
            }
        }
        if points.len() > 1 {
            p.points = points;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use paceborne_map::mvt::{Geometry, Value, Writer};

    /// A tile in the open South Atlantic.
    pub const T: Tile = Tile { z: ZOOM, x: 7632, y: 10_934 };

    pub type Line<'a> = (&'a str, &'a str, &'a [Pt]);

    /// A tile with ways given by class, name and points.
    pub fn town(lines: &[Line]) -> Features {
        Features::read(&town_tile(lines), "").unwrap()
    }

    pub fn town_tile(lines: &[Line]) -> Vec<u8> {
        let mut w = Writer::default();
        for (class, name, points) in lines {
            let mut tags = Vec::new();
            for (i, part) in class.split(' ').enumerate() {
                let tag = match (i, part) {
                    (0, c) if ["footway", "steps", "cycleway"].contains(&c) => {
                        tags.push(("class", Value::Text("path")));
                        ("subclass", Value::Text(c))
                    }
                    (0, c) => ("class", Value::Text(c)),
                    (_, "bridge") => ("brunnel", Value::Text("bridge")),
                    (_, "oneway") => ("oneway", Value::Number(1.0)),
                    (_, "unpaved") => ("surface", Value::Text("unpaved")),
                    (_, "rough") => ("mtb_scale", Value::Text("3-")),
                    (_, "private") => ("access", Value::Text("no")),
                    (_, other) => ("note", Value::Text(other)),
                };
                tags.push(tag);
            }
            w.add("transportation", Geometry::Lines, &tags, &[points.to_vec()]);
            if !name.is_empty() {
                w.add(
                    "transportation_name",
                    Geometry::Lines,
                    &[tags[0], ("name", Value::Text(name))],
                    &[points.to_vec()],
                );
            }
        }
        w.finish()
    }

    #[test]
    fn ways_meet_where_corners_were_left_out() {
        // A side street that ends on a straight road, and a path that crosses it.
        let f = town(&[
            ("minor", "Long Road", &[(100, 1000), (3000, 1001)]),
            ("minor", "Side Street", &[(1500, 1001), (1500, 2000)]),
            ("path", "", &[(2000, 500), (2000, 1500)]),
            ("motorway bridge", "", &[(2500, 500), (2500, 1500)]),
        ]);
        let g = Graph::new(&[(T, &f)]);
        // The road in three parts, the street, the path in two, and the bridge in one.
        assert_eq!(g.edges.len(), 7);
        let crossing = (0..g.node_count() as u32).filter(|n| g.links(*n).len() == 4).count();
        let side = (0..g.node_count() as u32).filter(|n| g.links(*n).len() == 3).count();
        assert_eq!((crossing, side), (1, 1));
        let names: Vec<_> = (0..7).filter_map(|e| g.name(e)).collect();
        assert_eq!(names, ["Long Road", "Long Road", "Long Road", "Side Street"]);
    }

    #[test]
    fn ways_go_on_in_the_next_tile() {
        let a = town(&[("path", "", &[(3000, 1000), (4150, 1101)])]);
        // The same way as the neighbour has it, a rounding away.
        let b = town(&[("path", "", &[(-64, 1091), (54, 1101), (900, 1500)])]);
        let g = Graph::new(&[(T, &a), (T.next(1, 0).unwrap(), &b)]);
        assert_eq!((g.edges.len(), g.node_count()), (2, 3));
        let long: f32 = g.edges.iter().map(|e| e.meters).sum();
        let straight = T.meters() / 4096.0 * (1100.2 + 989.6);
        assert!((f64::from(long) / straight - 1.0).abs() < 0.02, "{long} {straight}");
    }

    #[test]
    fn finds_the_nearest_way() {
        let f = town(&[("path", "", &[(100, 1000), (3000, 1000)]), ("primary", "", &[(100, 1100), (3000, 1100)])]);
        let g = Graph::new(&[(T, &f)]);
        let at = T.pos(1000.0 / 4096.0, 1070.0 / 4096.0);
        let any = g.snap(at, 200.0, |_| true).unwrap();
        assert_eq!(g.info(any.edge).road, Road::Primary);
        let path = g.snap(at, 200.0, |e| g.info(e).road.is_path()).unwrap();
        assert_eq!(g.info(path.edge).road, Road::Path);
        assert!((path.off - 70.0 * T.meters() / 4096.0).abs() < 1.0);
        assert!((path.pos.distance(at) - path.off).abs() < 1.0);
        assert!((f64::from(path.along) - 900.0 * T.meters() / 4096.0).abs() < 1.0);
        assert!(g.snap(at.moved(0.0, 3000.0), 200.0, |_| true).is_none());
        assert!(Graph::default().snap(at, 200.0, |_| true).is_none());
    }

    #[test]
    fn clips_a_line_at_the_tile() {
        let mut out = Vec::new();
        clip(&[(-100, 50), (100, 50), (200, 60), (200, -60), (300, -60), (300, 40)], |l| out.push(l));
        assert_eq!(out, [vec![(0, 50), (100, 50), (200, 60), (200, 0)], vec![(300, 0), (300, 40)]]);
        out.clear();
        clip(&[(-10, 5), (5000, 5)], |l| out.push(l));
        assert_eq!(out, [vec![(0, 5), (4096, 5)]]);
        clip(&[(-10, -5), (5000, -5)], |_| panic!("outside"));
    }
}
