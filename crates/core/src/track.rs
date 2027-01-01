// SPDX-License-Identifier: Apache-2.0
//! A recorded activity: its points, laps and totals.

use crate::{geo::Pos, sport::Sport};
use paceborne_words::{chosen, say, Lang};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// Milliseconds since the start.
    pub t: u32,
    pub pos: Option<Pos>,
    /// Metres above the sea.
    pub alt: Option<f32>,
    /// Metres in motion since the start.
    pub dist: f64,
    /// Metres per second.
    pub speed: Option<f32>,
    /// Beats per minute.
    pub heart: Option<u8>,
    /// Steps or turns per minute.
    pub cadence: Option<u8>,
    /// Watts.
    pub power: Option<u16>,
    /// False while paused.
    pub moving: bool,
}

/// The usual step between two points of a recording, in milliseconds and in metres.
fn usual(points: &[Point]) -> (u32, f64) {
    let placed: Vec<(u32, Pos)> = points.iter().filter_map(|p| Some((p.t, p.pos?))).collect();
    let mut times: Vec<u32> = placed.windows(2).map(|w| w[1].0.saturating_sub(w[0].0)).collect();
    let mut steps: Vec<f64> = placed.windows(2).map(|w| w[0].1.distance(w[1].1)).collect();
    times.sort_unstable();
    steps.sort_by(f64::total_cmp);
    let middle = times.len() / 2;
    (times.get(middle).copied().unwrap_or(0), steps.get(middle).copied().unwrap_or(0.0))
}

/// The places of a recording, with nothing between two when the position was lost: nobody knows the
/// way there.
pub fn way(points: &[Point]) -> Vec<Option<Pos>> {
    let (ms, meters) = usual(points);
    unbroken(points, ms, meters)
}

/// The same for a part of a recording with a point for each second.
pub fn way_live(points: &[Point]) -> Vec<Option<Pos>> {
    unbroken(points, 1000, 0.0)
}

fn unbroken(points: &[Point], ms: u32, meters: f64) -> Vec<Option<Pos>> {
    let (long, far) = (ms.saturating_mul(20).max(30_000), (meters * 20.0).max(250.0));
    let mut out = Vec::with_capacity(points.len());
    let mut last: Option<(Pos, u32)> = None;
    for p in points {
        let Some(pos) = p.pos else { continue };
        if let Some((l, t)) = last {
            let step = l.distance(pos);
            if step > far || step > 150.0 && p.t.saturating_sub(t) > long {
                out.push(None);
            }
        }
        out.push(Some(pos));
        last = Some((pos, p.t));
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lap {
    /// Milliseconds since the start.
    pub from: u32,
    pub to: u32,
    pub moving_s: f64,
    pub meters: f64,
    pub ascent: f64,
    pub avg_heart: Option<f32>,
    pub avg_power: Option<f32>,
    /// Pressed by the runner, or by itself after a distance.
    pub by_hand: bool,
    /// Such as "Hard 3 of 8" in a workout.
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    pub meters: f64,
    pub moving_s: f64,
    pub elapsed_s: f64,
    pub ascent: Option<f64>,
    pub descent: Option<f64>,
    pub avg_speed: Option<f64>,
    pub max_speed: Option<f64>,
    pub avg_heart: Option<f64>,
    pub max_heart: Option<f64>,
    pub avg_cadence: Option<f64>,
    pub avg_power: Option<f64>,
    pub max_power: Option<f64>,
    pub steps: Option<u32>,
    /// An estimate, see `splits::calories`.
    pub kcal: Option<f64>,
}

impl Summary {
    /// With the average speed, where a source gave only the way and the time.
    pub fn whole(mut self) -> Summary {
        if self.avg_speed.is_none() && self.meters >= 50.0 && self.moving_s > 0.0 {
            self.avg_speed = Some(self.meters / self.moving_s);
        }
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Activity {
    pub id: String,
    pub sport: Sport,
    pub name: String,
    pub note: String,
    /// Milliseconds since 1970.
    pub start_ms: i64,
    /// Minutes east of UTC where it was recorded.
    pub offset_min: i32,
    /// `paceborne`, `file`, `health-connect` and so on.
    pub source: String,
    /// The app or device named by the source.
    pub origin: String,
    pub gear: Option<String>,
    /// How hard it felt, 1 to 10.
    pub felt: Option<u8>,
    pub commute: bool,
    pub race: bool,
    pub hidden: bool,
    pub summary: Summary,
    pub laps: Vec<Lap>,
    /// Kept as it is: what the story, a workout or an import adds.
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Activity {
    pub fn end_ms(&self) -> i64 {
        self.start_ms + (self.summary.elapsed_s * 1000.0) as i64
    }

    /// The name, or one made from the hour and the sport.
    pub fn title(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        let hour = (self.start_ms / 60_000 + i64::from(self.offset_min)).rem_euclid(1440) / 60;
        let what = match self.sport {
            Sport::Wheelchair => "wheelchair outing".to_string(),
            sport if chosen() != Lang::English => sport.name().to_string(),
            Sport::Handcycle | Sport::Velomobile => format!("{} ride", self.sport.name().to_lowercase()),
            sport => sport.name().to_lowercase(),
        };
        match hour {
            4..=11 => say!("Morning {what}"),
            12..=13 => say!("Midday {what}"),
            14..=17 => say!("Afternoon {what}"),
            18..=21 => say!("Evening {what}"),
            _ => say!("Night {what}"),
        }
    }
}

/// Totals from the points alone.
pub fn summarize(points: &[Point]) -> Summary {
    let mut s = Summary::default();
    let Some(last) = points.last() else { return s };
    s.meters = last.dist;
    s.elapsed_s = f64::from(last.t) / 1000.0;
    let mut heart = Mean::default();
    let mut cadence = Mean::default();
    let mut power = Mean::default();
    for pair in points.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let dt = f64::from(b.t.saturating_sub(a.t)) / 1000.0;
        if !b.moving {
            continue;
        }
        // Without points there is no way to know what happened, so a long gap counts as a pause.
        if dt <= 60.0 || b.dist - a.dist > 1.0 {
            s.moving_s += dt;
        }
        let dt = dt.min(10.0);
        heart.add(b.heart.map(f64::from), dt);
        cadence.add(b.cadence.filter(|c| *c > 0).map(f64::from), dt);
        power.add(b.power.map(f64::from), dt);
    }
    (s.avg_heart, s.max_heart) = (heart.mean(), heart.max());
    (s.avg_power, s.max_power) = (power.mean(), power.max());
    s.avg_cadence = cadence.mean();
    s.avg_speed = (s.moving_s > 0.0 && s.meters > 0.0).then_some(s.meters / s.moving_s);
    s.max_speed = top_speed(points);
    if let Some((up, down)) = climb(points.iter().filter_map(|p| p.alt.map(f64::from)), 3.0) {
        (s.ascent, s.descent) = (Some(up), Some(down));
    }
    s
}

/// The best speed over about ten seconds, so that one wrong position is no record.
fn top_speed(points: &[Point]) -> Option<f64> {
    let mut best: f64 = 0.0;
    let mut from = 0;
    for to in 0..points.len() {
        while points[to].t.saturating_sub(points[from].t) > 12_000 {
            from += 1;
        }
        let dt = f64::from(points[to].t - points[from].t) / 1000.0;
        if dt >= 8.0 {
            best = best.max((points[to].dist - points[from].dist) / dt);
        }
    }
    (best > 0.0).then_some(best)
}

#[derive(Clone, Copy, Debug, Default)]
struct Mean {
    sum: f64,
    weight: f64,
    max: f64,
}

impl Mean {
    fn add(&mut self, value: Option<f64>, weight: f64) {
        if let Some(v) = value {
            self.sum += v * weight;
            self.weight += weight;
            self.max = self.max.max(v);
        }
    }

    fn mean(self) -> Option<f64> {
        (self.weight > 0.0).then_some(self.sum / self.weight)
    }

    fn max(self) -> Option<f64> {
        (self.weight > 0.0).then_some(self.max)
    }
}

/// Metres up and down. Turns smaller than `step` are taken for noise.
pub fn climb(heights: impl Iterator<Item = f64>, step: f64) -> Option<(f64, f64)> {
    let (mut up, mut down, mut anchor) = (0.0, 0.0, None::<f64>);
    for h in heights {
        let base = *anchor.get_or_insert(h);
        if h - base >= step {
            up += h - base;
            anchor = Some(h);
        } else if base - h >= step {
            down += base - h;
            anchor = Some(h);
        }
    }
    anchor.map(|_| (up, down))
}

const VERSION: u8 = 1;

fn put(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn get(data: &mut &[u8]) -> Option<u64> {
    let mut v = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        v |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(v);
        }
    }
    None
}

fn fold(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

fn unfold(v: u64) -> i64 {
    (v >> 1) as i64 ^ -((v & 1) as i64)
}

/// Points as differences in few bytes, about twelve for each. Positions keep seven decimals.
pub fn pack(points: &[Point]) -> Vec<u8> {
    let mut out = vec![VERSION];
    put(&mut out, points.len() as u64);
    let mut last = [0i64; 8];
    for p in points {
        let values = [
            Some(i64::from(p.t)),
            Some((p.dist * 100.0).round() as i64),
            p.pos.map(|p| (p.lat * 1e7).round() as i64),
            p.pos.map(|p| (p.lon * 1e7).round() as i64),
            p.alt.map(|a| (f64::from(a) * 10.0).round() as i64),
            p.speed.map(|s| (f64::from(s) * 100.0).round() as i64),
            p.heart.map(i64::from),
            p.cadence.map(i64::from),
        ];
        let mut flags = u16::from(p.moving) << 9 | u16::from(p.power.is_some()) << 8;
        for (i, v) in values.iter().enumerate() {
            flags |= u16::from(v.is_some()) << i;
        }
        put(&mut out, u64::from(flags));
        for (value, last) in values.iter().zip(&mut last) {
            if let Some(v) = value {
                put(&mut out, fold(v - *last));
                *last = *v;
            }
        }
        if let Some(power) = p.power {
            put(&mut out, u64::from(power));
        }
    }
    out
}

/// `None` when the bytes are damaged or from a newer version.
pub fn unpack(mut data: &[u8]) -> Option<Vec<Point>> {
    let data = &mut data;
    if get(data)? != u64::from(VERSION) {
        return None;
    }
    let count = get(data)? as usize;
    let mut out = Vec::with_capacity(count.min(1 << 20));
    let mut last = [0i64; 8];
    for _ in 0..count {
        let flags = get(data)?;
        let mut v = [None; 8];
        for i in 0..8 {
            if flags & 1 << i != 0 {
                last[i] = last[i].checked_add(unfold(get(data)?))?;
                v[i] = Some(last[i]);
            }
        }
        let power = if flags & 1 << 8 != 0 { Some(get(data)? as u16) } else { None };
        out.push(Point {
            t: v[0]? as u32,
            dist: v[1]? as f64 / 100.0,
            pos: v[2].zip(v[3]).map(|(lat, lon)| Pos::new(lat as f64 / 1e7, lon as f64 / 1e7)),
            alt: v[4].map(|a| (a as f64 / 10.0) as f32),
            speed: v[5].map(|s| (s as f64 / 100.0) as f32),
            heart: v[6].map(|h| h as u8),
            cadence: v[7].map(|c| c as u8),
            power,
            moving: flags & 1 << 9 != 0,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points() -> Vec<Point> {
        let start = Pos::new(-33.0, 151.0);
        (0..600u32)
            .map(|i| Point {
                t: i * 1000,
                pos: (i % 50 != 3).then(|| start.moved(45.0, f64::from(i) * 3.0)),
                alt: Some(10.0 + (i as f32 / 40.0).sin() * 20.0),
                dist: f64::from(i) * 3.0,
                speed: Some(3.0),
                heart: (i > 5).then_some(140),
                cadence: Some(85),
                power: (i % 2 == 0).then_some(250),
                moving: i < 500,
            })
            .collect()
    }

    #[test]
    fn a_way_is_torn_where_the_position_was_lost() {
        let at =
            |s: u32, m: f64| Point { t: s * 1000, pos: Some(Pos::new(46.0, 7.0).moved(90.0, m)), ..Point::default() };
        let gaps = |w: Vec<Option<Pos>>| w.iter().filter(|p| p.is_none()).count();
        // A tunnel of a minute.
        let run = [at(0, 0.0), at(1, 3.0), at(2, 6.0), at(62, 186.0), at(63, 189.0)];
        assert_eq!((gaps(way(&run)), gaps(way_live(&run))), (1, 1));
        // A pause on the spot.
        assert_eq!(gaps(way(&[at(0, 0.0), at(1, 3.0), at(300, 9.0), at(301, 12.0)])), 0);
        // A file with a point for each minute.
        let sparse: Vec<Point> = (0..9).map(|i| at(i * 60, f64::from(i) * 180.0)).collect();
        assert_eq!(gaps(way(&sparse)), 0);
    }

    #[test]
    fn packs_without_loss() {
        let points = points();
        let bytes = pack(&points);
        assert!(bytes.len() < points.len() * 16, "{}", bytes.len());
        let back = unpack(&bytes).unwrap();
        assert_eq!(back.len(), points.len());
        for (a, b) in points.iter().zip(&back) {
            assert_eq!((a.t, a.dist, a.speed, a.heart, a.cadence, a.power, a.moving), {
                (b.t, b.dist, b.speed, b.heart, b.cadence, b.power, b.moving)
            });
            assert_eq!(a.pos.is_some(), b.pos.is_some());
            if let (Some(a), Some(b)) = (a.pos, b.pos) {
                assert!(a.distance(b) < 0.02);
            }
        }
        assert_eq!(unpack(&bytes[..bytes.len() - 1]), None);
        assert_eq!(unpack(&[]), None);
        assert_eq!(unpack(&[9, 0]), None);
    }

    #[test]
    fn sums_up() {
        let s = summarize(&points());
        assert_eq!(s.elapsed_s, 599.0);
        assert_eq!(s.moving_s, 499.0);
        assert_eq!(s.avg_heart, Some(140.0));
        assert_eq!(s.max_speed, Some(3.0));
        // Two waves of 40 m, and a part of the third.
        let up = s.ascent.unwrap();
        assert!((70.0..125.0).contains(&up), "{up}");
        assert_eq!(summarize(&[]), Summary::default());
    }

    #[test]
    fn small_turns_are_no_climb() {
        let noise = (0..1000).map(|i| f64::from(i % 3));
        assert_eq!(climb(noise, 3.0), Some((0.0, 0.0)));
        assert_eq!(climb((0..=100).map(f64::from), 3.0).unwrap().0, 99.0);
        assert_eq!(climb(std::iter::empty(), 3.0), None);
    }

    #[test]
    fn names_an_activity_after_the_local_hour() {
        let a = Activity { start_ms: 6 * 3_600_000, offset_min: 120, sport: Sport::Run, ..Activity::default() };
        assert_eq!(a.title(), "Morning run");
        assert_eq!(Activity { offset_min: 14 * 60, ..a }.title(), "Evening run");
    }
}
