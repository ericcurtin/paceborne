// SPDX-License-Identifier: Apache-2.0
//! Tiles for the screen: from memory, from the cache, or from the network when the user has
//! switched it on. All calls may come from any thread and wait for their answer.

use crate::{
    archive::Archive,
    cache::{Cache, Room, Stored},
    draw::{draw, Look, Picture},
    features::{Features, Spot, SIDE},
    net::{Answer, Ask, Fetch},
    relief::{height, Encoding, Heights, Relief},
    source::{host, Content, Credit, Origin, Source, PARALLEL},
    style::{Kind, Theme},
    tile::Tile,
};
use paceborne_core::{geo::Pos, units::Units};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const DAY: i64 = 86_400;

/// What the user has chosen. The network is off until it is switched on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub online: bool,
    pub map: Source,
    pub heights: Option<Source>,
    /// Asked only while `kind` is the one with photos.
    pub photos: Option<Source>,
    /// For names on the map, such as `de`. Empty for the names as they are written there.
    pub language: String,
    pub kind: Kind,
    /// Bytes for tiles that were looked at. Saved areas come on top.
    pub limit: u64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            online: false,
            map: Source::open_free_map(),
            heights: Some(Source::terrain_tiles()),
            photos: Some(Source::sentinel()),
            language: String::new(),
            kind: Kind::Street,
            limit: 200 << 20,
        }
    }
}

/// Why a tile is not here.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Missing {
    #[error("maps from the network are switched off")]
    Off,
    #[error("the map server cannot be reached")]
    NoNetwork,
    /// The server is given time to recover.
    #[error("the map server is busy, next try in {0} s")]
    Waiting(u64),
    #[error("the map server refused with status {0}")]
    Refused(u16),
    /// Something else is on the screen by now.
    #[error("no longer needed")]
    GaveUp,
    #[error("the map data is damaged")]
    Damaged,
    #[error("{0}")]
    File(String),
}

/// A tile as PNG, or as JPEG for a photo. When something is missing it says what, and shows what is
/// known from farther out.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub png: Arc<Vec<u8>>,
    pub missing: Option<Missing>,
}

impl Drawn {
    /// For the head of an answer.
    pub fn kind(&self) -> &'static str {
        if self.png.starts_with(&[0xff, 0xd8]) {
            "image/jpeg"
        } else {
            "image/png"
        }
    }
}

/// Keeps what was used last, up to a sum of sizes.
struct Recent<K, V> {
    items: HashMap<K, (V, usize, u64)>,
    size: usize,
    most: usize,
    clock: u64,
}

impl<K: Hash + Eq + Clone, V: Clone> Recent<K, V> {
    fn new(most: usize) -> Recent<K, V> {
        Recent { items: HashMap::new(), size: 0, most, clock: 0 }
    }

    fn get(&mut self, key: &K) -> Option<V> {
        self.clock += 1;
        let item = self.items.get_mut(key)?;
        item.2 = self.clock;
        Some(item.0.clone())
    }

    fn put(&mut self, key: K, value: V, size: usize) {
        self.clock += 1;
        if let Some(old) = self.items.insert(key, (value, size, self.clock)) {
            self.size -= old.1;
        }
        self.size += size;
        while self.size > self.most && self.items.len() > 1 {
            let oldest = self.items.iter().min_by_key(|(_, v)| v.2).map(|(k, _)| k.clone());
            let Some(gone) = oldest.and_then(|k| self.items.remove(&k)) else { break };
            self.size -= gone.1;
        }
    }

    fn clear(&mut self) {
        self.items.clear();
        self.size = 0;
    }
}

/// Lets a few requests through at the same time. Who asked last comes first, because that is what
/// is on the screen now.
#[derive(Default)]
struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

#[derive(Default)]
struct GateState {
    busy: usize,
    next: u64,
    /// Everybody with a lower number gives up.
    floor: u64,
    waiting: Vec<u64>,
}

struct Pass<'a>(&'a Gate);

impl Gate {
    fn enter(&self) -> Option<Pass<'_>> {
        let mut s = lock(&self.state);
        let me = s.next;
        s.next += 1;
        s.waiting.push(me);
        loop {
            if me < s.floor {
                s.waiting.retain(|w| *w != me);
                self.changed.notify_all();
                return None;
            }
            if s.busy < PARALLEL && s.waiting.last() == Some(&me) {
                s.waiting.pop();
                s.busy += 1;
                self.changed.notify_all();
                return Some(Pass(self));
            }
            s = self.changed.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn give_up(&self) {
        let mut s = lock(&self.state);
        s.floor = s.next;
        self.changed.notify_all();
    }
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        lock(&self.0.state).busy -= 1;
        self.0.changed.notify_all();
    }
}

#[derive(Clone, Copy, Default)]
struct Trouble {
    count: u32,
    until: Option<Instant>,
    /// There was no answer at all, as without a connection.
    silent: bool,
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

type Key = (String, Tile);
type PictureKey = (Tile, Theme, u32, bool, Option<bool>, Kind);

pub struct Maps {
    pub(crate) cache: Mutex<Cache>,
    settings: RwLock<Settings>,
    fetch: Arc<dyn Fetch>,
    gate: Gate,
    trouble: Mutex<HashMap<String, Trouble>>,
    /// Tiles that somebody is fetching now.
    busy: Mutex<HashSet<Key>>,
    done: Condvar,
    files: Mutex<HashMap<PathBuf, Arc<Archive>>>,
    features: Mutex<Recent<Key, Arc<Features>>>,
    heights: Mutex<Recent<Key, Arc<Heights>>>,
    pictures: Mutex<Recent<PictureKey, Arc<Vec<u8>>>>,
    requests: AtomicU64,
    received: AtomicU64,
    /// Part of the path of each tile.
    version: AtomicU64,
    /// What the last frame with a heat map showed.
    pub(crate) heat: Mutex<Option<Arc<crate::heat::Heat>>>,
}

impl Maps {
    /// The cache lies in `dir`. When it cannot be used there, it is kept in memory.
    pub fn open(dir: &Path, settings: Settings, fetch: Arc<dyn Fetch>) -> crate::cache::Result<Maps> {
        let cache = Cache::open(dir, settings.limit).or_else(|_| Cache::in_memory(settings.limit))?;
        Ok(Maps::with(cache, settings, fetch))
    }

    pub fn with(cache: Cache, settings: Settings, fetch: Arc<dyn Fetch>) -> Maps {
        Maps {
            cache: Mutex::new(cache),
            settings: RwLock::new(settings),
            fetch,
            gate: Gate::default(),
            trouble: Mutex::default(),
            busy: Mutex::default(),
            done: Condvar::new(),
            files: Mutex::default(),
            features: Mutex::new(Recent::new(48 << 20)),
            heights: Mutex::new(Recent::new(12 << 20)),
            pictures: Mutex::new(Recent::new(24 << 20)),
            requests: AtomicU64::new(0),
            received: AtomicU64::new(0),
            // Paths from an earlier start never come back.
            version: AtomicU64::new(now().unsigned_abs()),
            heat: Mutex::default(),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Asks servers again that gave no answer. One that is busy keeps its rest.
    pub fn try_now(&self) {
        lock(&self.trouble).retain(|_, t| !t.silent);
    }

    pub fn change(&self, settings: Settings) -> crate::cache::Result {
        lock(&self.cache).set_limit(settings.limit)?;
        *self.settings.write().unwrap_or_else(PoisonError::into_inner) = settings;
        self.gate.give_up();
        lock(&self.trouble).clear();
        lock(&self.files).clear();
        lock(&self.features).clear();
        lock(&self.heights).clear();
        lock(&self.pictures).clear();
        self.version.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    pub(crate) fn version(&self) -> u64 {
        self.version.load(Ordering::Relaxed)
    }

    /// What has to be written on the map, without doubles.
    pub fn credits(&self) -> Vec<Credit> {
        let s = self.settings();
        let mut out = Vec::new();
        let photos = s.photos.iter().filter(|_| s.kind == Kind::Photo);
        for source in std::iter::once(&s.map).chain(&s.heights).chain(photos) {
            for credit in &source.credits {
                if !out.contains(credit) {
                    out.push(credit.clone());
                }
            }
            if let Origin::File(path) = &source.origin {
                if let Ok(file) = self.file(path) {
                    let credit = Credit { text: file.credit.clone(), link: String::new() };
                    if !credit.text.is_empty() && !out.contains(&credit) {
                        out.push(credit);
                    }
                }
            }
        }
        out
    }

    /// Requests and bytes since the start.
    pub fn traffic(&self) -> (u64, u64) {
        (self.requests.load(Ordering::Relaxed), self.received.load(Ordering::Relaxed))
    }

    pub fn room(&self) -> crate::cache::Result<Room> {
        lock(&self.cache).room()
    }

    /// Deletes the tiles that belong to no saved area.
    pub fn clear(&self) -> crate::cache::Result {
        lock(&self.pictures).clear();
        lock(&self.features).clear();
        lock(&self.heights).clear();
        lock(&self.cache).clear()
    }

    /// Ends the waiting of all earlier calls, for when the map has moved on.
    pub fn give_up(&self) {
        self.gate.give_up();
    }

    fn file(&self, path: &Path) -> Result<Arc<Archive>, Missing> {
        let mut files = lock(&self.files);
        if let Some(file) = files.get(path) {
            return Ok(file.clone());
        }
        let file = Arc::new(Archive::open(path).map_err(|e| Missing::File(e.to_string()))?);
        files.insert(path.into(), file.clone());
        Ok(file)
    }

    /// The last zoom that a source has.
    fn deepest(&self, source: &Source) -> u8 {
        match &source.origin {
            Origin::File(path) => self.file(path).map_or(source.deepest, |f| f.deepest),
            _ => source.deepest,
        }
    }

    /// The bytes of a tile. Nothing when the source has no such tile, as on the open sea.
    pub fn tile(&self, source: &Source, tile: Tile) -> Result<Option<Vec<u8>>, Missing> {
        self.tile_if(source, tile, self.online())
    }

    fn online(&self) -> bool {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).online
    }

    pub(crate) fn tile_if(&self, source: &Source, tile: Tile, online: bool) -> Result<Option<Vec<u8>>, Missing> {
        if let Origin::File(path) = &source.origin {
            return self.file(path)?.tile(tile).map_err(|e| Missing::File(e.to_string()));
        }
        let whole = |s: Stored| (!s.data.is_empty()).then_some(s.data);
        let look = || lock(&self.cache).get(&source.id, tile, now()).ok().flatten();
        let old = match look() {
            Some(s) if s.fresh > now() || !online => return Ok(whole(s)),
            None if !online => return Err(Missing::Off),
            old => old,
        };
        // Two views may ask for the same tile: one fetches, the others wait and look again.
        let key = (source.id.clone(), tile);
        {
            let mut busy = lock(&self.busy);
            if busy.contains(&key) {
                while busy.contains(&key) {
                    busy = self.done.wait(busy).unwrap_or_else(PoisonError::into_inner);
                }
                drop(busy);
                return look().map(whole).ok_or(Missing::NoNetwork);
            }
            busy.insert(key.clone());
        }
        let got = self.renew(source, tile, old.as_ref());
        lock(&self.busy).remove(&key);
        self.done.notify_all();
        match (got, old) {
            (Ok(Some(new)), _) => Ok(whole(new)),
            // Unchanged, or no answer: the old copy is better than nothing.
            (_, Some(old)) => Ok(whole(old)),
            (Ok(None), None) => Err(Missing::Damaged),
            (Err(why), None) => Err(why),
        }
    }

    /// Asks the server. Returns nothing when the copy that is here is still good.
    fn renew(&self, source: &Source, tile: Tile, old: Option<&Stored>) -> Result<Option<Stored>, Missing> {
        let (url, made) = self.address(source, false)?;
        let mut answer = self.ask(&fill(&url, tile), old)?;
        if matches!(answer.status, 404 | 410) && matches!(source.origin, Origin::Described(_)) && now() - made > 3600 {
            // The tiles may have moved to a newer address.
            let (next, _) = self.address(source, true)?;
            if next != url {
                answer = self.ask(&fill(&next, tile), old)?;
            }
        }
        let keep = |fresh: Option<u64>| {
            let most = i64::from(source.keep_days.max(1)) * DAY;
            now() + fresh.map_or(most, |f| (f.min(1 << 40) as i64).clamp(7 * DAY.min(most), most))
        };
        let new = match answer.status {
            200 => Stored {
                data: answer.body,
                etag: answer.etag,
                modified: answer.modified,
                fetched: now(),
                fresh: keep(answer.fresh_s),
            },
            // Nothing is there, as on the open sea.
            204 | 404 | 410 => Stored { fetched: now(), fresh: now() + 7 * DAY, ..Stored::default() },
            304 => {
                let _ = lock(&self.cache).refresh(&source.id, tile, now(), keep(answer.fresh_s));
                return Ok(None);
            }
            status => return Err(Missing::Refused(status)),
        };
        // A full disk must not stop the map.
        let _ = lock(&self.cache).put(&source.id, tile, &new);
        Ok(Some(new))
    }

    /// One request, if the server is not to be left alone at the moment.
    fn ask(&self, url: &str, old: Option<&Stored>) -> Result<Answer, Missing> {
        let host = host(url).to_string();
        let rest = |t: &Trouble| Some((t.until?.checked_duration_since(Instant::now())?, t.silent));
        let check = || match lock(&self.trouble).get(&host).and_then(rest) {
            Some((_, true)) => Err(Missing::NoNetwork),
            Some((left, false)) => Err(Missing::Waiting(left.as_secs() + 1)),
            None => Ok(()),
        };
        check()?;
        let _pass = self.gate.enter().ok_or(Missing::GaveUp)?;
        check()?;
        self.requests.fetch_add(1, Ordering::Relaxed);
        let ask =
            Ask { url, etag: old.and_then(|o| o.etag.as_deref()), modified: old.and_then(|o| o.modified.as_deref()) };
        let answer = self.fetch.fetch(&ask);
        let mut trouble = lock(&self.trouble);
        let entry = trouble.entry(host).or_default();
        let (wait, out) = match answer {
            Ok(a) => {
                self.received.fetch_add(a.body.len() as u64, Ordering::Relaxed);
                let wait = match a.status {
                    200..=399 | 404 | 410 => None,
                    // Asked to slow down, or not well.
                    408 | 429 | 500..=599 => Some(a.retry_s.unwrap_or(0).max(2 << entry.count.min(8)).min(3600)),
                    // Not wanted: asking again and again would be rude.
                    _ => Some(600),
                };
                (wait, Ok(a))
            }
            Err(_) => (Some(1 << entry.count.min(6)), Err(Missing::NoNetwork)),
        };
        match wait {
            None => *entry = Trouble::default(),
            Some(s) => {
                let until = Some(Instant::now() + Duration::from_secs(s));
                *entry = Trouble { count: entry.count + 1, until, silent: out.is_err() }
            }
        }
        out
    }

    /// The address with its gaps, and when it was found out.
    fn address(&self, source: &Source, again: bool) -> Result<(String, i64), Missing> {
        let about = match &source.origin {
            Origin::Tiles(url) => return Ok((url.clone(), now())),
            Origin::Described(url) => url,
            Origin::File(_) => return Err(Missing::Damaged),
        };
        let known = lock(&self.cache).note(about).ok().flatten();
        if let Some((url, fresh)) = known.clone().filter(|k| !again && k.1 > now()) {
            return Ok((url, fresh - 7 * DAY));
        }
        let read = |a: &Answer| {
            let text = crate::mvt::plain(&a.body).ok()?;
            let json: serde_json::Value = serde_json::from_slice(&text).ok()?;
            let url = json["tiles"].get(0)?.as_str()?;
            // The address may be given from the root of the server.
            let url = match url.strip_prefix('/') {
                Some(rest) => {
                    let start = about.find("://").map_or(0, |i| i + 3);
                    let end = about[start..].find('/').map_or(about.len(), |i| start + i);
                    format!("{}/{rest}", &about[..end])
                }
                None => url.to_string(),
            };
            (url.contains("{z}") && url.contains("://")).then_some(url)
        };
        match self.ask(about, None) {
            Ok(a) if a.status == 200 => {
                let url = read(&a).ok_or(Missing::Damaged)?;
                let _ = lock(&self.cache).put_note(about, &url, now() + 7 * DAY);
                Ok((url, now()))
            }
            other => match (known, other) {
                (Some((url, _)), _) => Ok((url, now())),
                (None, Ok(a)) => Err(Missing::Refused(a.status)),
                (None, Err(why)) => Err(why),
            },
        }
    }

    /// What a vector tile shows. Tiles without anything are empty.
    pub fn features(&self, tile: Tile) -> Result<Arc<Features>, Missing> {
        self.features_if(tile, self.online())
    }

    fn features_if(&self, tile: Tile, online: bool) -> Result<Arc<Features>, Missing> {
        let s = self.settings();
        let key = (s.map.id.clone(), tile);
        if let Some(f) = lock(&self.features).get(&key) {
            return Ok(f);
        }
        let data = self.tile_if(&s.map, tile, online)?;
        let features = match data {
            Some(data) => Features::read(&data, &s.language).map_err(|_| Missing::Damaged)?,
            None => Features::default(),
        };
        let features = Arc::new(features);
        lock(&self.features).put(key, features.clone(), features.size() + 200);
        Ok(features)
    }

    /// The heights of one terrain tile.
    pub fn heights(&self, tile: Tile) -> Result<Arc<Heights>, Missing> {
        let source = self.settings().heights.ok_or(Missing::Off)?;
        let key = (source.id.clone(), tile);
        if let Some(h) = lock(&self.heights).get(&key) {
            return Ok(h);
        }
        let data = self.tile(&source, tile)?;
        let encoding = if let Content::Heights(e) = source.content { e } else { Encoding::Terrarium };
        let heights = match data {
            Some(data) => Heights::read(&data, encoding).map_err(|_| Missing::Damaged)?,
            None => Heights { side: 2, meters: vec![0.0; 4] },
        };
        let heights = Arc::new(heights);
        lock(&self.heights).put(key, heights.clone(), heights.meters.len() * 4);
        Ok(heights)
    }

    /// The zoom of the vector tile that a drawn tile is made from.
    pub fn data_zoom(&self, zoom: u8) -> u8 {
        zoom.saturating_sub(1).min(self.deepest(&self.settings().map))
    }

    /// A tile for the screen. It always gives a picture, at the worst an empty one.
    pub fn picture(&self, tile: Tile, look: &Look) -> Drawn {
        let key = (tile, look.theme, look.side, look.hills, look.contours.map(|u| u == Units::Metric), look.kind);
        if let Some(png) = lock(&self.pictures).get(&key) {
            return Drawn { png, missing: None };
        }
        let (picture, missing) = self.render(tile, look);
        let png = Arc::new(picture.png());
        if missing.is_none() {
            lock(&self.pictures).put(key, png.clone(), png.len());
        }
        Drawn { png, missing }
    }

    /// A photo as it came from its source. An empty picture when there is none, because a web view
    /// draws a frame around one that is not there.
    pub(crate) fn photo(&self, tile: Tile) -> Drawn {
        let source = self.settings().photos.filter(|s| tile.z <= s.deepest);
        let (photo, missing) = match source.map(|s| self.tile(&s, tile)) {
            Some(Ok(photo)) => (photo, None),
            Some(Err(why)) => (None, Some(why)),
            None => (None, None),
        };
        let empty = || Picture { wide: 1, side: 1, pixels: vec![0; 4], opaque: false }.png();
        Drawn { png: Arc::new(photo.unwrap_or_else(empty)), missing }
    }

    /// The same without making a PNG of it and without keeping it.
    pub fn render(&self, tile: Tile, look: &Look) -> (Picture, Option<Missing>) {
        let mut missing = None;
        let from = tile.up_to(self.data_zoom(tile.z));
        let mut data = Vec::new();
        match self.features(from) {
            Ok(f) => data.push((from, f)),
            Err(why) => {
                missing = Some(why);
                // Something from farther out is better than an empty tile.
                let farther = (1..=5).filter_map(|up| Some(from.up_to(from.z.checked_sub(up)?)));
                data.extend(farther.filter_map(|t| Some((t, self.features_if(t, false).ok()?))).take(1));
            }
        }
        let relief = match self.settings().heights {
            Some(source) if (look.hills || look.contours.is_some()) && look.kind != Kind::Photo && tile.z >= 8 => {
                Relief::new(tile, self.deepest(&source), |t| {
                    self.heights(t).map_err(|why| missing = missing.take().or(Some(why))).ok()
                })
            }
            _ => None,
        };
        let data: Vec<(Tile, &Features)> = data.iter().map(|(t, f)| (*t, &**f)).collect();
        (draw(tile, &data, relief.as_ref(), look), missing)
    }

    /// The town, village or part of a town around a place, as far as the map names one.
    pub fn whereabouts(&self, pos: Pos) -> Option<String> {
        [12, 10, 8].into_iter().find_map(|z| {
            let t = Tile::at(pos, z.min(self.deepest(&self.settings().map)));
            let all = self.features(t).ok()?;
            let near = all.places.iter().filter_map(|p| {
                let reach = match p.spot {
                    Spot::City => 9000.0,
                    Spot::Town => 4000.0,
                    Spot::Village | Spot::Suburb => 2000.0,
                    Spot::Hamlet => 1000.0,
                    _ => return None,
                };
                let side = f64::from(SIDE);
                let far = t.pos(f64::from(p.at.0) / side, f64::from(p.at.1) / side).distance(pos) / reach;
                (far < 1.0).then_some((far, &p.name))
            });
            near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1.clone())
        })
    }

    /// The height of the ground, from the finest terrain tiles.
    pub fn height(&self, pos: Pos) -> Result<f64, Missing> {
        self.height_from(pos, u8::MAX)
    }

    /// The same from tiles of a zoom that is less fine, which is enough for a large area.
    pub(crate) fn height_from(&self, pos: Pos, zoom: u8) -> Result<f64, Missing> {
        let source = self.settings().heights.ok_or(Missing::Off)?;
        let mut why = Missing::Off;
        let found = height(pos, zoom.min(self.deepest(&source)), &mut |t| self.heights(t).map_err(|e| why = e).ok());
        found.ok_or(why)
    }
}

fn fill(url: &str, t: Tile) -> String {
    url.replace("{z}", &t.z.to_string()).replace("{x}", &t.x.to_string()).replace("{y}", &t.y.to_string())
}

/// Seconds since 1970.
pub(crate) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        mvt::{Geometry, Value, Writer},
        relief::made_up,
    };
    use std::sync::atomic::AtomicUsize;

    /// A server for tests. It has land with a road everywhere and sea west of the zero meridian.
    #[derive(Default)]
    pub struct Fake {
        pub log: Mutex<Vec<(String, Option<String>)>>,
        pub status: AtomicUsize,
        pub down: std::sync::atomic::AtomicBool,
        pub now: AtomicUsize,
        pub peak: AtomicUsize,
    }

    pub fn vector() -> Vec<u8> {
        let mut w = Writer::default();
        w.add("transportation", Geometry::Lines, &[("class", Value::Text("primary"))], &[vec![(0, 0), (4096, 4096)]]);
        w.finish()
    }

    impl Fetch for Fake {
        fn fetch(&self, ask: &Ask) -> Result<Answer, String> {
            let busy = self.now.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak.fetch_max(busy, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(2));
            self.now.fetch_sub(1, Ordering::SeqCst);
            lock(&self.log).push((ask.url.into(), ask.etag.map(Into::into)));
            if self.down.load(Ordering::SeqCst) {
                return Err("no route".into());
            }
            let status = self.status.load(Ordering::SeqCst) as u16;
            if status != 0 {
                return Ok(Answer { status, ..Answer::default() });
            }
            if ask.url.ends_with("/planet") {
                let body = br#"{"tiles":["https://tiles.openfreemap.org/planet/v1/{z}/{x}/{y}.pbf"]}"#.to_vec();
                return Ok(Answer { status: 200, body, ..Answer::default() });
            }
            if ask.etag.is_some() {
                return Ok(Answer { status: 304, ..Answer::default() });
            }
            if ask.url.ends_with(".jpg") {
                return Ok(Answer { status: 200, body: vec![0xff, 0xd8, 0xff], ..Answer::default() });
            }
            let n: Vec<u32> = ask.url.split(['/', '.']).filter_map(|p| p.parse().ok()).collect();
            let &[.., z, x, y] = &n[..] else { return Ok(Answer { status: 400, ..Answer::default() }) };
            let t = Tile { z: z as u8, x, y };
            let body = if ask.url.ends_with(".png") { made_up(t, 16, |p| p.lat * 10.0).write() } else { vector() };
            if x < (1 << z) / 2 {
                return Ok(Answer { status: 404, ..Answer::default() });
            }
            Ok(Answer { status: 200, body, etag: Some("\"1\"".into()), fresh_s: Some(300), ..Answer::default() })
        }
    }

    pub fn maps(online: bool) -> (Arc<Fake>, Maps) {
        let fake = Arc::new(Fake::default());
        let settings = Settings { online, ..Settings::default() };
        (fake.clone(), Maps::with(Cache::in_memory(1 << 24).unwrap(), settings, fake))
    }

    const LAND: Tile = Tile { z: 15, x: 17_000, y: 11_000 };

    #[test]
    fn asks_nobody_until_it_is_switched_on() {
        let (fake, m) = maps(false);
        let d = m.picture(LAND, &Look::default());
        assert_eq!(d.missing, Some(Missing::Off));
        assert!(d.png.starts_with(b"\x89PNG"));
        assert_eq!(m.height(Pos::new(47.0, 8.0)), Err(Missing::Off));
        assert!(lock(&fake.log).is_empty());
        assert_eq!(m.traffic().0, 0);
    }

    #[test]
    fn works_from_the_cache_later() {
        let (fake, m) = maps(true);
        let look = Look::default();
        let first = m.picture(LAND, &look);
        assert_eq!(first.missing, None);
        let asked = lock(&fake.log).len();
        // The description, the vector tile, and the terrain tile with some neighbours.
        assert!((3..=6).contains(&asked), "{asked}");
        assert_eq!(m.picture(LAND, &look).png, first.png);
        m.change(Settings { online: false, ..m.settings() }).unwrap();
        assert_eq!(m.picture(LAND, &look).png, first.png);
        assert_eq!(lock(&fake.log).len(), asked, "nothing was asked again");
        // The tile next to it, one zoom nearer, is drawn from the same data.
        assert_eq!(m.picture(LAND.children()[2], &Look { hills: false, contours: None, ..look }).missing, None);
        // A tile that is not here is drawn from farther out, when there is something.
        let lower = m.picture(Tile { z: 17, x: LAND.x * 4 + 40, y: LAND.y * 4 }, &look);
        assert_eq!(lower.missing, Some(Missing::Off));
    }

    #[test]
    fn the_sea_is_known_to_be_empty() {
        let (fake, m) = maps(true);
        let sea = Tile { z: 14, x: 100, y: 5000 };
        assert!(m.features(sea).unwrap().is_empty());
        let asked = lock(&fake.log).len();
        assert_eq!(m.tile(&m.settings().map, sea), Ok(None));
        assert_eq!(lock(&fake.log).len(), asked);
    }

    #[test]
    fn asks_politely() {
        let (fake, m) = maps(true);
        let map = m.settings().map;
        let tiles: Vec<Tile> = (0..40).map(|i| Tile { z: 14, x: 9000 + i % 20, y: 5000 }).collect();
        std::thread::scope(|s| {
            for t in &tiles {
                s.spawn(|| assert!(m.tile(&map, *t).unwrap().is_some()));
            }
        });
        // The description may be asked for by the first four; every tile is asked for once.
        let log = lock(&fake.log).clone();
        assert_eq!(log.iter().filter(|l| l.0.ends_with(".pbf")).count(), 20);
        assert!(fake.peak.load(Ordering::SeqCst) <= PARALLEL);
        assert!(log.iter().any(|l| l.0 == "https://tiles.openfreemap.org/planet/v1/14/9000/5000.pbf"));
    }

    #[test]
    fn old_copies_are_checked_and_still_used() {
        let (fake, m) = maps(true);
        let map = m.settings().map;
        let t = Tile { z: 14, x: 9000, y: 5000 };
        let data = m.tile(&map, t).unwrap();
        let make_old = || lock(&m.cache).refresh(&map.id, t, 1, 2).unwrap();
        make_old();
        assert_eq!(m.tile(&map, t).unwrap(), data);
        assert_eq!(lock(&fake.log).last().unwrap().1.as_deref(), Some("\"1\""));
        let asked = lock(&fake.log).len();
        assert_eq!(m.tile(&map, t).unwrap(), data, "fresh again");
        assert_eq!(lock(&fake.log).len(), asked);
        make_old();
        fake.down.store(true, Ordering::SeqCst);
        assert_eq!(m.tile(&map, t).unwrap(), data, "without network the old copy is good");
    }

    #[test]
    fn leaves_a_server_in_trouble_alone() {
        let (fake, m) = maps(true);
        let map = Source::versatiles();
        fake.status.store(503, Ordering::SeqCst);
        let t = |x: u32| Tile { z: 14, x: 9000 + x, y: 5000 };
        assert_eq!(m.tile(&map, t(0)), Err(Missing::Refused(503)));
        assert!(matches!(m.tile(&map, t(1)), Err(Missing::Waiting(1..=3))));
        assert_eq!(lock(&fake.log).len(), 1);
        fake.status.store(403, Ordering::SeqCst);
        lock(&m.trouble).clear();
        assert_eq!(m.tile(&map, t(2)), Err(Missing::Refused(403)));
        assert!(matches!(m.tile(&map, t(3)), Err(Missing::Waiting(590..))));
        lock(&m.trouble).clear();
        fake.down.store(true, Ordering::SeqCst);
        assert_eq!(m.tile(&map, t(4)), Err(Missing::NoNetwork));
        let asked = lock(&fake.log).len();
        assert_eq!(m.tile(&map, t(5)), Err(Missing::NoNetwork), "a lost connection is no busy server");
        assert_eq!(lock(&fake.log).len(), asked);
        fake.down.store(false, Ordering::SeqCst);
        fake.status.store(0, Ordering::SeqCst);
        m.try_now();
        assert!(m.tile(&map, t(5)).is_ok());
    }

    #[test]
    fn the_last_asked_comes_first() {
        let gate = Gate::default();
        let mut passes: Vec<_> = (0..PARALLEL).map(|_| gate.enter().unwrap()).collect();
        let order = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for i in 0..3 {
                let (gate, order) = (&gate, &order);
                s.spawn(move || {
                    let _pass = gate.enter();
                    lock(order).push(i);
                    std::thread::sleep(Duration::from_millis(20));
                });
                while lock(&gate.state).waiting.len() <= i {
                    std::thread::yield_now();
                }
            }
            // Only one place gets free, so they go one after the other.
            passes.pop();
        });
        assert_eq!(*lock(&order), [2, 1, 0]);
        drop(passes);
        // Those who wait for something old give up.
        let _passes: Vec<_> = (0..PARALLEL).map(|_| gate.enter().unwrap()).collect();
        std::thread::scope(|s| {
            let waiter = s.spawn(|| gate.enter().is_none());
            while lock(&gate.state).waiting.is_empty() {
                std::thread::yield_now();
            }
            gate.give_up();
            assert!(waiter.join().unwrap());
        });
    }

    #[test]
    fn gives_heights_and_credits() {
        let (_, m) = maps(true);
        let h = m.height(Pos::new(47.0, 8.0)).unwrap();
        assert!((h - 470.0).abs() < 0.5, "{h}");
        let texts: Vec<String> = m.credits().into_iter().map(|c| c.text).collect();
        assert!(texts.iter().any(|t| t.contains("OpenStreetMap")) && texts.iter().any(|t| t.contains("Terrain")));
    }
}
