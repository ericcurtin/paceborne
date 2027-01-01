// SPDX-License-Identifier: Apache-2.0
//! Finds the fast parts of an interval session that was recorded without laps.

use crate::{grade, line, median, step_s};
use paceborne_core::{
    sport::Sport,
    track::Point,
    units::{clock, count, Units},
};
use paceborne_words::say;

/// One fast part.
#[derive(Clone, Debug, PartialEq)]
pub struct Repeat {
    /// Seconds from the start of the recording to the start of the part.
    pub from: f64,
    pub seconds: f64,
    pub meters: f64,
    pub heart: Option<f64>,
    pub watts: Option<f64>,
    /// Seconds until the next part.
    pub rest: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Repeats {
    pub parts: Vec<Repeat>,
    /// Alike in distance, or else in time.
    by_way: bool,
    by_power: bool,
}

/// Seconds over which speed and power are averaged.
const WINDOW: usize = 10;
const WINDOW_POWER: usize = 20;
/// The fast parts are at least this much faster or stronger than the rest.
const RATIO: f64 = 1.15;
const RATIO_POWER: f64 = 1.25;
/// The share of the whole spread that lies between the two levels. An even session has about 0.64.
const APART: f64 = 0.75;
/// Shorter dips belong to the part, and shorter bursts are none.
const DIP: usize = 8;
const BURST: usize = 15;
/// How far a part may be from the middle one.
const LIKE: f64 = 0.12;
/// Counts against parts of 700 m or of three and a half minutes, which hardly anybody runs.
const UNUSUAL: f64 = 0.05;
/// Somebody who runs moves at least this fast, in metres per second.
const STILL: f64 = 0.5;
const LONGEST: usize = 12 * 3600;
const MILE: f64 = 1609.344;

const WAYS: [f64; 13] =
    [100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 800.0, 1000.0, 1200.0, 1600.0, 2000.0, 3000.0, 5000.0];

/// `None` unless at least three parts stand out and most of them are alike.
pub fn repeats(sport: Sport, points: &[Point]) -> Option<Repeats> {
    let by_power = sport.is_ride();
    let powered = points.iter().filter(|p| p.power.is_some()).count();
    if !(sport.is_run() || by_power && powered * 10 >= points.len() * 8) || points.len() < 60 {
        return None;
    }
    let flat = if by_power { None } else { grade::adjust(sport, points) };
    let gain = |i: usize| match &flat {
        _ if by_power => f64::from(points[i].power.unwrap_or(0)) * step_s(&points[i - 1], &points[i]),
        Some(f) => f.dist[i] - f.dist[i - 1],
        None => (points[i].dist - points[i - 1].dist).max(0.0),
    };
    let sums = by_second(points, gain)?;
    let half = if by_power { WINDOW_POWER } else { WINDOW } / 2;
    let level: Vec<f64> = (0..sums.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half).min(sums.len() - 1));
            (sums[b] - sums[a]) / (b - a) as f64
        })
        .collect();
    let (least, ratio) = if by_power { (1.0, RATIO_POWER) } else { (STILL, RATIO) };
    let border = border(level.iter().copied().filter(|v| *v >= least).collect(), ratio)?;
    let mut all: Vec<Repeat> =
        stretches(&level, border).into_iter().filter_map(|(a, b)| measure(points, a, b)).collect();
    let found = all.len();
    let near = |v: f64, middle: f64| (v / middle - 1.0).abs() <= LIKE;
    let (way, time) = (median(ways(&all))?, median(times(&all))?);
    all.retain(|p| near(p.seconds, time) || !by_power && near(p.meters, way));
    if all.len() < 3 || all.len() * 4 < found * 3 {
        return None;
    }
    for i in 1..all.len() {
        all[i - 1].rest = Some((all[i].from - all[i - 1].from - all[i - 1].seconds).max(0.0));
    }
    // Alike in what varies less and lies closer to a number that people choose.
    let odd = |values: Vec<f64>, round: fn(f64) -> f64, chosen: fn(f64) -> bool| {
        let middle = median(values.clone()).unwrap_or(1.0);
        let near = round(middle);
        spread(&values) + (near / middle - 1.0).abs() + if chosen(near) { 0.0 } else { UNUSUAL }
    };
    let way = odd(ways(&all), round_way, |m| WAYS.contains(&m));
    let time = odd(times(&all), round_time, |s| [15.0, 30.0, 45.0, 90.0].contains(&s) || s % 60.0 == 0.0);
    let by_way = !by_power && way <= time;
    Some(Repeats { parts: all, by_way, by_power })
}

fn ways(parts: &[Repeat]) -> Vec<f64> {
    parts.iter().map(|p| p.meters).collect()
}

fn times(parts: &[Repeat]) -> Vec<f64> {
    parts.iter().map(|p| p.seconds).collect()
}

/// The sum of all gains at every full second since the start.
fn by_second(points: &[Point], gain: impl Fn(usize) -> f64) -> Option<Vec<f64>> {
    let first = points.first()?.t;
    let long = (points.last()?.t.saturating_sub(first) / 1000) as usize;
    if !(60..=LONGEST).contains(&long) {
        return None;
    }
    let at = |i: usize| f64::from(points[i].t.saturating_sub(first)) / 1000.0;
    let mut out = Vec::with_capacity(long + 1);
    let mut sum = 0.0;
    for i in 1..points.len() {
        let (a, b) = (at(i - 1), at(i));
        let more = if step_s(&points[i - 1], &points[i]) > 0.0 { gain(i) } else { 0.0 };
        while out.len() as f64 <= b && out.len() <= long {
            out.push(sum + more * ((out.len() as f64 - a) / (b - a).max(1e-9)).clamp(0.0, 1.0));
        }
        sum += more;
    }
    Some(out)
}

/// The value between the slow and the fast level, when there are two.
fn border(mut values: Vec<f64>, ratio: f64) -> Option<f64> {
    if values.len() < 60 {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    let mean = |from: &[f64]| from.iter().sum::<f64>() / from.len().max(1) as f64;
    let (mut low, mut high) = (values[n / 10], values[n * 19 / 20]);
    let mut cut = 0;
    for _ in 0..50 {
        let next = values.partition_point(|v| *v < (low + high) / 2.0);
        if next == 0 || next == n || next == cut {
            break;
        }
        cut = next;
        (low, high) = (mean(&values[..cut]), mean(&values[cut..]));
    }
    let all = mean(&values);
    let whole: f64 = values.iter().map(|v| (v - all).powi(2)).sum();
    let between = cut as f64 * (low - all).powi(2) + (n - cut) as f64 * (high - all).powi(2);
    (cut > 0 && high >= low * ratio && between >= whole * APART).then_some((low + high) / 2.0)
}

/// The seconds in which every fast part begins and ends.
fn stretches(level: &[f64], border: f64) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut from = None;
    for i in 0..=level.len() {
        match (from, level.get(i).is_some_and(|v| *v >= border)) {
            (None, true) => from = Some(i),
            (Some(a), false) => {
                match out.last_mut() {
                    Some(last) if a - last.1 < DIP => last.1 = i,
                    _ => out.push((a, i)),
                }
                from = None;
            }
            _ => {}
        }
    }
    out.retain(|(a, b)| b - a >= BURST);
    out
}

fn measure(points: &[Point], from: usize, to: usize) -> Option<Repeat> {
    let start = points.first()?.t;
    let at = |second: usize| points.partition_point(|p| p.t < start + second as u32 * 1000).min(points.len() - 1);
    let (a, b) = (at(from), at(to));
    let part = points.get(a + 1..=b).filter(|p| !p.is_empty())?;
    let mean = |value: fn(&Point) -> Option<f64>| {
        let known: Vec<f64> = part.iter().filter_map(value).collect();
        (known.len() * 2 > part.len()).then(|| known.iter().sum::<f64>() / known.len() as f64)
    };
    Some(Repeat {
        from: f64::from(points[a].t) / 1000.0,
        seconds: f64::from(points[b].t - points[a].t) / 1000.0,
        meters: points[b].dist - points[a].dist,
        heart: mean(|p| p.heart.map(f64::from)),
        watts: mean(|p| p.power.map(f64::from)),
        rest: None,
    })
}

/// The standard deviation as a share of the mean.
fn spread(values: &[f64]) -> f64 {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt() / mean
}

/// The usual distance nearby, or else the next fifty metres.
fn round_way(meters: f64) -> f64 {
    let near = WAYS.into_iter().find(|w| (meters / w - 1.0).abs() <= 0.05);
    near.unwrap_or_else(|| (meters / 50.0).round().max(1.0) * 50.0)
}

fn round_time(seconds: f64) -> f64 {
    let step = if seconds < 110.0 { 15.0 } else { 30.0 };
    let near = (seconds / step).round().max(1.0) * step;
    if (near / seconds - 1.0).abs() <= 0.05 {
        near
    } else {
        (seconds / 5.0).round().max(1.0) * 5.0
    }
}

impl Repeats {
    /// Such as "6 × 400 m" or "4 × 5 min".
    pub fn name(&self, units: Units) -> String {
        let each = if self.by_way {
            let way = median(ways(&self.parts)).unwrap_or_default();
            let miles = (way / MILE).round();
            match round_way(way) {
                _ if units == Units::Imperial && miles > 0.0 && (way / (miles * MILE) - 1.0).abs() <= 0.05 => {
                    say!("{miles} mi")
                }
                m if m % 1000.0 == 0.0 => say!("{} km", m / 1000.0),
                m => say!("{} m", count(m as i64)),
            }
        } else {
            match round_time(median(times(&self.parts)).unwrap_or_default()) {
                s if s % 60.0 == 0.0 => say!("{} min", s / 60.0),
                s if s < 120.0 => say!("{s} s"),
                s => say!("{} min", clock(s)),
            }
        };
        format!("{} \u{d7} {each}", self.parts.len())
    }

    /// Metres per second or watts of every part.
    fn rates(&self) -> Vec<f64> {
        let rate = |p: &Repeat| if self.by_power { p.watts.unwrap_or(0.0) } else { p.meters / p.seconds };
        self.parts.iter().map(rate).collect()
    }

    /// How even the parts were.
    pub fn words(&self) -> &'static str {
        let rates = self.rates();
        let mean = rates.iter().sum::<f64>() / rates.len() as f64;
        let steps: Vec<(f64, f64)> = rates.iter().enumerate().map(|(i, r)| (i as f64, *r)).collect();
        let (slope, _, fit) = line(&steps).unwrap_or_default();
        let rose = slope * mean > 0.0;
        match (self.by_power, spread(&rates)) {
            (false, s) if s <= 0.02 => "All at nearly the same pace: very even.",
            (true, s) if s <= 0.03 => "All with nearly the same power: very even.",
            (false, _) if fit >= 0.5 && rose => "You got faster from one to the next.",
            (true, _) if fit >= 0.5 && rose => "You got stronger from one to the next.",
            (false, _) if fit >= 0.5 => "You got slower towards the end. A calmer first one may help.",
            (true, _) if fit >= 0.5 => "You got weaker towards the end. A calmer first one may help.",
            (false, _) => "The pace went up and down between them.",
            (true, _) => "The power went up and down between them.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::steady;

    /// Parts of seconds and metres per second, with some unrest in the speed.
    fn session(parts: &[(u32, f64)]) -> Vec<Point> {
        let speeds: Vec<f64> = parts.iter().flat_map(|(s, v)| vec![*v; *s as usize]).collect();
        let mut points = steady(speeds.len() as u32, 0.0, Some(150));
        let mut dist = 0.0;
        for (i, p) in points.iter_mut().enumerate().skip(1) {
            let noise = 1.0 + 0.06 * (i as f64 * 1.7).sin() + 0.03 * (i as f64 * 0.11).sin();
            dist += speeds[i - 1] * noise;
            p.dist = dist;
        }
        points
    }

    fn with(before: f64, work: (u32, f64), rest: (u32, f64), n: usize) -> Vec<Point> {
        let mut parts = vec![(600, before)];
        for _ in 0..n {
            parts.extend([work, rest]);
        }
        parts.push((300, before));
        session(&parts)
    }

    #[test]
    fn finds_ways_and_times() {
        let r = repeats(Sport::Run, &with(2.8, (89, 4.5), (90, 2.2), 6)).unwrap();
        assert_eq!(r.name(Units::Metric), "6 \u{d7} 400 m");
        assert!(r.parts.iter().all(|p| (p.seconds - 89.0).abs() <= 3.0 && (p.meters - 400.0).abs() < 20.0), "{r:?}");
        assert!(r.parts[0].rest.is_some_and(|s| (s - 90.0).abs() <= 4.0) && r.parts[5].rest.is_none());
        assert!((r.parts[0].from - 600.0).abs() <= 3.0);
        assert!(r.words().contains("very even"), "{}", r.words());
        let r = repeats(Sport::Run, &with(2.8, (180, 3.9), (120, 2.6), 5)).unwrap();
        assert_eq!(r.name(Units::Metric), "5 \u{d7} 3 min");
        let r = repeats(Sport::Run, &with(2.8, (380, 4.24), (120, 1.5), 3)).unwrap();
        assert_eq!(r.name(Units::Metric), "3 \u{d7} 1,600 m");
        assert_eq!(r.name(Units::Imperial), "3 \u{d7} 1 mi");
    }

    #[test]
    fn standing_rests_and_pauses_count_as_rest() {
        let r = repeats(Sport::Run, &with(2.8, (45, 5.0), (60, 0.0), 8)).unwrap();
        assert_eq!(r.parts.len(), 8);
        let mut points = with(2.8, (220, 4.55), (90, 0.0), 4);
        for i in 1..points.len() {
            points[i].moving = points[i].dist > points[i - 1].dist;
        }
        assert_eq!(repeats(Sport::Run, &points).unwrap().name(Units::Metric), "4 \u{d7} 1 km");
    }

    #[test]
    fn says_how_it_went() {
        let parts =
            [(600, 2.7), (90, 4.0), (90, 2.2), (90, 4.2), (90, 2.2), (90, 4.4), (90, 2.2), (90, 4.6), (200, 2.5)];
        assert!(repeats(Sport::Run, &session(&parts)).unwrap().words().contains("faster from one"));
    }

    #[test]
    fn even_and_mixed_sessions_have_none() {
        assert_eq!(repeats(Sport::Run, &session(&[(3600, 3.0)])), None);
        assert_eq!(repeats(Sport::Run, &session(&[(1500, 2.8), (1200, 3.9), (600, 2.7)])), None);
        // Traffic lights at odd places.
        let town =
            [(200, 3.0), (30, 0.0), (420, 3.0), (20, 0.0), (90, 3.0), (40, 0.0), (700, 3.0), (25, 0.0), (300, 3.0)];
        assert_eq!(repeats(Sport::Run, &session(&town)), None);
        assert_eq!(repeats(Sport::Walk, &with(1.0, (90, 2.0), (90, 1.0), 6)), None);
        assert_eq!(repeats(Sport::Run, &steady(20, 3.0, None)), None);
    }

    #[test]
    fn rides_go_by_power() {
        let mut points = steady(3000, 8.0, None);
        assert_eq!(repeats(Sport::Ride, &points), None);
        for (i, p) in points.iter_mut().enumerate() {
            let hard = (600..2400).contains(&i) && (i - 600) % 450 < 300;
            p.power = Some(if hard { 260 } else { 130 } + (i * 37 % 41) as u16);
        }
        let r = repeats(Sport::Ride, &points).unwrap();
        assert_eq!(r.name(Units::Metric), "4 \u{d7} 5 min");
        assert!(r.parts[0].watts.is_some_and(|w| (w - 280.0).abs() < 8.0) && r.words().contains("power"));
    }
}
