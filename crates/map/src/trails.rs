// SPDX-License-Identifier: Apache-2.0
//! Marked trails of an area, from the routes that vector tiles name along their lines. No server
//! is asked for more than the map itself needs.

use crate::{
    features::{Pt, SIDE},
    tile::{cover, Tile},
    Features, Maps, Missing,
};
use paceborne_core::geo::{off_line, Bounds, Pos};
use std::{collections::HashMap, sync::Arc};

/// From here on the tiles name the trails, and one tile is still some kilometres wide.
pub const ZOOM: u8 = 12;

/// Metres over which a trail goes on in the next piece: a street to cross has other tags.
const GAP: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Reach {
    World,
    Nation,
    Region,
    Local,
}

/// Whom a trail is marked for, and how far it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Net {
    pub reach: Reach,
    pub bike: bool,
}

impl Net {
    /// By the `network` tag of a route in OpenStreetMap.
    pub fn read(network: &str) -> Option<Net> {
        let (reach, rest) = network.split_at_checked(1)?;
        let reach = match reach {
            "i" => Reach::World,
            "n" => Reach::Nation,
            "r" => Reach::Region,
            "l" => Reach::Local,
            _ => return None,
        };
        let bike = match rest {
            "wn" => false,
            "cn" => true,
            _ => return None,
        };
        Some(Net { reach, bike })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trail {
    pub name: String,
    /// The sign on the way, if the map knows it.
    pub number: String,
    pub net: Net,
    /// The pieces in the area, the longest first.
    pub lines: Vec<Vec<Pos>>,
    pub meters: f64,
}

impl Trail {
    /// Metres from a place to the nearest point.
    pub fn away(&self, from: Pos) -> f64 {
        let near = |line: &Vec<Pos>| {
            let flat: Vec<_> = line.iter().map(|p| p.flat(from)).collect();
            flat.windows(2).map(|w| off_line((0.0, 0.0), w[0], w[1])).fold(f64::INFINITY, f64::min)
        };
        self.lines.iter().map(near).fold(f64::INFINITY, f64::min)
    }

    pub fn is_round(&self) -> bool {
        let line = &self.lines[0];
        self.lines.len() == 1 && length(line) > 500.0 && line[0].distance(line[line.len() - 1]) < 100.0
    }
}

pub fn length(line: &[Pos]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// The longest first.
    pub trails: Vec<Trail>,
    /// Parts of the map that could not be loaded.
    pub gaps: usize,
}

/// All trails with a name. Loads what of the map is not here yet.
pub fn find(maps: &Maps, area: Bounds) -> Result<Found, Missing> {
    let tiles = cover(area, ZOOM);
    let results = std::thread::scope(|s| {
        let jobs: Vec<_> = tiles
            .chunks(tiles.len().div_ceil(4).max(1))
            .map(|part| s.spawn(move || part.iter().map(|t| (*t, maps.features(*t))).collect::<Vec<_>>()))
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect::<Vec<_>>()
    });
    let (mut found, mut missing) = (vec![], None);
    for (tile, result) in results {
        match result {
            Ok(f) => found.push((tile, f)),
            Err(why) => missing = Some(why),
        }
    }
    match missing {
        Some(why) if found.is_empty() => Err(why),
        _ => Ok(Found { gaps: tiles.len() - found.len(), trails: gather(&found) }),
    }
}

fn gather(tiles: &[(Tile, Arc<Features>)]) -> Vec<Trail> {
    let mut by_name: HashMap<String, (Trail, Vec<Vec<Pos>>)> = HashMap::new();
    for (tile, f) in tiles {
        let mut last = None;
        for t in &f.trails {
            let new = || Trail { name: t.name.clone(), number: String::new(), net: t.net, lines: vec![], meters: 0.0 };
            let (trail, pieces) = by_name.entry(t.name.to_lowercase()).or_insert_with(|| (new(), vec![]));
            trail.net = trail.net.min(t.net);
            if trail.number.is_empty() {
                trail.number.clone_from(&t.number);
            }
            // The whole and a stage of it often have one name.
            if last.replace((&t.name, t.parts.start)) == Some((&t.name, t.parts.start)) {
                continue;
            }
            let side = f64::from(SIDE);
            for line in f.parts(&t.parts).flat_map(inside) {
                pieces.push(line.iter().map(|p| tile.pos(p.0 / side, p.1 / side)).collect());
            }
        }
    }
    let mut trails: Vec<Trail> = by_name
        .into_values()
        .filter_map(|(mut trail, pieces)| {
            trail.lines = join(pieces);
            trail.meters = trail.lines.iter().map(|l| length(l)).sum();
            (!trail.lines.is_empty()).then_some(trail)
        })
        .collect();
    trails.sort_by(|a, b| b.meters.total_cmp(&a.meters).then_with(|| a.name.cmp(&b.name)));
    trails
}

/// The parts of a line within its tile. What lies beyond the edge is in the next tile as well.
fn inside(line: &[Pt]) -> Vec<Vec<(f64, f64)>> {
    let side = f64::from(SIDE);
    let mut out: Vec<Vec<(f64, f64)>> = vec![];
    let mut goes_on = false;
    for w in line.windows(2) {
        let (a, b) = ((f64::from(w[0].0), f64::from(w[0].1)), (f64::from(w[1].0), f64::from(w[1].1)));
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for (start, step) in [(a.0, b.0 - a.0), (a.1, b.1 - a.1)] {
            if step == 0.0 {
                if !(0.0..side).contains(&start) {
                    to = -1.0;
                }
            } else {
                let (one, two) = (-start / step, (side - start) / step);
                from = from.max(one.min(two));
                to = to.min(one.max(two));
            }
        }
        if from >= to {
            goes_on = false;
            continue;
        }
        let at = |part: f64| (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part);
        if !(goes_on && from == 0.0) {
            out.push(vec![at(from)]);
        }
        out.last_mut().expect("one was begun").push(at(to));
        goes_on = to == 1.0;
    }
    out
}

/// Puts pieces together where one goes on at the end of another. The longest come first.
fn join(mut pieces: Vec<Vec<Pos>>) -> Vec<Vec<Pos>> {
    pieces.retain(|p| p.len() > 1);
    pieces.sort_by(|a, b| length(b).total_cmp(&length(a)));
    let mut out = vec![];
    while !pieces.is_empty() {
        let mut line = pieces.remove(0);
        for _ in 0..2 {
            while let Some((i, turn)) = next(line[line.len() - 1], &pieces) {
                let mut more = pieces.remove(i);
                if turn {
                    more.reverse();
                }
                let skip = usize::from(line[line.len() - 1].distance(more[0]) < 1.0);
                line.extend(more.into_iter().skip(skip));
            }
            line.reverse();
        }
        out.push(line);
    }
    out.sort_by(|a, b| length(b).total_cmp(&length(a)));
    out
}

/// The piece that begins or ends nearest to a place, and whether it has to be turned.
fn next(from: Pos, pieces: &[Vec<Pos>]) -> Option<(usize, bool)> {
    let ends = pieces.iter().enumerate().flat_map(|(i, p)| [(i, false, p[0]), (i, true, p[p.len() - 1])]);
    let far = ends.map(|(i, turn, p)| (i, turn, from.distance(p))).filter(|e| e.2 < GAP);
    far.min_by(|a, b| a.2.total_cmp(&b.2)).map(|e| (e.0, e.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvt::{Geometry, Value::Text, Writer};

    fn tile(x: u32, trails: &[(&str, &str)], line: Vec<Pt>) -> (Tile, Arc<Features>) {
        let mut w = Writer::default();
        let keys = [("route_1_network", "route_1_name"), ("route_2_network", "route_2_name")];
        let mut tags = vec![("class", Text("path"))];
        for ((net, name), t) in keys.iter().zip(trails) {
            tags.extend([(*net, Text(t.0)), (*name, Text(t.1))]);
        }
        w.add("transportation_name", Geometry::Lines, &tags, &[line]);
        (Tile { z: ZOOM, x, y: 1300 }, Arc::new(Features::read(&w.finish(), "").unwrap()))
    }

    #[test]
    fn networks_of_trails_only() {
        assert_eq!(Net::read("nwn"), Some(Net { reach: Reach::Nation, bike: false }));
        assert_eq!(Net::read("lcn"), Some(Net { reach: Reach::Local, bike: true }));
        for other in ["", "omt-ie-regional", "IE:national", "nw", "\u{e9}wn"] {
            assert_eq!(Net::read(other), None, "{other}");
        }
    }

    #[test]
    fn one_trail_over_the_edge_of_a_tile() {
        // Each tile goes on a little beyond its edge.
        let tiles = [
            tile(1000, &[("lwn", "Ridge Way"), ("nwn", "Ridge Way")], vec![(1000, 2000), (4160, 2000)]),
            tile(1001, &[("lwn", "Ridge Way")], vec![(2048, 2000), (-64, 2000)]),
        ];
        let found = gather(&tiles);
        assert_eq!(found.len(), 1);
        let t = &found[0];
        assert_eq!((t.lines.len(), t.net.reach), (1, Reach::Nation));
        let side = tiles[0].0.meters();
        let right = side * f64::from(4096 - 1000 + 2048) / 4096.0;
        assert!((t.meters / right - 1.0).abs() < 0.01, "{} {right}", t.meters);
        assert!(!t.is_round());
    }

    #[test]
    fn a_line_leaves_its_tile_and_comes_back() {
        let parts = inside(&[(100, 100), (100, -200), (300, -200), (300, 100), (300, 400)]);
        assert_eq!(parts, [vec![(100.0, 100.0), (100.0, 0.0)], vec![(300.0, 0.0), (300.0, 100.0), (300.0, 400.0)]]);
        assert!(inside(&[(-50, 5), (-50, 900)]).is_empty());
    }

    #[test]
    fn a_round_trail_and_how_far_it_is() {
        let side = [(1000, 1000), (2000, 1000), (2000, 2000), (1000, 2000), (1000, 1000)];
        let found = gather(&[tile(1000, &[("lwn", "Lake Loop")], side.to_vec())]);
        assert!(found[0].is_round());
        let at = |x: f64, y: f64| Tile { z: ZOOM, x: 1000, y: 1300 }.pos(x / 4096.0, y / 4096.0);
        assert!(found[0].away(at(1500.0, 1000.0)) < 5.0);
        let far = found[0].away(at(3000.0, 1500.0));
        assert!((far / at(3000.0, 1500.0).distance(at(2000.0, 1500.0)) - 1.0).abs() < 0.02, "{far}");
    }

    #[test]
    fn far_pieces_stay_apart() {
        let p = |east: f64| Pos::from_flat(Pos::new(53.0, -6.0), (east, 0.0));
        let lines = join(vec![vec![p(0.0), p(100.0)], vec![p(400.0), p(130.0)], vec![p(900.0), p(1500.0)]]);
        assert_eq!(lines.len(), 2);
        assert!((length(&lines[1]) - 400.0).abs() < 2.0);
    }
}
