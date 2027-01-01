// SPDX-License-Identifier: Apache-2.0
//! One number for how much an activity asked. The scale is the same for every method: 100 is one
//! hour at the hardest effort that can be held for an hour.

use crate::{athlete::Athlete, best::power_by_second, grade, step_s, zones::Zones};
use paceborne_core::{sport::Sport, track::Point};
use serde::{Deserialize, Serialize};

/// How the number was found. It is always shown with the number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Method {
    /// Work against the threshold power (after Coggan).
    Power,
    /// Heart rate (Banister's training impulse).
    Heart,
    /// Minutes in five zones of the maximum heart rate (Edwards), without a resting heart rate.
    HeartZones,
    /// Pace, corrected for slopes, against the threshold pace.
    Pace,
    /// Minutes times how hard it felt (Foster).
    Felt,
    /// Time and the usual energy use of the sport, when nothing was measured or said.
    Sport,
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Method::Power => "from power",
            Method::Heart => "from heart rate",
            Method::HeartZones => "from heart-rate zones",
            Method::Pace => "from pace",
            Method::Sport => "guessed from the sport and the time",
            Method::Felt => "from how hard it felt",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Effort {
    pub score: f64,
    pub method: Method,
    /// The number of the method itself, before it was put on the common scale.
    pub raw: f64,
}

/// Values for this share of the time in motion are needed, or the method is not used.
const ENOUGH: f64 = 0.7;

fn moving(points: &[Point]) -> f64 {
    points.windows(2).map(|w| step_s(&w[0], &w[1])).sum()
}

fn covered(points: &[Point], has: impl Fn(&Point) -> bool) -> bool {
    let with: f64 = points.windows(2).filter(|w| has(&w[1])).map(|w| step_s(&w[0], &w[1])).sum();
    with > 0.0 && with >= moving(points) * ENOUGH
}

/// Banister's weight of a minute at a share of the heart-rate reserve.
fn weight(share: f64, male: f64) -> f64 {
    let (man, woman) = (0.64 * (1.92 * share).exp(), 0.86 * (1.67 * share).exp());
    share * (woman + (man - woman) * male)
}

/// Training impulse: minutes, each weighted by how near the heart rate is to its maximum.
pub fn impulse(athlete: &Athlete, points: &[Point]) -> Option<f64> {
    athlete.reserve(100.0)?;
    let sum = |w: &[Point]| {
        let share = athlete.reserve(f64::from(w[1].heart?))?;
        Some(step_s(&w[0], &w[1]) / 60.0 * weight(share, athlete.male))
    };
    Some(points.windows(2).filter_map(sum).sum())
}

/// Minutes in the five zones from half of the maximum on, times 1 to 5.
pub fn zone_sum(max_heart: f64, points: &[Point]) -> f64 {
    let times = Zones::heart_by_max(max_heart).time(points);
    times.iter().zip(1..).map(|(s, n)| s / 60.0 * f64::from(n)).sum()
}

/// The mean over 30 seconds, raised to the fourth power, averaged, and the fourth root of that.
/// Hard parts count more, as they do for the body (Allen and Coggan).
pub fn weighted(per_second: &[f64]) -> Option<f64> {
    const SPAN: usize = 30;
    if per_second.len() < SPAN {
        return None;
    }
    let mut sum: f64 = per_second[..SPAN].iter().sum();
    let mut all = (sum / SPAN as f64).powi(4);
    for i in SPAN..per_second.len() {
        sum += per_second[i] - per_second[i - SPAN];
        all += (sum.max(0.0) / SPAN as f64).powi(4);
    }
    Some((all / (per_second.len() - SPAN + 1) as f64).powf(0.25))
}

pub fn weighted_power(points: &[Point]) -> Option<f64> {
    covered(points, |p| p.power.is_some()).then(|| weighted(&power_by_second(points))).flatten()
}

/// Kilojoules at the pedals.
pub fn work_kj(points: &[Point]) -> f64 {
    power_by_second(points).iter().sum::<f64>() / 1000.0
}

/// The pace on the flat that would have been as hard, stops left out.
pub fn weighted_speed(sport: Sport, points: &[Point]) -> Option<f64> {
    if !sport.is_run() || points.last()?.dist <= 0.0 {
        return None;
    }
    let flat = grade::adjust(sport, points).map(|a| a.dist);
    let dist = |i: usize| flat.as_ref().map_or(points[i].dist, |f| f[i]);
    let mut speeds = Vec::new();
    let mut open = 0.0;
    for i in 1..points.len() {
        let dt = step_s(&points[i - 1], &points[i]);
        open += dt;
        let n = open as usize;
        if dt > 0.0 && n > 0 {
            speeds.extend(std::iter::repeat_n(((dist(i) - dist(i - 1)) / dt).clamp(0.0, 12.0), n));
            open -= n as f64;
        }
    }
    weighted(&speeds)
}

fn against(threshold: f64, value: f64, seconds: f64) -> f64 {
    seconds / 3600.0 * (value / threshold).powi(2) * 100.0
}

pub fn by_power(athlete: &Athlete, points: &[Point]) -> Option<Effort> {
    let threshold = athlete.threshold_power.filter(|t| *t > 30.0)?;
    let score = against(threshold, weighted_power(points)?, power_by_second(points).len() as f64);
    Some(Effort { score, method: Method::Power, raw: score })
}

pub fn by_heart(athlete: &Athlete, points: &[Point]) -> Option<Effort> {
    if !covered(points, |p| p.heart.is_some()) {
        return None;
    }
    let raw = impulse(athlete, points)?;
    let hour = 60.0 * weight(athlete.reserve(athlete.threshold_heart()?.value)?, athlete.male);
    (hour > 0.0).then_some(Effort { score: raw / hour * 100.0, method: Method::Heart, raw })
}

pub fn by_heart_zones(athlete: &Athlete, points: &[Point]) -> Option<Effort> {
    if !covered(points, |p| p.heart.is_some()) {
        return None;
    }
    let raw = zone_sum(athlete.max_heart()?.value, points);
    // An hour at the threshold lies in the fourth zone.
    Some(Effort { score: raw / 240.0 * 100.0, method: Method::HeartZones, raw })
}

pub fn by_pace(athlete: &Athlete, sport: Sport, points: &[Point]) -> Option<Effort> {
    let threshold = athlete.threshold_speed.filter(|t| *t > 1.0)?;
    let score = against(threshold, weighted_speed(sport, points)?, moving(points));
    Some(Effort { score, method: Method::Pace, raw: score })
}

/// An hour that feels "very hard", 7 of 10, is taken as an hour at the threshold.
pub fn by_feel(felt: u8, moving_s: f64) -> Option<Effort> {
    let raw = moving_s / 60.0 * f64::from(felt);
    ((1..=10).contains(&felt) && moving_s > 0.0).then_some(Effort {
        score: raw / 420.0 * 100.0,
        method: Method::Felt,
        raw,
    })
}

/// About what somebody who trains can hold for an hour, as a multiple of rest.
const HOUR_MET: f64 = 12.0;

/// A guess for a usual effort in this sport, so that a ride without sensors does not count as rest.
pub fn by_sport(sport: Sport, moving_s: f64) -> Option<Effort> {
    let score = against(HOUR_MET, f64::from(sport.met()), moving_s);
    (score > 0.0).then_some(Effort { score, method: Method::Sport, raw: score })
}

/// The best method for what was recorded: power for rides, then heart rate, then pace, then how it
/// felt, and at last a guess from the sport. `None` without a time.
pub fn score(athlete: &Athlete, sport: Sport, moving_s: f64, felt: Option<u8>, points: &[Point]) -> Option<Effort> {
    let power = if sport.is_ride() { by_power(athlete, points) } else { None };
    power
        .or_else(|| by_heart(athlete, points))
        .or_else(|| by_heart_zones(athlete, points))
        .or_else(|| by_pace(athlete, sport, points))
        .or_else(|| by_feel(felt?, moving_s))
        .or_else(|| by_sport(sport, moving_s))
        .filter(|e| e.score.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::steady;

    fn athlete() -> Athlete {
        Athlete {
            age: Some(40.0),
            male: 1.0,
            rest_heart: Some(50.0),
            max_heart: Some(180.0),
            threshold_heart: Some(162.0),
            threshold_speed: Some(4.0),
            threshold_power: Some(250.0),
            ..Athlete::default()
        }
    }

    #[test]
    fn an_hour_at_the_threshold_is_100_by_every_method() {
        let a = athlete();
        let mut points = steady(3600, 4.0, Some(162));
        points.iter_mut().for_each(|p| p.power = Some(250));
        let near = |e: Option<Effort>| assert!((e.unwrap().score - 100.0).abs() < 0.5, "{e:?}");
        near(by_power(&a, &points));
        near(by_heart(&a, &points));
        near(by_pace(&a, Sport::Run, &points));
        near(by_feel(7, 3600.0));
        // The zone of 162 beats is the last one here, and that of 150 the fourth.
        near(by_heart_zones(&a, &steady(3600, 4.0, Some(150))));
    }

    #[test]
    fn takes_the_best_method_there_is() {
        let a = athlete();
        let method =
            |a: &Athlete, sport, felt, points: &[Point]| score(a, sport, 3600.0, felt, points).map(|e| e.method);
        let with_heart = steady(3600, 3.0, Some(140));
        let mut ride = with_heart.clone();
        ride.iter_mut().for_each(|p| p.power = Some(180));
        assert_eq!(method(&a, Sport::Ride, None, &ride), Some(Method::Power));
        assert_eq!(method(&a, Sport::Run, None, &with_heart), Some(Method::Heart));
        assert_eq!(method(&Athlete { rest_heart: None, ..a }, Sport::Run, None, &with_heart), Some(Method::HeartZones));
        assert_eq!(method(&a, Sport::Run, Some(4), &steady(3600, 3.0, None)), Some(Method::Pace));
        assert_eq!(method(&a, Sport::Ride, Some(4), &steady(3600, 3.0, None)), Some(Method::Felt));
        assert_eq!(method(&a, Sport::Ride, None, &[]), Some(Method::Sport));
        assert_eq!(score(&a, Sport::Ride, 0.0, None, &[]), None);
        let mut holes = with_heart;
        holes[1000..].iter_mut().for_each(|p| p.heart = None);
        assert_eq!(method(&a, Sport::Run, None, &holes), Some(Method::Pace), "too little heart rate");
    }

    #[test]
    fn a_guess_from_the_sport_is_a_usual_effort() {
        let hour = |s| by_sport(s, 3600.0).unwrap().score;
        assert!((30.0..50.0).contains(&hour(Sport::Ride)), "{}", hour(Sport::Ride));
        assert!((55.0..75.0).contains(&hour(Sport::Run)), "{}", hour(Sport::Run));
        assert!((5.0..12.0).contains(&hour(Sport::Walk)), "{}", hour(Sport::Walk));
    }

    #[test]
    fn harder_and_longer_is_more() {
        let a = athlete();
        let heart = |s, h| by_heart(&a, &steady(s, 3.0, Some(h))).unwrap().score;
        assert!(heart(3600, 120) < heart(3600, 140) && heart(3600, 140) < heart(3600, 165));
        assert!((heart(7200, 140) / heart(3600, 140) - 2.0).abs() < 0.01);
        let easy = heart(3600, 128);
        assert!((25.0..60.0).contains(&easy), "{easy}");
    }

    #[test]
    fn uneven_power_weighs_more() {
        let mut points = steady(3600, 8.0, None);
        points.iter_mut().for_each(|p| p.power = Some(if p.t / 120_000 % 2 == 0 { 300 } else { 100 }));
        let w = weighted_power(&points).unwrap();
        assert!((225.0..260.0).contains(&w), "{w}");
        assert!((work_kj(&points) - 720.0).abs() < 1.0);
        assert_eq!(weighted(&[1.0; 5]), None);
    }
}
