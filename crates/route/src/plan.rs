// SPDX-License-Identifier: Apache-2.0
//! From the map to the network, and from a wish to a finished plan. This is what a screen calls.
//! Everything here takes from some milliseconds to seconds, so it belongs on a thread of its own.

use crate::{
    cues::{course, from_line},
    graph::{Graph, ZOOM},
    loops::{loops, Loop},
    profile::Profile,
    search::{Mix, NoWay, Route, Router, REACH},
    time::Pace,
};
use paceborne_core::geo::{Bounds, Pos};
use paceborne_formats::course::Course;
use paceborne_map::{
    elevation,
    features::Features,
    tile::{between, cover, cover_count, grow, Tile},
    Maps, Missing,
};
use std::sync::Arc;

/// More tiles than this take too long and too much memory. It is an area of about 35 km by 35 km
/// in the middle of Europe.
pub const MOST_TILES: u64 = 500;

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum PlanError {
    #[error("the area is too large for a route in one piece")]
    TooLarge,
    /// Not one tile of the area is here.
    #[error("the map of this area is not here: {0}")]
    NoMap(Missing),
    #[error(transparent)]
    NoWay(#[from] NoWay),
}

/// The network of an area.
pub struct Land {
    pub graph: Graph,
    /// How many tiles of the area are not here, and why. Routes avoid them.
    pub gaps: usize,
    pub missing: Option<Missing>,
    /// False when the heights are not here. Then hills do not count.
    pub has_heights: bool,
}

/// A route that can be shown, followed and saved.
#[derive(Clone, Debug)]
pub struct Plan {
    pub route: Route,
    pub course: Course,
    pub mix: Mix,
    /// Nothing without terrain tiles.
    pub profile: Option<elevation::Profile>,
    pub seconds: f64,
    /// Only for loops: 0 to 1.
    pub score: Option<f64>,
}

/// The area to load for a way over some places.
pub fn area_around(places: &[Pos]) -> Option<Bounds> {
    let area = Bounds::of(places.iter().copied())?;
    let across = Pos::new(area.south, area.west).distance(Pos::new(area.north, area.east));
    Some(grow(area, (across * 0.25).clamp(600.0, 5000.0)))
}

/// The area to load for loops of some metres.
pub fn area_for_loops(start: Pos, meters: f64) -> Option<Bounds> {
    // Even a loop that goes straight out is nearly always within a third of its length.
    Some(grow(Bounds::of([start])?, meters * 0.34 + 300.0))
}

impl Land {
    /// Loads the tiles of an area and makes the network.
    pub fn load(maps: &Maps, area: Bounds) -> Result<Land, PlanError> {
        if cover_count(area, ZOOM) > MOST_TILES {
            return Err(PlanError::TooLarge);
        }
        let tiles = cover(area, ZOOM);
        let mut found: Vec<(Tile, Arc<Features>)> = Vec::new();
        let mut missing = None;
        // A few at a time; `Maps` sees to it that no server gets more than it allows.
        let results = std::thread::scope(|s| {
            let parts = tiles.chunks(tiles.len().div_ceil(4).max(1));
            let jobs: Vec<_> = parts
                .map(|part| s.spawn(move || part.iter().map(|t| (*t, maps.features(*t))).collect::<Vec<_>>()))
                .collect();
            jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect::<Vec<_>>()
        });
        for (tile, result) in results {
            match result {
                Ok(f) => found.push((tile, f)),
                Err(why) => missing = Some(why),
            }
        }
        if let (true, Some(why)) = (found.is_empty(), &missing) {
            return Err(PlanError::NoMap(why.clone()));
        }
        let gaps = tiles.len() - found.len();
        let views: Vec<(Tile, &Features)> = found.iter().map(|(t, f)| (*t, &**f)).collect();
        let mut graph = Graph::new(&views);
        // After the first height that is missing nobody is asked for the others.
        let mut lost = false;
        graph.set_heights(|p| {
            if lost {
                return None;
            }
            let height = maps.height(p).ok();
            lost = height.is_none();
            height
        });
        Ok(Land { has_heights: graph.has_heights(), graph, gaps, missing })
    }

    fn finish(&self, maps: &Maps, router: &Router, route: Route, name: &str, pace: &Pace) -> Plan {
        let mut course = course(&self.graph, &router.profile, &route, name, pace.sport);
        let line: Vec<Pos> = course.places.iter().map(|p| p.pos).collect();
        let profile = maps.profile(&line).ok().filter(|p| p.heights.len() > 1);
        if let Some(p) = &profile {
            for place in &mut course.places {
                place.alt = p.at(place.dist).map(|h| h as f32);
            }
        }
        let mix = route.mix(&self.graph);
        let seconds = pace.seconds(course.meters(), profile.as_ref());
        Plan { route, course, mix, profile, seconds, score: None }
    }

    /// The best way over the places in order.
    pub fn route(&self, maps: &Maps, router: &mut Router, places: &[Pos], pace: &Pace) -> Result<Plan, PlanError> {
        let route = router.route(places)?;
        Ok(self.finish(maps, router, route, "", pace))
    }

    /// Up to `most` round trips of a wished length, the best first. They are named after where they
    /// set out to.
    pub fn loops(
        &self,
        maps: &Maps,
        router: &mut Router,
        start: Pos,
        meters: f64,
        most: usize,
        pace: &Pace,
    ) -> Result<Vec<Plan>, PlanError> {
        let found: Vec<Loop> = loops(router, start, meters, most)?;
        Ok(found
            .into_iter()
            .map(|l| {
                let name = paceborne_words::say!("Loop to the {}", compass(l.toward));
                Plan { score: Some(l.score), ..self.finish(maps, router, l.route, &name, pace) }
            })
            .collect())
    }

    /// True when there is a way near the place.
    pub fn reaches(&self, router: &Router, pos: Pos) -> bool {
        router.snap(pos, REACH).is_some()
    }
}

/// The places joined by straight lines, for ground without ways or without a map.
pub fn straight(maps: &Maps, places: &[Pos], pace: &Pace) -> Result<Plan, PlanError> {
    let long: f64 = places.windows(2).map(|w| w[0].distance(w[1])).sum();
    if long < 1.0 {
        return Err(NoWay::Few.into());
    }
    if long > 500_000.0 {
        return Err(PlanError::TooLarge);
    }
    let step = (long / 4000.0).max(20.0);
    let mut line = Vec::new();
    for w in places.windows(2) {
        let n = (w[0].distance(w[1]) / step).ceil().max(1.0) as u32;
        line.extend((0..n).map(|i| between(w[0], w[1], f64::from(i) / f64::from(n))));
    }
    line.extend(places.last());
    let profile = maps.profile(&line).ok().filter(|p| p.heights.len() > 1);
    let mut course = Course::new("", pace.sport, line.into_iter().map(|p| (p, None)));
    if let Some(p) = &profile {
        for place in &mut course.places {
            place.alt = p.at(place.dist).map(|h| h as f32);
        }
    }
    from_line(&mut course);
    let mix = Mix { meters: course.meters(), unknown: course.meters(), ..Mix::default() };
    let seconds = pace.seconds(course.meters(), profile.as_ref());
    Ok(Plan { route: Route::default(), course, mix, profile, seconds, score: None })
}

/// One of the eight directions.
pub fn compass(degrees: f64) -> &'static str {
    const NAMES: [&str; 8] = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];
    NAMES[(degrees.rem_euclid(360.0) / 45.0).round() as usize % 8]
}

/// A router for the area with the wishes of the user.
pub fn router<'a>(land: &'a Land, profile: Profile, liking: Option<&'a [f32]>) -> Router<'a> {
    let mut router = Router::new(&land.graph, profile);
    router.liking = liking;
    router
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        graph::tests::T,
        profile::Mode,
        search::tests::{at, grid_tile},
    };
    use paceborne_core::sport::Sport;
    use paceborne_map::{
        cache::Cache,
        net::{Answer, Ask, Fetch},
        relief::made_up,
        Settings,
    };

    /// A server with one town.
    struct Town;

    impl Fetch for Town {
        fn fetch(&self, ask: &Ask) -> Result<Answer, String> {
            if ask.url.ends_with("/planet") {
                let body = br#"{"tiles":["https://tiles.openfreemap.org/planet/v1/{z}/{x}/{y}.pbf"]}"#.to_vec();
                return Ok(Answer { status: 200, body, ..Answer::default() });
            }
            let n: Vec<u32> = ask.url.split(['/', '.']).filter_map(|p| p.parse().ok()).collect();
            let &[.., z, x, y] = &n[..] else { return Err("no".into()) };
            let t = Tile { z: z as u8, x, y };
            let body = match (ask.url.ends_with(".png"), t == T) {
                (true, _) => made_up(t, 32, |p| (p.lat - T.pos(0.5, 1.0).lat) * 4000.0).write(),
                (false, true) => grid_tile(),
                _ => return Ok(Answer { status: 404, ..Answer::default() }),
            };
            Ok(Answer { status: 200, body, fresh_s: Some(300), ..Answer::default() })
        }
    }

    fn maps(online: bool) -> Maps {
        let settings = Settings { online, ..Settings::default() };
        Maps::with(Cache::in_memory(1 << 24).unwrap(), settings, Arc::new(Town))
    }

    #[test]
    fn plans_from_the_map() {
        let maps = maps(true);
        let places = [at(600, 600), at(1800, 3000)];
        let land = Land::load(&maps, area_around(&places).unwrap()).unwrap();
        assert!(land.has_heights && land.gaps == 0 && land.missing.is_none());
        let pace = Pace::usual(Sport::Run);
        let mut router = router(&land, Profile::new(Mode::Run), None);
        let plan = land.route(&maps, &mut router, &places, &pace).unwrap();
        assert!((plan.course.meters() - plan.mix.meters).abs() < plan.mix.meters * 0.01);
        assert!(!plan.course.cues.is_empty() && plan.course.places.iter().all(|p| p.alt.is_some()));
        // It leads south, and the ground falls that way.
        let profile = plan.profile.unwrap();
        assert!(profile.down > 20.0 && profile.up < 3.0, "{} {}", profile.up, profile.down);
        assert!((plan.seconds / (plan.mix.meters / 2.7) - 1.0).abs() < 0.13);
        let loops = land.loops(&maps, &mut router, at(1800, 1400), 2500.0, 2, &pace).unwrap();
        assert!(loops[0].course.name.starts_with("Loop to the ") && loops[0].score > Some(0.4));
    }

    #[test]
    fn straight_lines_need_no_ways() {
        let pace = Pace::usual(Sport::Hike);
        let places = [at(600, 600), at(1800, 600), at(1800, 3000)];
        for online in [true, false] {
            let plan = straight(&maps(online), &places, &pace).unwrap();
            let long: f64 = places.windows(2).map(|w| w[0].distance(w[1])).sum();
            assert!((plan.course.meters() - long).abs() < 1.0);
            assert_eq!(plan.profile.is_some(), online);
            assert_eq!(plan.course.cues.len(), 1, "one corner");
        }
        assert!(straight(&maps(false), &places[..1], &pace).is_err());
    }

    #[test]
    fn says_what_is_missing() {
        let maps = maps(false);
        let area = area_around(&[at(600, 600)]).unwrap();
        assert_eq!(Land::load(&maps, area).err(), Some(PlanError::NoMap(Missing::Off)));
        assert_eq!(Land::load(&maps, grow(area, 40_000.0)).err(), Some(PlanError::TooLarge));
        assert_eq!([compass(0.0), compass(350.0), compass(225.0)], ["north", "north", "south-west"]);
    }
}
