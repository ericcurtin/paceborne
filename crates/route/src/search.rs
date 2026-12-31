// SPDX-License-Identifier: Apache-2.0
//! The best way between places (A* by Hart, Nilsson and Raphael, 1968).

use crate::{
    graph::{Graph, Snap},
    profile::Profile,
};
use paceborne_core::geo::Pos;
use paceborne_map::{
    features::{Road, Surface},
    tile::between,
};
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::BinaryHeap};

/// One edge in the direction of travel, or a part of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub edge: u32,
    pub forward: bool,
    /// Metres from the node `a` of the edge where it is entered and left.
    pub from: f32,
    pub to: f32,
}

impl Step {
    fn whole(graph: &Graph, edge: u32, forward: bool) -> Step {
        let long = graph.edges[edge as usize].meters;
        let (from, to) = if forward { (0.0, long) } else { (long, 0.0) };
        Step { edge, forward, from, to }
    }

    pub fn meters(&self) -> f32 {
        (self.to - self.from).abs()
    }

    fn is_back_of(&self, other: &Step) -> bool {
        self.edge == other.edge && self.forward != other.forward && (self.from - other.to).abs() < 0.01
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NoWay {
    /// The number of the place, from 0.
    #[error("there is no way near this place")]
    Far(usize),
    #[error("these places are not connected by ways that are on the map here")]
    Apart(usize),
    #[error("a route needs two places")]
    Few,
}

/// How a route is made up, in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mix {
    pub meters: f64,
    pub paved: f64,
    pub unpaved: f64,
    /// The map does not say.
    pub unknown: f64,
    pub green: f64,
    /// On or along large roads.
    pub busy: f64,
    pub paths: f64,
    pub steps: f64,
    /// Paths by how rough they are, from grade 0 to 6. Most paths have no grade on the map.
    #[serde(default)]
    pub graded: [f64; 7],
}

impl Mix {
    fn add(&mut self, graph: &Graph, edge: u32, long: f64) {
        let info = graph.info(edge);
        self.meters += long;
        *match info.surface {
            Surface::Paved => &mut self.paved,
            Surface::Unpaved => &mut self.unpaved,
            // Streets are paved unless the map says otherwise.
            Surface::Unknown if info.road <= Road::Street => &mut self.paved,
            Surface::Unknown => &mut self.unknown,
        } += long;
        if graph.edges[edge as usize].green {
            self.green += long;
        }
        if info.road <= Road::Secondary {
            self.busy += long;
        }
        if info.road.is_path() {
            self.paths += long;
        }
        if info.road == Road::Steps {
            self.steps += long;
        }
        if let Some(sum) = info.grade.and_then(|g| self.graded.get_mut(usize::from(g))) {
            *sum += long;
        }
    }

    /// The ways under a line that was not planned on them. Where none is near, it stays unknown.
    pub fn under(graph: &Graph, line: &[Pos]) -> Mix {
        let mut m = Mix::default();
        for w in line.windows(2) {
            let long = w[0].distance(w[1]);
            let n = (long / STRIDE).ceil().max(1.0) as u32;
            let part = long / f64::from(n);
            for i in 0..n {
                let at = between(w[0], w[1], (f64::from(i) + 0.5) / f64::from(n));
                match graph.snap(at, BESIDE, |e| graph.info(e).road.is_way()) {
                    Some(s) => m.add(graph, s.edge, part),
                    None => {
                        m.meters += part;
                        m.unknown += part;
                    }
                }
            }
        }
        m
    }

    /// Whether most of it is known to be paved or not. Nothing when the map does not say it.
    pub fn is_paved(&self) -> Option<bool> {
        let half = self.meters / 2.0;
        (self.paved > half).then_some(true).or((self.unpaved > half).then_some(false))
    }

    /// The roughest grade that goes on for some way, with the metres of it and of all above.
    pub fn roughest(&self) -> Option<(u8, f64)> {
        let mut long = 0.0;
        for (grade, meters) in self.graded.iter().enumerate().rev() {
            long += meters;
            if long >= PASSAGE {
                return Some((grade as u8, long));
            }
        }
        None
    }
}

/// Metres between two looks at the ground under a line.
const STRIDE: f64 = 12.0;
/// A line from satellites is this near to its way.
const BESIDE: f64 = 25.0;
/// Metres of rough ground that matter to a walk.
const PASSAGE: f64 = 100.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    pub steps: Vec<Step>,
    pub cost: f32,
}

/// How far a place may be from the next way.
pub const REACH: f64 = 400.0;

#[derive(Clone, Copy, PartialEq)]
struct Next {
    guess: f32,
    cost: f32,
    node: u32,
}

impl Eq for Next {}

impl Ord for Next {
    fn cmp(&self, other: &Next) -> Ordering {
        // The heap gives the largest first, and the least is wanted.
        other.guess.total_cmp(&self.guess).then_with(|| other.node.cmp(&self.node))
    }
}

impl PartialOrd for Next {
    fn partial_cmp(&self, other: &Next) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Metres to go farther for a way that leads on.
const ASIDE: f64 = 120.0;
/// Metres of ways that hang together from which on they count as a network.
const NETWORK: f64 = 5000.0;

fn passes(graph: &Graph, profile: &Profile, edge: u32) -> bool {
    profile.cost(graph, edge, true).or_else(|| profile.cost(graph, edge, false)).is_some()
}

/// For each node whether many ways can be reached from it.
fn linked(graph: &Graph, profile: &Profile) -> Vec<bool> {
    let mut up: Vec<u32> = (0..graph.node_count() as u32).collect();
    fn top(up: &mut [u32], mut n: u32) -> u32 {
        while up[n as usize] != n {
            up[n as usize] = up[up[n as usize] as usize];
            n = up[n as usize];
        }
        n
    }
    let open: Vec<bool> = (0..graph.edges.len() as u32).map(|e| passes(graph, profile, e)).collect();
    for (e, _) in graph.edges.iter().zip(&open).filter(|(_, open)| **open) {
        let (a, b) = (top(&mut up, e.a), top(&mut up, e.b));
        up[a as usize] = b;
    }
    let mut long = vec![0.0; up.len()];
    for (e, _) in graph.edges.iter().zip(&open).filter(|(_, open)| **open) {
        long[top(&mut up, e.a) as usize] += f64::from(e.meters);
    }
    // In a small place the largest network is enough.
    let enough = long.iter().copied().fold(0.0, f64::max).min(NETWORK);
    (0..up.len() as u32).map(|n| enough > 0.0 && long[top(&mut up, n) as usize] >= enough).collect()
}

/// Finds ways in one network. It keeps its memory between searches.
pub struct Router<'a> {
    pub graph: &'a Graph,
    /// The wishes in it can be changed. Another mode or no steps need a new router.
    pub profile: Profile,
    /// Nodes that hang together with much of the network, and not only with a courtyard or a roof.
    linked: Vec<bool>,
    /// A factor for the cost of each edge, below 1 for the ones that are liked.
    pub liking: Option<&'a [f32]>,
    cost: Vec<f32>,
    /// The edge by which a node was reached, with its direction.
    by: Vec<(u32, bool)>,
    touched: Vec<u32>,
}

const NONE: u32 = u32::MAX;

/// Metres that a corner may cost, and going straight on into another street or path. Between two
/// ways that are nearly the same, the one with fewer turns is easier to follow.
const CORNER: f32 = 25.0;
const CHANGE: f32 = 4.0;

fn change(graph: &Graph, before: (u32, bool), after: (u32, bool)) -> f32 {
    let (a, b) = (&graph.edges[before.0 as usize], &graph.edges[after.0 as usize]);
    if graph.is_corner(before, after) {
        CORNER
    } else if a.name == b.name && (a.name != u32::MAX || a.info == b.info) {
        0.0
    } else {
        CHANGE
    }
}

impl<'a> Router<'a> {
    pub fn new(graph: &'a Graph, profile: Profile) -> Router<'a> {
        let n = graph.node_count();
        Router {
            graph,
            linked: linked(graph, &profile),
            profile,
            liking: None,
            cost: vec![f32::INFINITY; n],
            by: vec![(NONE, true); n],
            touched: vec![],
        }
    }

    pub(crate) fn edge_cost(&self, edge: u32, forward: bool) -> Option<f32> {
        let cost = self.profile.cost(self.graph, edge, forward)?;
        let liking = self.liking.and_then(|l| l.get(edge as usize)).map_or(1.0, |l| l.clamp(0.6, 1.0));
        Some(cost * liking)
    }

    /// The nearest place on a way. A few ways that lead nowhere else are passed over when a way out
    /// is not much farther.
    pub fn snap(&self, pos: Pos, meters: f64) -> Option<Snap> {
        let first = self.graph.snap(pos, meters, |e| passes(self.graph, &self.profile, e))?;
        let leads_on = |e: u32| self.linked[self.graph.edges[e as usize].a as usize];
        if leads_on(first.edge) {
            return Some(first);
        }
        let farther = meters.min(first.off + ASIDE);
        let other = self.graph.snap(pos, farther, |e| leads_on(e) && passes(self.graph, &self.profile, e));
        Some(other.unwrap_or(first))
    }

    /// From place to place in order.
    pub fn route(&mut self, places: &[Pos]) -> Result<Route, NoWay> {
        if places.len() < 2 {
            return Err(NoWay::Few);
        }
        let snaps: Vec<Snap> = places
            .iter()
            .enumerate()
            .map(|(i, p)| self.snap(*p, REACH).ok_or(NoWay::Far(i)))
            .collect::<Result<_, _>>()?;
        let mut out = Route::default();
        for (i, w) in snaps.windows(2).enumerate() {
            let leg = self.between(&w[0], &w[1], &|_| 1.0).ok_or(NoWay::Apart(i))?;
            out.cost += leg.cost;
            out.steps.extend(leg.steps);
        }
        out.join();
        Ok(out)
    }

    /// The best way between two places on edges. `extra` makes single edges dearer, never cheaper.
    pub fn between(&mut self, from: &Snap, to: &Snap, extra: &dyn Fn(u32) -> f32) -> Option<Route> {
        for n in self.touched.drain(..) {
            self.cost[n as usize] = f32::INFINITY;
        }
        let price =
            |this: &Router, edge: u32, forward: bool| Some(this.edge_cost(edge, forward)? * extra(edge).max(1.0));
        let graph = self.graph;
        let (start, goal) = (&graph.edges[from.edge as usize], &graph.edges[to.edge as usize]);
        let least = self.profile.least() * if self.liking.is_some() { 0.6 } else { 1.0 };
        // What is left from each end of the last edge.
        let part = |meters: f32, edge: u32| meters / graph.edges[edge as usize].meters.max(0.01);
        let ends = [
            (goal.a, true, price(self, to.edge, true).map(|c| c * part(to.along, to.edge))),
            (goal.b, false, price(self, to.edge, false).map(|c| c * part(goal.meters - to.along, to.edge))),
        ];
        let mut best: Option<(f32, u32, bool)> = None;
        let mut direct = None;
        if from.edge == to.edge {
            let forward = to.along >= from.along;
            if let Some(c) = price(self, from.edge, forward) {
                let c = c * part((to.along - from.along).abs(), from.edge);
                direct = Some(Step { edge: from.edge, forward, from: from.along, to: to.along });
                best = Some((c, NONE, forward));
            }
        }
        let guess = |n: u32| graph.apart(n, goal.a).min(graph.apart(n, goal.b)) * least;
        let mut heap = BinaryHeap::new();
        for (node, forward, meters) in [(start.b, true, start.meters - from.along), (start.a, false, from.along)] {
            if let Some(c) = price(self, from.edge, forward) {
                let c = c * part(meters, from.edge);
                if c < self.cost[node as usize] {
                    self.cost[node as usize] = c;
                    self.by[node as usize] = (NONE, forward);
                    self.touched.push(node);
                    heap.push(Next { guess: c + guess(node), cost: c, node });
                }
            }
        }
        while let Some(next) = heap.pop() {
            if best.is_some_and(|b| b.0 <= next.guess) {
                break;
            }
            if next.cost > self.cost[next.node as usize] {
                continue;
            }
            for (node, forward, rest) in &ends {
                if let (true, Some(rest)) = (*node == next.node, rest) {
                    let all = next.cost + rest;
                    if best.is_none_or(|b| all < b.0) {
                        best = Some((all, next.node, *forward));
                    }
                }
            }
            let came = match self.by[next.node as usize] {
                (NONE, forward) => (from.edge, forward),
                by => by,
            };
            for &edge in graph.links(next.node) {
                let e = &graph.edges[edge as usize];
                for (here, there, forward) in [(e.a, e.b, true), (e.b, e.a, false)] {
                    if here != next.node || here == there {
                        continue;
                    }
                    let Some(c) = price(self, edge, forward) else { continue };
                    let c = next.cost + c + change(graph, came, (edge, forward));
                    if c < self.cost[there as usize] {
                        if self.cost[there as usize].is_infinite() {
                            self.touched.push(there);
                        }
                        self.cost[there as usize] = c;
                        self.by[there as usize] = (edge, forward);
                        heap.push(Next { guess: c + guess(there), cost: c, node: there });
                    }
                }
            }
        }
        let (cost, last, forward) = best?;
        if last == NONE {
            return Some(Route { steps: direct.into_iter().collect(), cost });
        }
        let end = Step { edge: to.edge, forward, from: if forward { 0.0 } else { goal.meters }, to: to.along };
        let mut steps = vec![end];
        let mut node = last;
        loop {
            let (edge, forward) = self.by[node as usize];
            if edge == NONE {
                let to = if forward { start.meters } else { 0.0 };
                steps.push(Step { edge: from.edge, forward, from: from.along, to });
                break;
            }
            steps.push(Step::whole(graph, edge, forward));
            let e = &graph.edges[edge as usize];
            node = if forward { e.a } else { e.b };
        }
        steps.reverse();
        steps.retain(|s| s.meters() > 0.01);
        Some(Route { steps, cost })
    }
}

impl Route {
    /// Makes one step of two that follow each other on the same edge.
    fn join(&mut self) {
        let mut out: Vec<Step> = Vec::with_capacity(self.steps.len());
        for s in self.steps.drain(..) {
            match out.last_mut() {
                Some(l) if l.edge == s.edge && l.forward == s.forward && (l.to - s.from).abs() < 0.01 => l.to = s.to,
                _ => out.push(s),
            }
        }
        self.steps = out;
    }

    /// Takes out stretches that go somewhere and straight back again.
    pub fn without_spurs(mut self) -> Route {
        let mut out: Vec<Step> = Vec::with_capacity(self.steps.len());
        for s in self.steps.drain(..) {
            match out.last() {
                Some(l) if s.is_back_of(l) && (s.to - l.from).abs() < 0.01 => {
                    out.pop();
                }
                _ => out.push(s),
            }
        }
        // The same over the start of a loop.
        while out.len() > 2
            && out[out.len() - 1].is_back_of(&out[0])
            && (out[0].from - out[out.len() - 1].to).abs() < 0.01
        {
            out.pop();
            out.remove(0);
        }
        self.steps = out;
        self
    }

    pub fn meters(&self) -> f64 {
        self.steps.iter().map(|s| f64::from(s.meters())).sum()
    }

    /// All places along the way.
    pub fn line(&self, graph: &Graph) -> Vec<Pos> {
        let mut out: Vec<Pos> = Vec::new();
        for s in &self.steps {
            for p in s.line(graph) {
                if out.last().is_none_or(|l| l.distance(p) > 0.05) {
                    out.push(p);
                }
            }
        }
        out
    }

    pub fn mix(&self, graph: &Graph) -> Mix {
        let mut m = Mix::default();
        for s in &self.steps {
            m.add(graph, s.edge, f64::from(s.meters()));
        }
        m
    }
}

impl Step {
    pub fn line(&self, graph: &Graph) -> Vec<Pos> {
        let whole = graph.line(self.edge);
        let long = graph.edges[self.edge as usize].meters;
        let (low, high) = (self.from.min(self.to), self.from.max(self.to));
        let mut out = vec![graph.at(self.edge, low)];
        if low <= 0.0 && high >= long {
            out = whole;
        } else {
            let mut way = 0.0;
            for w in whole.windows(2) {
                way += w[0].distance(w[1]) as f32;
                if way > low && way < high {
                    out.push(w[1]);
                }
            }
            out.push(graph.at(self.edge, high));
        }
        if !self.forward {
            out.reverse();
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        graph::tests::{town, town_tile, Line, T},
        profile::Mode,
    };
    use paceborne_map::Features;

    pub fn at(x: i32, y: i32) -> Pos {
        T.pos(f64::from(x) / 4096.0, f64::from(y) / 4096.0)
    }

    /// Streets in a grid of 400 units, about 160 m, with a large road through the middle.
    pub fn grid() -> Features {
        Features::read(&grid_tile(), "").unwrap()
    }

    pub fn grid_tile() -> Vec<u8> {
        let across: Vec<[(i32, i32); 2]> = (0..10).map(|i| [(200, 200 + i * 400), (3800, 200 + i * 400)]).collect();
        let down: Vec<[(i32, i32); 2]> = (0..10).map(|i| [(200 + i * 400, 200), (200 + i * 400, 3800)]).collect();
        let mut lines: Vec<Line> = Vec::new();
        let names = ["A Row", "B Row", "C Row", "D Row", "E Row", "F Row", "G Row", "H Row", "I Row", "J Row"];
        for (i, l) in across.iter().enumerate() {
            lines.push((if i == 5 { "primary" } else { "minor" }, names[i], l));
        }
        let names = [
            "1 Street",
            "2 Street",
            "3 Street",
            "4 Street",
            "5 Street",
            "6 Street",
            "7 Street",
            "8 Street",
            "9 Street",
            "10 Street",
        ];
        for (i, l) in down.iter().enumerate() {
            lines.push(("minor", names[i], l));
        }
        town_tile(&lines)
    }

    #[test]
    fn finds_the_short_and_the_quiet_way() {
        let f = grid();
        let g = Graph::new(&[(T, &f)]);
        assert_eq!(g.node_count(), 100);
        let mut r = Router::new(&g, Profile::new(Mode::Run));
        let unit = T.meters() / 4096.0;
        // Along the large road it would be 2800 units, and one street beside it a little more.
        let way = r.route(&[at(600, 2200), at(3400, 2200)]).unwrap();
        assert!((way.meters() / unit - 3600.0).abs() < 20.0, "{}", way.meters() / unit);
        assert!(way.mix(&g).busy < 5.0);
        r.profile.quiet = 0.0;
        let way = r.route(&[at(600, 2200), at(3400, 2200)]).unwrap();
        assert!((way.meters() / unit - 2800.0).abs() < 5.0);
        assert!((way.mix(&g).busy - way.meters()).abs() < 1.0);
        let line = way.line(&g);
        assert!(line[0].distance(at(600, 2200)) < 1.0 && line[line.len() - 1].distance(at(3400, 2200)) < 1.0);
    }

    #[test]
    fn the_ground_under_a_line_is_found() {
        let f = town(&[
            ("minor", "Mill Lane", &[(200, 1000), (2000, 1000)]),
            ("path unpaved rough", "", &[(2000, 1000), (3000, 1000)]),
        ]);
        let g = Graph::new(&[(T, &f)]);
        let unit = T.meters() / 4096.0;
        // Some metres beside the ways, and at the end where nothing is.
        let m = Mix::under(&g, &[at(1000, 1006), at(3000, 994), at(3800, 994)]);
        let near = |a: f64, b: f64| (a / unit - b).abs() < 90.0;
        assert!(near(m.meters, 2800.0) && near(m.paved, 1000.0) && near(m.unpaved, 1000.0), "{m:?}");
        assert!(near(m.unknown, 800.0) && near(m.graded[3], 1000.0) && m.is_paved().is_none(), "{m:?}");
        assert_eq!(m.roughest().map(|r| r.0), Some(3));
        let street = Mix::under(&g, &[at(300, 1000), at(1900, 1000)]);
        assert_eq!((street.is_paved(), street.roughest()), (Some(true), None));
    }

    #[test]
    fn of_equal_ways_the_one_with_few_turns_is_taken() {
        let f = grid();
        let g = Graph::new(&[(T, &f)]);
        let mut r = Router::new(&g, Profile { quiet: 0.0, ..Profile::new(Mode::Run) });
        // Any staircase through the grid is as long as the way round one corner.
        let way = r.route(&[at(300, 200), at(1800, 1700)]).unwrap();
        let streets: Vec<_> = way.steps.iter().map(|s| g.name(s.edge).unwrap()).collect();
        assert_eq!(streets.windows(2).filter(|w| w[0] != w[1]).count(), 1, "{streets:?}");
    }

    #[test]
    fn a_courtyard_without_a_way_out_is_passed_over() {
        let f = town(&[
            ("path", "", &[(1000, 1000), (1100, 1000), (1100, 1100), (1000, 1000)]),
            ("minor", "Mill Lane", &[(200, 1200), (3800, 1200)]),
            ("path", "", &[(3000, 3000), (3100, 3000)]),
        ]);
        let g = Graph::new(&[(T, &f)]);
        let mut r = Router::new(&g, Profile::default());
        // It starts in the yard and still finds the street beside it.
        let way = r.route(&[at(1050, 1010), at(3000, 1210)]).unwrap();
        assert_eq!(g.name(way.steps[0].edge), Some("Mill Lane"));
        // A path far from everything is not left for a street on the other side of a river.
        let alone = r.snap(at(3050, 2990), REACH).unwrap();
        assert!(alone.pos.distance(at(3050, 3000)) < 2.0);
    }

    #[test]
    fn starts_and_ends_within_an_edge() {
        let f = grid();
        let g = Graph::new(&[(T, &f)]);
        let mut r = Router::new(&g, Profile::new(Mode::Walk));
        let unit = T.meters() / 4096.0;
        let long = |r: &mut Router, a, b| r.route(&[a, b]).unwrap().meters() / unit;
        assert!((long(&mut r, at(300, 210), at(500, 190)) - 200.0).abs() < 3.0, "on one edge");
        assert!((long(&mut r, at(500, 190), at(300, 210)) - 200.0).abs() < 3.0, "and back");
        assert!((long(&mut r, at(300, 200), at(600, 350)) - 450.0).abs() < 3.0);
        // Over a place on the way it is one step again, and out and back is not.
        let way = r.route(&[at(300, 200), at(400, 200), at(500, 200)]).unwrap();
        assert_eq!(way.steps.len(), 1);
        let back = r.route(&[at(300, 200), at(500, 200), at(300, 200)]).unwrap();
        assert!((back.meters() / unit - 400.0).abs() < 3.0);
        assert!(back.without_spurs().steps.is_empty());
    }

    #[test]
    fn says_why_there_is_no_way() {
        let f = town(&[("minor", "", &[(0, 100), (1000, 100)]), ("minor", "", &[(0, 3000), (1000, 3000)])]);
        let g = Graph::new(&[(T, &f)]);
        let mut r = Router::new(&g, Profile::default());
        assert_eq!(r.route(&[at(500, 100), at(500, 3000)]), Err(NoWay::Apart(0)));
        assert_eq!(r.route(&[at(500, 100), at(4000, 2000)]), Err(NoWay::Far(1)));
        assert_eq!(r.route(&[at(500, 100)]), Err(NoWay::Few));
        assert_eq!(Router::new(&Graph::default(), Profile::default()).route(&[at(0, 0), at(1, 1)]), Err(NoWay::Far(0)));
    }

    #[test]
    fn hills_can_be_avoided() {
        let f = grid();
        let mut g = Graph::new(&[(T, &f)]);
        // A steep ridge on the straight way, open only at the bottom of the map.
        g.set_heights(|p| {
            Some(if (p.lon - at(2200, 0).lon).abs() < 1e-3 && p.lat > at(0, 3700).lat { 110.0 } else { 0.0 })
        });
        let mut r = Router::new(&g, Profile::default());
        let short = r.route(&[at(600, 2600), at(3400, 2600)]).unwrap();
        r.profile.hills = crate::profile::Hills::Flat;
        let flat = r.route(&[at(600, 2600), at(3400, 2600)]).unwrap();
        assert!(flat.meters() > short.meters() + 500.0, "{} {}", flat.meters(), short.meters());
    }
}
