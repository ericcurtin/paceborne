// SPDX-License-Identifier: Apache-2.0
//! Best efforts inside of activities, and records over a history.

use chrono::NaiveDate;
use paceborne_core::{sport::Sport, track::Point, units::MILE};
use paceborne_words::say;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const RUNS: &[(f64, &str)] = &[
    (400.0, "400 m"),
    (804.672, "Half mile"),
    (1000.0, "1 km"),
    (MILE, "1 mile"),
    (2.0 * MILE, "2 miles"),
    (5000.0, "5 km"),
    (10_000.0, "10 km"),
    (15_000.0, "15 km"),
    (10.0 * MILE, "10 miles"),
    (20_000.0, "20 km"),
    (21_097.5, "Half marathon"),
    (30_000.0, "30 km"),
    (42_195.0, "Marathon"),
    (50_000.0, "50 km"),
];

pub const RIDES: &[(f64, &str)] = &[
    (5000.0, "5 km"),
    (10_000.0, "10 km"),
    (20_000.0, "20 km"),
    (40_000.0, "40 km"),
    (50_000.0, "50 km"),
    (80_000.0, "80 km"),
    (100_000.0, "100 km"),
    (100.0 * MILE, "100 miles"),
    (180_000.0, "180 km"),
];

/// Seconds for the power curve, one second to six hours.
pub const POWER_TIMES: &[u32] = &[
    1, 2, 5, 10, 15, 20, 30, 45, 60, 90, 120, 180, 240, 300, 360, 480, 600, 900, 1200, 1800, 2400, 3600, 5400, 7200,
    10_800, 14_400, 21_600,
];

/// The fastest part of an activity over a distance, in time that includes stops.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stretch {
    pub meters: f64,
    pub seconds: f64,
    /// Seconds from the start to where it begins.
    pub from_s: f64,
}

/// A window moves once over the points, and both of its ends lie between points where needed.
pub fn fastest(points: &[Point], meters: f64) -> Option<Stretch> {
    if points.last()?.dist - points[0].dist < meters || meters <= 0.0 {
        return None;
    }
    let time = |p: &Point| f64::from(p.t) / 1000.0;
    // The time at which a distance was reached, between `i - 1` and `i`.
    let reach = |i: usize, dist: f64| {
        let (a, b) = (&points[i - 1], &points[i]);
        let way = b.dist - a.dist;
        if way <= 0.0 {
            return time(b);
        }
        time(a) + (time(b) - time(a)) * ((dist - a.dist) / way).clamp(0.0, 1.0)
    };
    let mut best: Option<Stretch> = None;
    let mut offer = |from_s: f64, to_s: f64| {
        if to_s > from_s && best.is_none_or(|b| to_s - from_s < b.seconds) {
            best = Some(Stretch { meters, seconds: to_s - from_s, from_s });
        }
    };
    // Windows that begin at a point.
    let mut to = 1;
    for p in points {
        while to < points.len() && points[to].dist < p.dist + meters {
            to += 1;
        }
        if to == points.len() {
            break;
        }
        offer(time(p), reach(to, p.dist + meters));
    }
    // Windows that end at a point.
    let mut from = 1;
    for p in points {
        let start = p.dist - meters;
        if start < points[0].dist {
            continue;
        }
        while from < points.len() && points[from].dist <= start {
            from += 1;
        }
        offer(reach(from.min(points.len() - 1), start), time(p));
    }
    best
}

/// The distances that have a best time in a sport.
pub fn distances(sport: Sport) -> &'static [(f64, &'static str)] {
    match sport {
        Sport::EBike => &[],
        Sport::Wheelchair => RUNS,
        s if s.is_run() => RUNS,
        s if s.is_ride() => RIDES,
        _ => &[],
    }
}

/// All distances of the list that the activity is long enough for. A wrong position that would
/// make somebody faster than the world record is not a best effort.
pub fn stretches(sport: Sport, points: &[Point]) -> Vec<(&'static str, Stretch)> {
    let list = distances(sport);
    let limit = match sport {
        Sport::Wheelchair => 11.0,
        Sport::Velomobile => 32.0,
        s if s.is_run() => 10.0,
        _ => 25.0,
    };
    list.iter()
        .filter_map(|(m, name)| Some((*name, fastest(points, *m)?)))
        .filter(|(_, s)| s.meters / s.seconds <= limit)
        .collect()
}

/// Watts for every second. Holes of up to ten seconds keep the last value, longer ones count as 0.
pub fn power_by_second(points: &[Point]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for pair in points.windows(2) {
        let (from, to) = ((pair[0].t / 1000) as usize, (pair[1].t / 1000) as usize);
        let value = pair[1].power.map_or(0.0, f64::from);
        // Two days are the most that is looked at.
        for s in from.max(out.len())..to.min(172_800) {
            out.push(if to - s <= 10 { value } else { 0.0 });
        }
    }
    out
}

/// The best average power for each time that the activity is long enough for.
pub fn power_curve(points: &[Point], times: &[u32]) -> Vec<(u32, f64)> {
    if points.iter().all(|p| p.power.is_none()) {
        return Vec::new();
    }
    let watts = power_by_second(points);
    let mut sums = Vec::with_capacity(watts.len() + 1);
    sums.push(0.0);
    for w in &watts {
        sums.push(sums[sums.len() - 1] + w);
    }
    times
        .iter()
        .filter(|t| **t > 0 && (**t as usize) < sums.len())
        .map(|&t| {
            let n = t as usize;
            let best = (n..sums.len()).map(|i| sums[i] - sums[i - n]).fold(0.0, f64::max);
            (t, best / f64::from(t))
        })
        .collect()
}

/// The best of several curves.
pub fn join_curves<'a>(curves: impl IntoIterator<Item = &'a [(u32, f64)]>) -> Vec<(u32, f64)> {
    let mut out: BTreeMap<u32, f64> = BTreeMap::new();
    for (t, w) in curves.into_iter().flatten() {
        let best = out.entry(*t).or_default();
        *best = best.max(*w);
    }
    out.into_iter().collect()
}

/// A climb found in the heights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Climb {
    pub from_m: f64,
    pub to_m: f64,
    pub height: f64,
    pub seconds: f64,
}

impl Climb {
    pub fn length(&self) -> f64 {
        self.to_m - self.from_m
    }

    pub fn slope(&self) -> f64 {
        self.height / self.length().max(1.0)
    }

    /// Metres of height in an hour.
    pub fn per_hour(&self) -> f64 {
        self.height / self.seconds.max(1.0) * 3600.0
    }

    /// Our own scale from 1 to 5 by length times slope squared, so steep climbs count more.
    /// 1 is a hill of some hundred metres, 5 a mountain pass.
    pub fn level(&self) -> u8 {
        let score = self.length() / 1000.0 * (self.slope() * 100.0).powi(2);
        1 + [30.0, 100.0, 250.0, 500.0].iter().filter(|limit| score >= **limit).count() as u8
    }
}

/// Climbs of at least 20 m of height and 2 % of slope. A climb ends when more than a tenth of its
/// height, and more than 8 m, is lost again.
pub fn climbs(points: &[Point]) -> Vec<Climb> {
    let ways: Vec<(f64, f64, f64)> =
        points.iter().filter_map(|p| Some((p.dist, f64::from(p.alt?), f64::from(p.t) / 1000.0))).collect();
    let Some(&first) = ways.first() else { return Vec::new() };
    let mut out = Vec::new();
    let (mut low, mut top) = (first, first);
    for &now in ways.iter().chain([&(f64::MAX, f64::MIN, 0.0)]) {
        let height = top.1 - low.1;
        if now.1 > top.1 {
            top = now;
        } else if top.1 - now.1 > (height * 0.1).max(8.0) {
            let climb = Climb { from_m: low.0, to_m: top.0, height, seconds: top.2 - low.2 };
            if height >= 20.0 && climb.slope() >= 0.02 {
                out.push(climb);
            }
            (low, top) = (now, now);
        } else if now.1 <= low.1 + 1.0 && height < 8.0 {
            // Still at the foot.
            (low, top) = (now, now);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// The least time for a distance in whole metres, on foot.
    RunTime(u32),
    RideTime(u32),
    LongestRun,
    LongestRide,
    LongestWalk,
    /// Metres of height in one climb.
    BiggestClimb,
    /// Metres of height in one ride.
    MostClimbing,
    /// Watts for a time in seconds.
    Power(u32),
    /// As `RunTime`, for a sport with records of its own.
    SportTime(Sport, u32),
    Longest(Sport),
}

impl Kind {
    /// The time for a distance in whole metres.
    pub fn time_over(sport: Sport, meters: u32) -> Kind {
        match sport {
            s if s.has_own_records() => Kind::SportTime(s, meters),
            s if s.is_run() => Kind::RunTime(meters),
            _ => Kind::RideTime(meters),
        }
    }

    pub fn longest(sport: Sport) -> Option<Kind> {
        match sport {
            Sport::EBike => None,
            s if s.has_own_records() => Some(Kind::Longest(s)),
            s if s.is_run() => Some(Kind::LongestRun),
            s if s.is_ride() => Some(Kind::LongestRide),
            s if s.is_walk() => Some(Kind::LongestWalk),
            _ => None,
        }
    }

    /// The metres of a best time.
    pub fn distance(&self) -> Option<u32> {
        match self {
            Kind::RunTime(m) | Kind::RideTime(m) | Kind::SportTime(_, m) => Some(*m),
            _ => None,
        }
    }

    fn less_is_better(&self) -> bool {
        self.distance().is_some()
    }

    pub fn name(&self) -> String {
        let of = |list: &[(f64, &str)], m: u32| {
            list.iter().find(|(d, _)| d.round() as u32 == m).map_or(say!("{m} m"), |(_, n)| (*n).into())
        };
        match self {
            Kind::RunTime(m) => say!("{} run", of(RUNS, *m)),
            Kind::RideTime(m) => say!("{} ride", of(RIDES, *m)),
            Kind::SportTime(s, m) => say!("{}, {}", of(distances(*s), *m), s.name().to_lowercase()),
            Kind::Longest(s) => say!("Longest distance, {}", s.name().to_lowercase()),
            Kind::LongestRun => "Longest run".into(),
            Kind::LongestRide => "Longest ride".into(),
            Kind::LongestWalk => "Longest walk".into(),
            Kind::BiggestClimb => "Biggest climb".into(),
            Kind::MostClimbing => "Most climbing in a ride".into(),
            Kind::Power(s) if *s < 60 => say!("{s} s power"),
            Kind::Power(s) if *s < 3600 => say!("{} min power", s / 60),
            Kind::Power(s) => say!("{} h power", f64::from(*s) / 3600.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub kind: Kind,
    /// Seconds, metres or watts.
    pub value: f64,
    pub activity: String,
    pub day: NaiveDate,
}

/// Everything in an activity that could be a record. It is stored with the activity, so that a
/// history can be looked through without its points.
pub fn marks(id: &str, day: NaiveDate, sport: Sport, points: &[Point]) -> Vec<Mark> {
    let mut found: Vec<(Kind, f64)> = Vec::new();
    for (_, s) in stretches(sport, points) {
        let m = s.meters.round() as u32;
        found.push((Kind::time_over(sport, m), s.seconds));
    }
    let far = points.last().map_or(0.0, |p| p.dist);
    if far > 0.0 {
        let ride = sport.is_ride() && sport != Sport::EBike;
        found.extend(Kind::longest(sport).map(|kind| (kind, far)));
        if ride {
            let heights = points.iter().filter_map(|p| p.alt.map(f64::from));
            let up = paceborne_core::track::climb(heights, 3.0).map_or(0.0, |c| c.0);
            let big = climbs(points).iter().map(|c| c.height).fold(0.0, f64::max);
            found.extend([(Kind::MostClimbing, up), (Kind::BiggestClimb, big)].into_iter().filter(|(_, v)| *v >= 20.0));
            found.extend(power_curve(points, POWER_TIMES).into_iter().map(|(t, w)| (Kind::Power(t), w)));
        }
    }
    found.into_iter().map(|(kind, value)| Mark { kind, value, activity: id.into(), day }).collect()
}

/// The three best of every kind, best first. Each activity counts once per kind, and of equal
/// values the older one stays in front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Records(BTreeMap<Kind, Vec<Mark>>);

impl Records {
    pub fn new(marks: impl IntoIterator<Item = Mark>) -> Records {
        let mut records = Records::default();
        for m in marks {
            records.add(m);
        }
        records
    }

    /// The place from 1 to 3 that a mark took.
    pub fn add(&mut self, mark: Mark) -> Option<usize> {
        let less = mark.kind.less_is_better();
        let list = self.0.entry(mark.kind.clone()).or_default();
        let ahead = |a: &Mark, b: &Mark| {
            let by_value = if less { a.value.total_cmp(&b.value) } else { b.value.total_cmp(&a.value) };
            by_value.then(a.day.cmp(&b.day)).is_lt()
        };
        if let Some(same) = list.iter().position(|m| m.activity == mark.activity) {
            if !ahead(&mark, &list[same]) {
                return None;
            }
            list.remove(same);
        }
        let at = list.iter().position(|m| ahead(&mark, m)).unwrap_or(list.len());
        if at >= 3 {
            return None;
        }
        list.insert(at, mark);
        list.truncate(3);
        Some(at + 1)
    }

    pub fn best(&self, kind: &Kind) -> &[Mark] {
        self.0.get(kind).map_or(&[], Vec::as_slice)
    }

    pub fn all(&self) -> impl Iterator<Item = (&Kind, &[Mark])> {
        self.0.iter().map(|(k, v)| (k, v.as_slice()))
    }

    /// The places that an activity holds.
    pub fn of(&self, activity: &str) -> Vec<(usize, &Mark)> {
        self.0
            .values()
            .flat_map(|list| list.iter().enumerate())
            .filter(|(_, m)| m.activity == activity)
            .map(|(i, m)| (i + 1, m))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{day, steady};

    /// Points at uneven times and speeds from a simple generator.
    fn wild(seed: u64, n: usize) -> Vec<Point> {
        let mut x = seed | 1;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % 1000) as f64 / 1000.0
        };
        let (mut t, mut dist) = (0, 0.0);
        (0..n)
            .map(|_| {
                let p = Point { t, dist, moving: true, ..Point::default() };
                let dt = 500 + (next() * 4000.0) as u32;
                t += dt;
                dist += f64::from(dt) / 1000.0 * if next() < 0.1 { 0.0 } else { 1.0 + next() * 4.0 };
                p
            })
            .collect()
    }

    /// The slow way: every pair of ends on a fine line of distances.
    fn slowly(points: &[Point], meters: f64) -> f64 {
        let at = |d: f64| {
            let i = points.partition_point(|p| p.dist < d).clamp(1, points.len() - 1);
            let (a, b) = (&points[i - 1], &points[i]);
            let part = if b.dist > a.dist { ((d - a.dist) / (b.dist - a.dist)).clamp(0.0, 1.0) } else { 1.0 };
            (f64::from(a.t) + f64::from(b.t - a.t) * part) / 1000.0
        };
        let end = points[points.len() - 1].dist - meters;
        (0..=2000).map(|i| f64::from(i) / 2000.0 * end).map(|d| at(d + meters) - at(d)).fold(f64::MAX, f64::min)
    }

    #[test]
    fn the_window_finds_the_fastest_part() {
        for seed in 1..40 {
            let points = wild(seed * 7919, 300);
            for meters in [50.0, 400.0, 1000.0] {
                let quick = fastest(&points, meters).unwrap();
                let slow = slowly(&points, meters);
                assert!(quick.seconds <= slow + 1e-6, "{seed} {meters}: {} > {slow}", quick.seconds);
                assert!(quick.seconds > slow - 1.5, "{seed} {meters}: {} < {slow}", quick.seconds);
            }
        }
        assert_eq!(fastest(&wild(3, 10), 1e6), None);
        assert_eq!(fastest(&[], 100.0), None);
    }

    #[test]
    fn longer_never_goes_faster() {
        for seed in 1..20 {
            let points = wild(seed * 104_729, 2000);
            let found = stretches(Sport::Run, &points);
            assert!(found.len() > 5);
            for w in found.windows(2) {
                assert!(w[0].1.seconds < w[1].1.seconds);
            }
        }
    }

    #[test]
    fn an_even_run_has_even_efforts() {
        let found = stretches(Sport::Run, &steady(2000, 3.0, None));
        assert_eq!(found.len(), 6);
        assert!(found.iter().all(|(_, s)| (s.seconds - s.meters / 3.0).abs() < 0.01));
        assert!(stretches(Sport::Walk, &steady(2000, 1.0, None)).is_empty());
        assert!(stretches(Sport::Run, &steady(2000, 14.0, None)).is_empty(), "a car");
    }

    #[test]
    fn the_power_curve_falls() {
        let mut points = steady(3600, 9.0, None);
        points.iter_mut().for_each(|p| p.power = Some(if (600..900).contains(&(p.t / 1000)) { 300 } else { 180 }));
        let curve = power_curve(&points, POWER_TIMES);
        assert!(curve.windows(2).all(|w| w[0].1 >= w[1].1 - 1e-9));
        let at = |t: u32| curve.iter().find(|c| c.0 == t).unwrap().1.round();
        assert_eq!((at(1), at(300), at(600), at(3600)), (300.0, 300.0, 240.0, 190.0));
        assert!(power_curve(&steady(100, 9.0, None), POWER_TIMES).is_empty());
        let joined = join_curves([&curve[..], &[(1, 900.0)]]);
        assert_eq!((joined[0], joined.len()), ((1, 900.0), curve.len()));
    }

    #[test]
    fn finds_climbs() {
        let mut points = steady(3000, 5.0, None);
        for p in &mut points {
            // Flat, 100 m up over 2 km with a small dip, down, and a bump that is no climb.
            let d = p.dist;
            let h = match d {
                d if d < 2000.0 => 0.0,
                d if d < 3000.0 => (d - 2000.0) * 0.055,
                d if d < 3100.0 => 55.0 - (d - 3000.0) * 0.05,
                d if d < 4100.0 => 50.0 + (d - 3100.0) * 0.05,
                d if d < 6000.0 => (100.0 - (d - 4100.0) * 0.1).max(0.0),
                d if d < 6200.0 => (d - 6000.0) * 0.05,
                _ => 10.0,
            };
            p.alt = Some(h as f32);
        }
        let found = climbs(&points);
        assert_eq!(found.len(), 1, "{found:?}");
        let c = found[0];
        assert!((c.height - 100.0).abs() < 1.5 && (c.from_m - 2000.0).abs() < 60.0 && (c.to_m - 4100.0).abs() < 10.0);
        assert_eq!(c.level(), 2);
        assert!((c.per_hour() - 860.0).abs() < 40.0, "{}", c.per_hour());
        assert!(climbs(&steady(100, 3.0, None)).is_empty());
    }

    #[test]
    fn keeps_the_three_best() {
        let mark = |id: &str, value: f64, on: &str| Mark {
            kind: Kind::RunTime(5000),
            value,
            activity: id.into(),
            day: day(on),
        };
        let mut r = Records::default();
        assert_eq!(r.add(mark("a", 1500.0, "2026-01-01")), Some(1));
        assert_eq!(r.add(mark("b", 1450.0, "2026-02-01")), Some(1));
        assert_eq!(r.add(mark("c", 1500.0, "2026-03-01")), Some(3), "the older one stays in front");
        assert_eq!(r.add(mark("d", 1600.0, "2026-04-01")), None);
        assert_eq!(r.add(mark("a", 1440.0, "2026-01-01")), Some(1), "a better part of the same run");
        let ids: Vec<_> = r.best(&Kind::RunTime(5000)).iter().map(|m| m.activity.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert_eq!(r.of("b")[0].0, 2);
        assert_eq!(Kind::RunTime(21_098).name(), "Half marathon run");
        let text = serde_json::to_string(&mark("a", 1.0, "2026-01-01")).unwrap();
        assert_eq!(serde_json::from_str::<Mark>(&text).unwrap(), mark("a", 1.0, "2026-01-01"));
    }

    #[test]
    fn marks_fit_the_sport() {
        let kinds = |sport, speed| {
            marks("x", day("2026-01-01"), sport, &steady(3000, speed, None))
                .into_iter()
                .map(|m| m.kind)
                .collect::<Vec<_>>()
        };
        assert!(kinds(Sport::Run, 3.0).contains(&Kind::LongestRun));
        assert_eq!(kinds(Sport::Walk, 1.2), [Kind::LongestWalk]);
        assert!(kinds(Sport::Ride, 8.0).contains(&Kind::RideTime(20_000)));
        assert!(kinds(Sport::EBike, 8.0).is_empty());
        for sport in [Sport::Wheelchair, Sport::Handcycle, Sport::Velomobile] {
            let own = kinds(sport, 5.0);
            assert!(own.contains(&Kind::Longest(sport)), "{own:?}");
            assert!(own.iter().all(|k| matches!(k, Kind::Longest(s) | Kind::SportTime(s, _) if *s == sport)));
        }
    }
}
