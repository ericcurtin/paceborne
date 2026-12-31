// SPDX-License-Identifier: Apache-2.0
//! Stretches of a way on which times are compared: cut from one activity, found again in others,
//! and raced against live.

use paceborne_core::{
    geo::Pos,
    sport::Sport,
    track::{climb, Point},
};
use paceborne_map::tile::between;
use serde::{Deserialize, Serialize};

/// Metres between two places of a segment.
const STEP: f64 = 10.0;
/// A place counts as passed within this many metres. Satellites are off by 5 to 15 m, among
/// houses and trees by more.
const NEAR: f64 = 25.0;
const FAR: f64 = 60.0;
/// This part of the places may be farther off than `NEAR`.
const LOOSE: f64 = 0.15;
/// The ends have to be passed nearer than this.
const GATE: f64 = 30.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Segment {
    pub id: String,
    pub name: String,
    pub sport: Sport,
    /// Places at even steps, in the direction of travel.
    pub line: Vec<Pos>,
    pub meters: f64,
    pub up: Option<f64>,
    pub starred: bool,
    /// No times and no racing there.
    pub dangerous: bool,
    /// Seconds that the user wants to reach.
    pub goal_s: Option<f64>,
}

/// One pass over a segment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Effort {
    /// Milliseconds since the start of the activity.
    pub from: u32,
    pub to: u32,
    pub seconds: f64,
    /// Seconds from the start of the segment at each of its places.
    pub at: Vec<f32>,
    pub avg_heart: Option<f64>,
}

/// Why a track has no effort on a segment, for the user to see.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoMatch {
    /// It never comes near the start, or the end.
    Start,
    End,
    /// The start was passed the other way.
    Direction,
    /// It leaves the way after some metres, by some metres.
    Left {
        after: f64,
        by: f64,
    },
}

#[derive(Clone, Copy)]
struct Fix {
    pos: Pos,
    /// Seconds and metres since the start.
    t: f64,
    dist: f64,
    heart: Option<u8>,
}

fn fixes(points: &[Point]) -> Vec<Fix> {
    points
        .iter()
        .filter_map(|p| Some(Fix { pos: p.pos?, t: f64::from(p.t) / 1000.0, dist: p.dist, heart: p.heart }))
        .collect()
}

/// Places at even steps along a line.
fn even(line: &[Pos]) -> (Vec<Pos>, f64) {
    let mut dist = vec![0.0];
    for w in line.windows(2) {
        dist.push(dist[dist.len() - 1] + w[0].distance(w[1]));
    }
    let long = dist[dist.len() - 1];
    let count = (long / STEP).ceil().max(1.0) as usize;
    let mut i = 1;
    let mut out = Vec::with_capacity(count + 1);
    for n in 0..=count {
        let want = long * n as f64 / count as f64;
        while i + 1 < line.len() && dist[i] < want {
            i += 1;
        }
        let gap = dist[i] - dist[i - 1];
        out.push(between(
            line[i - 1],
            line[i],
            if gap > 0.0 { ((want - dist[i - 1]) / gap).clamp(0.0, 1.0) } else { 0.0 },
        ));
    }
    (out, long)
}

/// Takes the noise out of a track, so that a segment is not longer than its way.
fn calm(line: &[Pos]) -> Vec<Pos> {
    let r = 2;
    (0..line.len())
        .map(|i| {
            let r = r.min(i).min(line.len() - 1 - i);
            let part = &line[i - r..=i + r];
            let n = part.len() as f64;
            Pos::new(part.iter().map(|p| p.lat).sum::<f64>() / n, part.iter().map(|p| p.lon).sum::<f64>() / n)
        })
        .collect()
}

/// Shorter segments say little: the satellites are too unsure.
pub const SHORTEST: f64 = 100.0;

impl Segment {
    /// The stretch of an activity between two distances in metres. Nothing when it is too short.
    pub fn cut(id: &str, name: &str, sport: Sport, points: &[Point], from: f64, to: f64) -> Option<Segment> {
        let part: Vec<&Point> = points.iter().filter(|p| p.dist >= from && p.dist <= to && p.pos.is_some()).collect();
        let line: Vec<Pos> = part.iter().filter_map(|p| p.pos).collect();
        if line.len() < 5 {
            return None;
        }
        let (line, meters) = even(&calm(&line));
        if meters < SHORTEST {
            return None;
        }
        let up = climb(part.iter().filter_map(|p| p.alt.map(f64::from)), 3.0).map(|c| c.0);
        Some(Segment { id: id.into(), name: name.into(), sport, line, meters, up, ..Segment::default() })
    }

    /// From a line, such as one from a file or from the map.
    pub fn from_line(id: &str, name: &str, sport: Sport, line: &[Pos]) -> Option<Segment> {
        if line.len() < 2 {
            return None;
        }
        let (line, meters) = even(line);
        (meters >= SHORTEST).then(|| Segment {
            id: id.into(),
            name: name.into(),
            sport,
            line,
            meters,
            ..Segment::default()
        })
    }

    /// A pass at the same speed all the way, for a time of which only the end is known.
    pub fn steady(&self, seconds: f64) -> Effort {
        let last = self.line.len().saturating_sub(1).max(1) as f64;
        let at = (0..self.line.len()).map(|i| (seconds * i as f64 / last) as f32).collect();
        Effort { seconds, at, ..Effort::default() }
    }

    /// All passes in the direction of the segment, in order.
    pub fn efforts(&self, points: &[Point]) -> Vec<Effort> {
        self.find(points).unwrap_or_default()
    }

    /// The passes, or the reason why there is none.
    pub fn find(&self, points: &[Point]) -> Result<Vec<Effort>, NoMatch> {
        let track = fixes(points);
        let mut out = Vec::new();
        let mut why = NoMatch::Start;
        if self.line.len() < 2 || track.len() < 2 {
            return Err(why);
        }
        let mut i = 0;
        while let Some(start) = pass(&track, i, self.line[0]) {
            match self.follow(&track, start) {
                Ok((effort, end)) => {
                    out.push(effort);
                    i = end;
                }
                Err(no) => {
                    // The reason that comes nearest to a match is the most useful one.
                    let far = |n: &NoMatch| match n {
                        NoMatch::Start => 0.0,
                        NoMatch::Direction => 1.0,
                        NoMatch::Left { after, .. } => 2.0 + after,
                        NoMatch::End => 1e9,
                    };
                    if far(&no) >= far(&why) {
                        why = no;
                    }
                    i = start.0 + 1;
                    // Beyond this pass of the start.
                    while i < track.len() && track[i].pos.distance(self.line[0]) < GATE {
                        i += 1;
                    }
                }
            }
        }
        if out.is_empty() {
            Err(why)
        } else {
            Ok(out)
        }
    }

    /// Goes along the segment and the track together. Returns the pass and where the track is then.
    fn follow(&self, track: &[Fix], start: (usize, f64)) -> Result<(Effort, usize), NoMatch> {
        let step = self.meters / (self.line.len() - 1) as f64;
        let (mut i, mut part) = start;
        let begin = value(track, i, part, |f| f.t);
        let begun = value(track, i, part, |f| f.dist);
        // The direction over the first 30 m of both.
        let ahead = (30.0 / step).ceil().min((self.line.len() - 1) as f64) as usize;
        let after = track[i..].iter().find(|f| f.dist - begun >= 30.0 || f.pos.distance(self.line[0]) > 40.0);
        if let Some(f) = after {
            let here = between(track[i].pos, track[(i + 1).min(track.len() - 1)].pos, part);
            if here.distance(f.pos) > 5.0 {
                let turn =
                    (here.bearing(f.pos) - self.line[0].bearing(self.line[ahead]) + 540.0).rem_euclid(360.0) - 180.0;
                if turn.abs() > 100.0 {
                    return Err(NoMatch::Direction);
                }
            }
        }
        let mut at = vec![0f32];
        let mut loose = 0.0;
        for (n, &want) in self.line.iter().enumerate().skip(1) {
            let last = n + 1 == self.line.len();
            // The nearest place on the track within what fits to the way so far.
            let most = begun + step * n as f64 * 1.35 + 80.0;
            let mut best: Option<(f64, usize, f64)> = None;
            let mut k = i;
            while k + 1 < track.len() && track[k].dist <= most {
                let (off, t) = beside(want, track[k].pos, track[k + 1].pos);
                let t = if k == i { t.max(part) } else { t };
                let off = if k == i { between(track[k].pos, track[k + 1].pos, t).distance(want) } else { off };
                if best.is_none_or(|b| off < b.0) {
                    best = Some((off, k, t));
                } else if best.is_some_and(|b| b.0 < NEAR && off > b.0 + 40.0) {
                    // It came near and went away again; a later pass belongs to the next lap.
                    break;
                }
                k += 1;
            }
            let Some((off, k, t)) = best else { return Err(NoMatch::End) };
            if off > if last { GATE } else { FAR } {
                return Err(if last { NoMatch::End } else { NoMatch::Left { after: step * n as f64, by: off } });
            }
            if off > NEAR {
                loose += 1.0;
            }
            (i, part) = (k, t);
            at.push((value(track, i, part, |f| f.t) - begin) as f32);
            if loose > (self.line.len() as f64 * LOOSE).max(3.0) {
                return Err(NoMatch::Left { after: step * n as f64, by: off });
            }
        }
        let seconds = f64::from(at[at.len() - 1]);
        let long = value(track, i, part, |f| f.dist) - begun;
        if seconds <= 0.0 || long < self.meters * 0.8 || long > self.meters * 1.3 + 40.0 {
            return Err(NoMatch::End);
        }
        let hearts: Vec<f64> = track[start.0..=i].iter().filter_map(|f| f.heart.map(f64::from)).collect();
        let effort = Effort {
            from: (begin * 1000.0) as u32,
            to: ((begin + seconds) * 1000.0) as u32,
            seconds,
            at,
            avg_heart: (!hearts.is_empty()).then(|| hearts.iter().sum::<f64>() / hearts.len() as f64),
        };
        Ok((effort, i.max(start.0 + 1)))
    }
}

fn value(track: &[Fix], i: usize, part: f64, get: impl Fn(&Fix) -> f64) -> f64 {
    let (a, b) = (get(&track[i]), get(&track[(i + 1).min(track.len() - 1)]));
    a + (b - a) * part
}

/// Metres of `p` beside the line, and at which part of it.
fn beside(p: Pos, a: Pos, b: Pos) -> (f64, f64) {
    let (end, at) = (b.flat(a), p.flat(a));
    let long = end.0 * end.0 + end.1 * end.1;
    let t = if long > 0.0 { ((at.0 * end.0 + at.1 * end.1) / long).clamp(0.0, 1.0) } else { 0.0 };
    ((at.0 - end.0 * t).hypot(at.1 - end.1 * t), t)
}

/// The next time that the track passes a place: the nearest point while it is within the gate.
fn pass(track: &[Fix], from: usize, place: Pos) -> Option<(usize, f64)> {
    let mut best: Option<(f64, usize, f64)> = None;
    for i in from..track.len().saturating_sub(1) {
        // A jump is no way that was run.
        if track[i].pos.distance(track[i + 1].pos) > 200.0 {
            continue;
        }
        let (off, t) = beside(place, track[i].pos, track[i + 1].pos);
        if off <= GATE {
            if best.is_none_or(|b| off < b.0) {
                best = Some((off, i, t));
            }
        } else if best.is_some() {
            break;
        }
    }
    best.map(|b| (b.1, b.2))
}

/// The best one first.
pub fn ranked(mut efforts: Vec<Effort>) -> Vec<Effort> {
    efforts.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    efforts
}

/// What happens on a segment while running.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Live {
    /// It begins in some metres.
    Near {
        meters: f64,
    },
    Started,
    On {
        done: f64,
        left: f64,
        seconds: f64,
        /// Seconds ahead of the best time at this place, below 0 behind it. Nothing without one.
        ahead: Option<f64>,
    },
    /// The time, and whether it is a new best one.
    Finished {
        seconds: f64,
        best: bool,
    },
    Left,
}

/// Compares the present run with the best effort, place by place.
#[derive(Clone, Debug)]
pub struct Racer {
    segment: Segment,
    best: Option<Effort>,
    last: Option<(f64, Pos)>,
    /// Seconds at the start and the place reached, in steps with parts.
    on: Option<(f64, f64)>,
    told: bool,
    lost: u32,
}

impl Racer {
    pub fn new(segment: Segment, best: Option<Effort>) -> Racer {
        let best = best.filter(|b| b.at.len() == segment.line.len());
        Racer { segment, best, last: None, on: None, told: false, lost: 0 }
    }

    pub fn segment(&self) -> &Segment {
        &self.segment
    }

    /// One position with its time in seconds.
    pub fn update(&mut self, t: f64, pos: Pos) -> Option<Live> {
        let line = &self.segment.line;
        if line.len() < 2 || self.segment.dangerous {
            return None;
        }
        let (before, was) = self.last.replace((t, pos))?;
        let step = self.segment.meters / (line.len() - 1) as f64;
        let Some((start, place)) = self.on else {
            let (off, part) = beside(line[0], was, pos);
            let ahead = line[(30.0 / step).ceil().min((line.len() - 1) as f64) as usize];
            let turn = (was.bearing(pos) - line[0].bearing(ahead) + 540.0).rem_euclid(360.0) - 180.0;
            // The start is passed when the nearest place lies behind.
            if off <= GATE && part < 1.0 && turn.abs() < 75.0 && was.distance(pos) > 0.3 {
                self.on = Some((before + (t - before) * part, 0.0));
                (self.told, self.lost) = (false, 0);
                return Some(Live::Started);
            }
            let far = pos.distance(line[0]);
            if far < 200.0 && !self.told && far < was.distance(line[0]) {
                self.told = true;
                return Some(Live::Near { meters: far });
            }
            if far > 400.0 {
                self.told = false;
            }
            return None;
        };
        // The nearest place from the last one on, not farther than anybody can have come.
        let reach = place + ((t - before) * 25.0 + 40.0) / step;
        let mut best: Option<(f64, f64)> = None;
        for k in place.floor() as usize..line.len() - 1 {
            if k as f64 > reach {
                break;
            }
            let (off, part) = beside(pos, line[k], line[k + 1]);
            let at = (k as f64 + part).max(place);
            if best.is_none_or(|b| off < b.0) {
                best = Some((off, at));
            }
        }
        let (off, at) = best?;
        if off > FAR {
            self.lost += 1;
            if self.lost >= 5 {
                self.on = None;
                return Some(Live::Left);
            }
            return None;
        }
        self.lost = 0;
        self.on = Some((start, at));
        let end = (line.len() - 1) as f64;
        if at >= end - 1e-6 {
            // Between the last two positions, at the place next to the end.
            let (_, part) = beside(line[line.len() - 1], was, pos);
            let seconds = before + (t - before) * part - start;
            self.on = None;
            let best = self.best.as_ref().is_none_or(|b| seconds < b.seconds);
            return Some(Live::Finished { seconds, best });
        }
        let ahead = self.best.as_ref().map(|b| {
            let k = at as usize;
            let then = f64::from(b.at[k]) + f64::from(b.at[(k + 1).min(b.at.len() - 1)] - b.at[k]) * at.fract();
            then - (t - start)
        });
        Some(Live::On { done: at * step, left: (end - at) * step, seconds: t - start, ahead })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Pos = Pos { lat: -48.9, lon: -12.3 };

    /// A track through corners at a speed, with noise like that of satellites.
    fn track(corners: &[Pos], speed: f64, seed: u32, noise: f64) -> Vec<Point> {
        let mut out: Vec<Point> = Vec::new();
        let mut dist = 0.0;
        let (mut x, mut y) = (0.0f64, 0.0f64);
        let mut s = seed;
        let mut chance = || {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(s >> 8) / f64::from(1u32 << 24) * 2.0 - 1.0
        };
        for w in corners.windows(2) {
            let long = w[0].distance(w[1]);
            let mut d = 0.0;
            while d < long {
                // The error wanders and does not jump.
                (x, y) = (x * 0.9 + chance() * noise * 0.6, y * 0.9 + chance() * noise * 0.6);
                let p = between(w[0], w[1], d / long).moved(0.0, y).moved(90.0, x);
                out.push(Point {
                    t: out.len() as u32 * 1000,
                    pos: Some(p),
                    dist,
                    heart: Some(150),
                    moving: true,
                    ..Point::default()
                });
                d += speed;
                dist += speed;
            }
        }
        out
    }

    /// A loop of 1600 m.
    fn block() -> [Pos; 5] {
        let b = HOME.moved(0.0, 500.0);
        let c = b.moved(90.0, 300.0);
        [HOME, b, c, c.moved(180.0, 500.0), HOME]
    }

    fn segment() -> Segment {
        // The way up and along the top.
        Segment::cut("s", "Top", Sport::Run, &track(&block(), 3.0, 1, 0.0), 100.0, 700.0).unwrap()
    }

    #[test]
    fn cuts_a_segment() {
        let s = segment();
        assert!((s.meters - 600.0).abs() < 10.0, "{}", s.meters);
        assert_eq!(s.line.len(), 61);
        assert!(Segment::cut("s", "", Sport::Run, &track(&block(), 3.0, 1, 0.0), 100.0, 150.0).is_none());
    }

    #[test]
    fn finds_every_lap_in_a_noisy_track() {
        let s = segment();
        for seed in 1..12 {
            for speed in [2.5, 4.0] {
                let laps: Vec<Pos> = [&block()[..], &block()[1..], &block()[1..]].concat();
                let efforts = s.efforts(&track(&laps, speed, seed, 5.0));
                assert_eq!(efforts.len(), 3, "seed {seed}");
                for e in &efforts {
                    assert!((e.seconds - s.meters / speed).abs() < 15.0, "{} {}", e.seconds, s.meters / speed);
                    assert!(e.at.windows(2).all(|w| w[0] <= w[1]));
                    assert_eq!(e.avg_heart, Some(150.0));
                }
            }
        }
    }

    #[test]
    fn says_why_a_track_does_not_count() {
        let s = segment();
        let mut back = block();
        back.reverse();
        assert_eq!(s.find(&track(&back, 3.0, 5, 5.0)), Err(NoMatch::Direction));
        // Straight on at the corner.
        let on = [HOME, HOME.moved(0.0, 1500.0)];
        let why = s.find(&track(&on, 3.0, 5, 5.0));
        assert!(matches!(why, Err(NoMatch::Left { after, .. }) if (420.0..560.0).contains(&after)), "{why:?}");
        // Home before the end.
        let short = [HOME, HOME.moved(0.0, 500.0), HOME.moved(0.0, 500.0).moved(90.0, 80.0)];
        assert!(s.find(&track(&short, 3.0, 5, 5.0)).is_err());
        let far = HOME.moved(270.0, 3000.0);
        assert_eq!(s.find(&track(&[far, far.moved(0.0, 900.0)], 3.0, 5, 5.0)), Err(NoMatch::Start));
        assert_eq!(s.find(&[]), Err(NoMatch::Start));
    }

    #[test]
    fn races_the_best_time() {
        let s = segment();
        let best = ranked([3.0, 4.0, 3.5].iter().flat_map(|v| s.efforts(&track(&block(), *v, 3, 0.0))).collect());
        assert!((best[0].seconds - 150.0).abs() < 4.0);
        let mut racer = Racer::new(s.clone(), Some(best[0].clone()));
        // Slower than the best time: 600 m at 3 m/s take 200 s.
        let mut news = Vec::new();
        for p in track(&block(), 3.0, 8, 4.0) {
            news.extend(racer.update(f64::from(p.t) / 1000.0, p.pos.unwrap()));
        }
        assert!(matches!(news[0], Live::Near { .. }));
        assert_eq!(news[1], Live::Started);
        let end = news.iter().find(|n| matches!(n, Live::Finished { .. }));
        let Some(&Live::Finished { seconds, best }) = end else { panic!("{:?}", news.last()) };
        assert!((seconds - 200.0).abs() < 8.0 && !best, "{seconds}");
        let half: Vec<f64> = news
            .iter()
            .filter_map(|n| match n {
                Live::On { done, ahead, .. } if (290.0..310.0).contains(done) => *ahead,
                _ => None,
            })
            .collect();
        assert!(!half.is_empty() && half.iter().all(|a| (a + 25.0).abs() < 7.0), "{half:?}");
        // Without a best time it still counts, and leaving the way ends it.
        let mut racer = Racer::new(s, None);
        let news: Vec<Live> = track(&[HOME, HOME.moved(0.0, 1500.0)], 3.0, 8, 4.0)
            .iter()
            .filter_map(|p| racer.update(f64::from(p.t) / 1000.0, p.pos?))
            .collect();
        assert_eq!(news.iter().filter(|n| **n == Live::Left).count(), 1);
        assert!(news.iter().all(|n| !matches!(n, Live::Finished { .. } | Live::On { ahead: Some(_), .. })));
    }
}
