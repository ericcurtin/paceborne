// SPDX-License-Identifier: Apache-2.0
//! Areas and routes that are saved for places without network. One download stays within what the
//! provider allows. A larger area takes several downloads, and the user starts each of them.

use crate::{
    maps::{lock, Maps, Missing},
    source::{Source, PARALLEL},
    tile::{corridor, cover, cover_count, Tile},
};
use paceborne_core::geo::{Bounds, Pos};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
    Area(Bounds),
    /// Everything within some metres of a line.
    Route {
        line: Vec<Pos>,
        meters: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wish {
    pub name: String,
    pub shape: Shape,
    /// The first and the last zoom of the tiles. 14 has every path and serves all deeper zooms.
    pub from: u8,
    pub to: u8,
    /// Heights as well, for hills, contour lines and climbs.
    pub heights: bool,
}

impl Wish {
    pub fn area(name: &str, area: Bounds) -> Wish {
        Wish { name: name.into(), shape: Shape::Area(area), from: 6, to: 14, heights: true }
    }

    pub fn route(name: &str, line: Vec<Pos>, meters: f64) -> Wish {
        Wish { name: name.into(), shape: Shape::Route { line, meters }, from: 6, to: 14, heights: true }
    }

    fn zooms(&self, source: &Source) -> std::ops::RangeInclusive<u8> {
        self.from.min(self.to)..=self.to.min(source.deepest)
    }

    /// Farther out first, so that a download that was stopped can already be used.
    fn tiles(&self, source: &Source) -> Vec<Tile> {
        self.zooms(source)
            .flat_map(|z| match &self.shape {
                Shape::Area(area) => cover(*area, z),
                Shape::Route { line, meters } => corridor(line, *meters, z).into_iter().collect(),
            })
            .collect()
    }

    fn count(&self, source: &Source) -> u64 {
        match &self.shape {
            Shape::Area(area) => self.zooms(source).map(|z| cover_count(*area, z)).sum(),
            Shape::Route { .. } => self.tiles(source).len() as u64,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Estimate {
    pub tiles: u64,
    /// Tiles that are already here.
    pub have: u64,
    /// About how many bytes are still to come.
    pub bytes: u64,
    /// How many downloads the user has to start.
    pub downloads: u64,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum KeepError {
    #[error("{0} does not allow to save areas. Choose another map source or use a map file.")]
    NotAllowed(String),
    #[error("this area is too large to save")]
    TooLarge,
    #[error("{0}")]
    Missing(#[from] Missing),
    #[error("the map storage: {0}")]
    Storage(String),
}

impl From<rusqlite::Error> for KeepError {
    fn from(e: rusqlite::Error) -> KeepError {
        KeepError::Storage(e.to_string())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub tiles: u64,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Record {
    wish: Wish,
    /// All tiles that belong to it.
    tiles: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub id: i64,
    pub wish: Wish,
    pub tiles: u64,
    /// Less than `tiles` when a part is still to be fetched.
    pub have: u64,
    pub bytes: u64,
}

impl Area {
    pub fn is_complete(&self) -> bool {
        self.have >= self.tiles
    }
}

/// Metres from corner to corner of the largest area that is offered by itself.
const WIDEST: f64 = 45_000.0;

fn across(b: Bounds) -> f64 {
    Pos::new(b.south, b.west).distance(Pos::new(b.north, b.east))
}

fn both(a: Bounds, b: Bounds) -> Bounds {
    Bounds {
        south: a.south.min(b.south),
        west: a.west.min(b.west),
        north: a.north.max(b.north),
        east: a.east.max(b.east),
    }
}

/// The areas where somebody goes out more than once, with two kilometres around them, and how often
/// they were there. The most visited comes first.
pub fn haunts(outings: &[Bounds]) -> Vec<(Bounds, usize)> {
    let mut found: Vec<(Bounds, usize)> = Vec::new();
    for o in outings.iter().filter(|o| across(**o) <= WIDEST) {
        let away = |f: &(Bounds, usize)| f.0.center().distance(o.center());
        let fits = found.iter_mut().filter(|f| across(both(f.0, *o)) <= WIDEST);
        match fits.min_by(|a, b| away(a).total_cmp(&away(b))) {
            Some(f) => *f = (both(f.0, *o), f.1 + 1),
            None => found.push((*o, 1)),
        }
    }
    found.retain(|f| f.1 > 1);
    found.sort_by_key(|f| std::cmp::Reverse(f.1));
    for f in &mut found {
        let (low, high) = (Pos::new(f.0.south, f.0.west), Pos::new(f.0.north, f.0.east));
        let corners =
            [low.moved(180.0, 2000.0), low.moved(270.0, 2000.0), high.moved(0.0, 2000.0), high.moved(90.0, 2000.0)];
        f.0 = Bounds::of(corners).unwrap_or(f.0);
    }
    found
}

/// More would take longer to count than anybody wants to wait.
const MOST: u64 = 200_000;

/// Bytes of a packed vector tile where many people live, by zoom from 0 to 14.
const VECTOR: [u32; 15] = [
    70_000, 110_000, 150_000, 150_000, 150_000, 170_000, 170_000, 160_000, 150_000, 150_000, 140_000, 120_000, 100_000,
    70_000, 70_000,
];
const HEIGHTS: u32 = 95_000;

impl Maps {
    /// The sources of a wish. Both have to allow it.
    fn sources(&self, wish: &Wish) -> Result<Vec<(Source, Vec<Tile>)>, KeepError> {
        let s = self.settings();
        let sources: Vec<Source> = std::iter::once(s.map).chain(s.heights.filter(|_| wish.heights)).collect();
        let mut out = Vec::new();
        for source in sources {
            if source.offline.is_none() {
                return Err(KeepError::NotAllowed(source.name));
            }
            if wish.count(&source) > MOST {
                return Err(KeepError::TooLarge);
            }
            let tiles = wish.tiles(&source);
            out.push((source, tiles));
        }
        Ok(out)
    }

    /// What saving would take. Asks nobody.
    pub fn estimate(&self, wish: &Wish) -> Result<Estimate, KeepError> {
        let mut out = Estimate::default();
        for (n, (source, tiles)) in self.sources(wish)?.into_iter().enumerate() {
            let cache = lock(&self.cache);
            let (mut missing, mut bytes) = (0u64, 0f64);
            let mut sizes = [None; 32];
            for t in &tiles {
                if cache.has(&source.id, *t)? {
                    out.have += 1;
                    continue;
                }
                let guess = if n == 0 { VECTOR[usize::from(t.z).min(14)] } else { HEIGHTS };
                let size = match sizes[usize::from(t.z)] {
                    Some(size) => size,
                    None => cache.mean_size(&source.id, t.z)?.unwrap_or(f64::from(guess)),
                };
                sizes[usize::from(t.z)] = Some(size);
                missing += 1;
                bytes += size;
            }
            let limits = source.offline.ok_or_else(|| KeepError::NotAllowed(source.name.clone()))?;
            out.tiles += tiles.len() as u64;
            out.bytes += bytes as u64;
            out.downloads =
                out.downloads.max(missing.div_ceil(limits.tiles)).max((bytes / limits.bytes as f64).ceil() as u64);
        }
        Ok(out)
    }

    /// Saves an area and fetches what is missing, up to the limit for one download. `report` is
    /// called after every tile, from several threads; it returns false to stop. What was fetched
    /// until then stays, and `keep_on` goes on from there.
    pub fn keep(&self, wish: &Wish, report: &(dyn Fn(Progress) -> bool + Sync)) -> Result<Area, KeepError> {
        let sources = self.sources(wish)?;
        let tiles = sources.iter().map(|s| s.1.len() as u64).sum();
        let json = serde_json::to_string(&Record { wish: wish.clone(), tiles })
            .map_err(|e| KeepError::Storage(e.to_string()))?;
        let id = lock(&self.cache).add_area(&json)?;
        self.fetch_area(id, &sources, tiles, report)
    }

    /// Fetches the next part of an area.
    pub fn keep_on(&self, id: i64, report: &(dyn Fn(Progress) -> bool + Sync)) -> Result<Area, KeepError> {
        let area = self.areas()?.into_iter().find(|a| a.id == id).ok_or(KeepError::Missing(Missing::Damaged))?;
        let sources = self.sources(&area.wish)?;
        let tiles = sources.iter().map(|s| s.1.len() as u64).sum();
        let json =
            serde_json::to_string(&Record { wish: area.wish, tiles }).map_err(|e| KeepError::Storage(e.to_string()))?;
        lock(&self.cache).change_area(id, &json)?;
        self.fetch_area(id, &sources, tiles, report)
    }

    fn fetch_area(
        &self,
        id: i64,
        sources: &[(Source, Vec<Tile>)],
        tiles: u64,
        report: &(dyn Fn(Progress) -> bool + Sync),
    ) -> Result<Area, KeepError> {
        let online = self.settings().online;
        let (done, bytes) = (AtomicU64::new(0), AtomicU64::new(0));
        let stop = AtomicBool::new(false);
        let mut trouble = None;
        for (source, all) in sources {
            // What is here is tied to the area first, so that it cannot be pushed out meanwhile.
            let mut missing = Vec::new();
            {
                let mut cache = lock(&self.cache);
                done.fetch_add(cache.keep(id, &source.id, all)?, Ordering::Relaxed);
                for t in all {
                    if !cache.has(&source.id, *t)? {
                        missing.push(*t);
                    }
                }
            }
            if missing.is_empty() || stop.load(Ordering::Relaxed) {
                continue;
            }
            if !online {
                trouble = Some(Missing::Off);
                break;
            }
            let limits = source.offline.ok_or_else(|| KeepError::NotAllowed(source.name.clone()))?;
            missing.truncate(limits.tiles as usize);
            let next = AtomicUsize::new(0);
            let part = AtomicU64::new(0);
            let why = std::thread::scope(|s| {
                let work = || {
                    let mut tries = 0;
                    while !stop.load(Ordering::Relaxed) && part.load(Ordering::Relaxed) < limits.bytes {
                        let Some(&tile) = missing.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                        let got = loop {
                            match self.tile_if(source, tile, true) {
                                // The screen has moved on, but this is still wanted.
                                Err(Missing::GaveUp) => {}
                                Err(Missing::Waiting(s)) if s <= 30 && tries < 5 && !stop.load(Ordering::Relaxed) => {
                                    tries += 1;
                                    std::thread::sleep(std::time::Duration::from_secs(s));
                                }
                                Err(Missing::NoNetwork) if tries < 5 && !stop.load(Ordering::Relaxed) => {
                                    std::thread::sleep(std::time::Duration::from_secs(1 << tries));
                                    tries += 1;
                                }
                                Err(Missing::Refused(500..=599)) if tries < 5 => tries += 1,
                                got => break got,
                            }
                        };
                        let size = match got {
                            Ok(data) => data.map_or(0, |d| d.len() as u64),
                            Err(why) => {
                                stop.store(true, Ordering::Relaxed);
                                return Some(why);
                            }
                        };
                        let _ = lock(&self.cache).keep(id, &source.id, &[tile]);
                        part.fetch_add(size, Ordering::Relaxed);
                        let now = Progress {
                            done: done.fetch_add(1, Ordering::Relaxed) + 1,
                            tiles,
                            bytes: bytes.fetch_add(size, Ordering::Relaxed) + size,
                        };
                        if !report(now) {
                            stop.store(true, Ordering::Relaxed);
                        }
                    }
                    None
                };
                let workers: Vec<_> = (0..PARALLEL).map(|_| s.spawn(work)).collect();
                workers.into_iter().filter_map(|w| w.join().ok().flatten()).next()
            });
            trouble = trouble.or(why);
        }
        match trouble {
            Some(why) => Err(why.into()),
            None => self.areas()?.into_iter().find(|a| a.id == id).ok_or(KeepError::Missing(Missing::Damaged)),
        }
    }

    pub fn areas(&self) -> Result<Vec<Area>, KeepError> {
        let rows = lock(&self.cache).areas()?;
        let read = |(id, json, have, bytes): (i64, String, u64, u64)| {
            let r: Record = serde_json::from_str(&json).ok()?;
            Some(Area { id, wish: r.wish, tiles: r.tiles, have, bytes })
        };
        Ok(rows.into_iter().filter_map(read).collect())
    }

    /// Deletes an area. Tiles that belong to another area as well stay.
    pub fn drop_area(&self, id: i64) -> Result<(), KeepError> {
        Ok(lock(&self.cache).drop_area(id)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        maps::{tests::maps, Settings},
        source::Limits,
    };

    fn town() -> Wish {
        Wish { from: 10, ..Wish::area("Town", Bounds { south: 47.0, west: 8.0, north: 47.08, east: 8.12 }) }
    }

    #[test]
    fn the_places_of_many_outings_become_areas() {
        let home = Pos::new(53.3, -6.2);
        let round = |at: Pos, meters: f64| Bounds::of([at, at.moved(45.0, meters)]).unwrap();
        let far = home.moved(270.0, 180_000.0);
        let outings = [
            round(home, 5_000.0),
            round(far, 9_000.0),
            round(home.moved(180.0, 6_000.0), 4_000.0),
            round(home, 120_000.0),
            round(far, 3_000.0),
            round(home, 8_000.0),
            round(home.moved(0.0, 400_000.0), 5_000.0),
        ];
        let found = haunts(&outings);
        assert_eq!(found.iter().map(|f| f.1).collect::<Vec<_>>(), [3, 2]);
        assert!(found[0].0.contains(home.moved(180.0, 7_500.0)) && !found[0].0.contains(far));
        assert!(found.iter().all(|f| across(f.0) < WIDEST + 6_000.0));
    }

    #[test]
    fn saves_an_area_for_later() {
        let (fake, m) = maps(true);
        let e = m.estimate(&town()).unwrap();
        assert!(e.tiles > 40 && e.have == 0 && e.bytes > 1_000_000 && e.downloads == 1, "{e:?}");
        assert!(lock(&fake.log).is_empty(), "an estimate asks nobody");
        let seen = AtomicU64::new(0);
        let area = m
            .keep(&town(), &|p| {
                seen.fetch_max(p.done, Ordering::Relaxed);
                p.done <= p.tiles
            })
            .unwrap();
        assert!(area.is_complete() && area.tiles == e.tiles && area.bytes > 0);
        assert_eq!(seen.into_inner(), e.tiles);
        // Everything there works without network now, and nothing pushes it out.
        m.change(Settings { online: false, limit: 0, ..m.settings() }).unwrap();
        let inside = Tile::at(Pos::new(47.04, 8.06), 16);
        assert_eq!(m.picture(inside, &crate::Look::default()).missing, None);
        assert_eq!(m.estimate(&town()).unwrap().downloads, 0);
        m.drop_area(area.id).unwrap();
        assert!(m.areas().unwrap().is_empty());
        assert_eq!(m.room().unwrap().tiles, 0);
    }

    #[test]
    fn stops_and_goes_on() {
        let (_, m) = maps(true);
        let area = m.keep(&town(), &|p| p.done < 10).unwrap();
        assert!(!area.is_complete() && area.have >= 10, "{area:?}");
        let area = m.keep_on(area.id, &|_| true).unwrap();
        assert!(area.is_complete());
        assert_eq!(m.areas().unwrap().len(), 1);
    }

    #[test]
    fn keeps_to_the_limits_of_the_provider() {
        let (fake, m) = maps(true);
        let mut s = m.settings();
        s.map.offline = Some(Limits { tiles: 20, bytes: 1 << 30 });
        s.heights = None;
        m.change(s.clone()).unwrap();
        let e = m.estimate(&town()).unwrap();
        assert!(e.downloads > 1);
        let area = m.keep(&town(), &|_| true).unwrap();
        assert_eq!(area.have, 20);
        assert_eq!(lock(&fake.log).iter().filter(|l| l.0.ends_with(".pbf")).count(), 20);
        s.map = Source::openstreetmap();
        m.change(s).unwrap();
        assert!(matches!(m.keep(&town(), &|_| true), Err(KeepError::NotAllowed(_))));
    }

    #[test]
    fn says_when_the_network_is_off() {
        let (_, m) = maps(false);
        assert_eq!(m.keep(&town(), &|_| true), Err(KeepError::Missing(Missing::Off)));
        // The area is remembered and can be fetched later.
        assert_eq!(m.areas().unwrap()[0].have, 0);
        let world = Wish::area("World", Bounds { south: -80.0, west: -180.0, north: 80.0, east: 180.0 });
        assert_eq!(m.estimate(&world), Err(KeepError::TooLarge));
    }

    #[test]
    fn a_route_needs_fewer_tiles_than_its_area() {
        let (_, m) = maps(false);
        let a = Pos::new(47.0, 8.0);
        let line = vec![a, a.moved(45.0, 20_000.0)];
        let route = m.estimate(&Wish::route("Way", line.clone(), 500.0)).unwrap();
        let area = m.estimate(&Wish::area("Way", Bounds::of(line).unwrap())).unwrap();
        assert!(route.tiles * 2 < area.tiles, "{} {}", route.tiles, area.tiles);
    }
}
