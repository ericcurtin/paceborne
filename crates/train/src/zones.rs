// SPDX-License-Identifier: Apache-2.0
//! Zones of heart rate, pace and power, and the time spent in them.

use crate::{athlete::Athlete, step_s};
use paceborne_core::{sport::Sport, track::Point};
use paceborne_words::say;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum System {
    /// Shares of the maximum heart rate.
    HeartMax,
    /// Shares of the way from resting to maximum heart rate (Karvonen 1957).
    HeartReserve,
    /// Shares of the threshold heart rate (Friel).
    HeartThreshold,
    /// Shares of the threshold speed.
    Pace,
    /// Shares of the threshold power (Coggan).
    Power,
    /// Limits set by hand.
    Own,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub name: String,
    pub low: f64,
    /// The last zone has no end.
    pub high: Option<f64>,
}

/// From easy to hard. Heart rate in beats per minute, pace in metres per second, power in watts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zones {
    pub system: System,
    pub zones: Vec<Zone>,
}

const FIVE: [&str; 5] = ["Very easy", "Easy", "Moderate", "Hard", "Maximum"];

impl Zones {
    /// `limits` are the lower ends, rising.
    fn new(system: System, names: &[&str], limits: impl IntoIterator<Item = f64>) -> Zones {
        let lows: Vec<f64> = limits.into_iter().collect();
        let zones = names
            .iter()
            .enumerate()
            .map(|(i, name)| Zone { name: (*name).into(), low: lows[i], high: lows.get(i + 1).copied() })
            .collect();
        Zones { system, zones }
    }

    /// Five steps of a tenth, from half of the maximum on.
    pub fn heart_by_max(max: f64) -> Zones {
        Zones::new(System::HeartMax, &FIVE, [0.5, 0.6, 0.7, 0.8, 0.9].map(|s| (s * max).round()))
    }

    pub fn heart_by_reserve(rest: f64, max: f64) -> Zones {
        let at = |s: f64| (rest + s * (max - rest)).round();
        Zones::new(System::HeartReserve, &FIVE, [0.5, 0.6, 0.7, 0.8, 0.9].map(at))
    }

    /// Friel's zones differ a little between running and cycling.
    pub fn heart_by_threshold(threshold: f64, ride: bool) -> Zones {
        let names = ["Recovery", "Endurance", "Tempo", "Below threshold", "Threshold", "Above threshold", "Maximum"];
        let shares =
            if ride { [0.0, 0.81, 0.90, 0.94, 1.0, 1.03, 1.06] } else { [0.0, 0.85, 0.90, 0.95, 1.0, 1.03, 1.06] };
        Zones::new(System::HeartThreshold, &names, shares.map(|s| (s * threshold).round()))
    }

    /// Friel's running zones, turned from pace into speed: 129 % of the threshold pace is 1/1.29 of
    /// its speed.
    pub fn pace(threshold: f64) -> Zones {
        let names = ["Recovery", "Endurance", "Tempo", "Below threshold", "Threshold", "Intervals", "Sprint"];
        let shares = [f64::INFINITY, 1.29, 1.14, 1.06, 1.0, 0.97, 0.90];
        Zones::new(System::Pace, &names, shares.map(|s| threshold / s))
    }

    /// Coggan's levels, published by Allen and Coggan.
    pub fn power(threshold: f64) -> Zones {
        let names =
            ["Active recovery", "Endurance", "Tempo", "Threshold", "VO₂ max", "Anaerobic capacity", "Neuromuscular"];
        let shares = [0.0, 0.56, 0.76, 0.91, 1.06, 1.21, 1.51];
        Zones::new(System::Power, &names, shares.map(|s| (s * threshold).round()))
    }

    /// `None` when the limits do not rise.
    pub fn own(limits: &[f64]) -> Option<Zones> {
        if limits.is_empty() || limits.len() > 10 || !limits.windows(2).all(|w| w[0] < w[1]) {
            return None;
        }
        let names: Vec<String> = (1..=limits.len()).map(|i| say!("Zone {i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        Some(Zones::new(System::Own, &names, limits.iter().copied()))
    }

    /// The best heart-rate zones for what is known: those set by hand, by threshold only when it was
    /// entered, then by reserve, then by maximum. Rides use the values for rides when there are any.
    pub fn heart(athlete: &Athlete, sport: Sport) -> Option<Zones> {
        let athlete = athlete.in_sport(sport);
        if let Some(own) = athlete.own_heart.and_then(|l| Zones::own(&l)) {
            return Some(own);
        }
        if let Some(t) = athlete.threshold_heart {
            return Some(Zones::heart_by_threshold(t, sport.is_ride()));
        }
        let max = athlete.max_heart()?.value;
        Some(match athlete.rest_heart() {
            Some(rest) if max > rest + 20.0 => Zones::heart_by_reserve(rest, max),
            _ => Zones::heart_by_max(max),
        })
    }

    /// The place of the zone, or nothing below the first one.
    pub fn find(&self, value: f64) -> Option<usize> {
        self.zones.iter().rposition(|z| value >= z.low)
    }

    /// Seconds in each zone. Seconds below the first zone or without a value are left out.
    pub fn time(&self, points: &[Point]) -> Vec<f64> {
        let mut out = vec![0.0; self.zones.len()];
        for pair in points.windows(2) {
            let b = &pair[1];
            let value = match self.system {
                System::Pace => b.speed.map(f64::from),
                System::Power => b.power.map(f64::from),
                _ => b.heart.map(f64::from),
            };
            if let Some(i) = value.and_then(|v| self.find(v)) {
                out[i] += step_s(&pair[0], b);
            }
        }
        out
    }
}

/// How hard a minute is in the sense of the public advice on movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Intensity {
    Light,
    Moderate,
    Vigorous,
}

/// Limits of the American College of Sports Medicine (Garber et al. 2011): 40 and 60 % of the
/// reserve, or 64 and 77 % of the maximum when the resting heart rate is not known.
pub fn intensity_of_heart(athlete: &Athlete, heart: f64) -> Option<Intensity> {
    let (share, moderate, vigorous) = match athlete.reserve(heart) {
        Some(r) => (r, 0.40, 0.60),
        None => (heart / athlete.max_heart()?.value, 0.64, 0.77),
    };
    Some(level(share, moderate, vigorous))
}

fn level(value: f64, moderate: f64, vigorous: f64) -> Intensity {
    if value >= vigorous {
        Intensity::Vigorous
    } else if value >= moderate {
        Intensity::Moderate
    } else {
        Intensity::Light
    }
}

/// From speed on foot, by the energy that the ACSM equations give: 3 times rest is moderate, 6
/// times is vigorous.
pub fn intensity_of_speed(sport: Sport, speed: f64) -> Option<Intensity> {
    if !(sport.is_run() || sport.is_walk()) {
        return None;
    }
    let per_minute = speed * 60.0;
    let oxygen = if speed > 2.0 { 0.2 * per_minute } else { 0.1 * per_minute } + 3.5;
    Some(level(oxygen / 3.5, 3.0, 6.0))
}

/// Minutes that count for the weekly advice of the World Health Organization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IntensityMinutes {
    pub moderate: f64,
    pub vigorous: f64,
    /// Some came from speed or from the kind of sport, because there was no heart rate.
    pub without_heart: bool,
}

impl IntensityMinutes {
    /// A vigorous minute counts twice, as in the advice of 150 moderate or 75 vigorous minutes.
    pub fn total(&self) -> f64 {
        self.moderate + 2.0 * self.vigorous
    }

    pub fn add(&mut self, other: IntensityMinutes) {
        self.moderate += other.moderate;
        self.vigorous += other.vigorous;
        self.without_heart |= other.without_heart;
    }
}

/// What the advice asks of adults for one week.
pub const WEEKLY_ADVICE: f64 = 150.0;

/// How hard a moment is, by the heart if it is known, else by the speed or the kind of sport.
pub fn intensity(athlete: &Athlete, sport: Sport, heart: Option<f64>, speed: Option<f64>) -> Intensity {
    let by_heart = heart.and_then(|h| intensity_of_heart(athlete, h));
    let by_speed = speed.and_then(|v| intensity_of_speed(sport, v));
    match (by_heart, by_speed) {
        // A brisk walk is moderate by the energy it takes, also for a fit heart that stays calm.
        (Some(Intensity::Light), Some(Intensity::Moderate | Intensity::Vigorous)) => Intensity::Moderate,
        (Some(heart), _) => heart,
        (None, Some(speed)) => speed,
        (None, None) => level(f64::from(sport.met()), 3.0, 6.0),
    }
}

pub fn intensity_minutes(athlete: &Athlete, sport: Sport, points: &[Point]) -> IntensityMinutes {
    let mut out = IntensityMinutes::default();
    for pair in points.windows(2) {
        let b = &pair[1];
        let heart = b.heart.map(f64::from);
        let found = intensity(athlete, sport, heart, b.speed.map(f64::from));
        let minutes = step_s(&pair[0], b) / 60.0;
        match found {
            Intensity::Light => continue,
            Intensity::Moderate => out.moderate += minutes,
            Intensity::Vigorous => out.vigorous += minutes,
        }
        out.without_heart |= heart.and_then(|h| intensity_of_heart(athlete, h)).is_none() && minutes > 0.0;
    }
    out
}

/// For an activity without points, such as one entered by hand.
pub fn intensity_minutes_by_sport(sport: Sport, moving_s: f64, speed: Option<f64>) -> IntensityMinutes {
    let found = speed.and_then(|v| intensity_of_speed(sport, v)).unwrap_or(level(f64::from(sport.met()), 3.0, 6.0));
    let minutes = moving_s / 60.0;
    IntensityMinutes {
        moderate: if found == Intensity::Moderate { minutes } else { 0.0 },
        vigorous: if found == Intensity::Vigorous { minutes } else { 0.0 },
        without_heart: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::steady;

    fn athlete() -> Athlete {
        Athlete { age: Some(40.0), rest_heart: Some(60.0), ..Athlete::default() }
    }

    #[test]
    fn zones_follow_their_method() {
        let lows = |z: &Zones| z.zones.iter().map(|z| z.low.round() as i64).collect::<Vec<_>>();
        assert_eq!(lows(&Zones::heart_by_max(180.0)), [90, 108, 126, 144, 162]);
        assert_eq!(lows(&Zones::heart_by_reserve(60.0, 180.0)), [120, 132, 144, 156, 168]);
        assert_eq!(lows(&Zones::heart_by_threshold(170.0, false)), [0, 145, 153, 162, 170, 175, 180]);
        assert_eq!(lows(&Zones::power(250.0)), [0, 140, 190, 228, 265, 303, 378]);
        let pace = Zones::pace(4.0);
        assert_eq!((pace.find(3.0), pace.find(4.0), pace.find(5.0)), (Some(0), Some(4), Some(6)));
        assert_eq!(Zones::heart(&athlete(), Sport::Run).unwrap().system, System::HeartReserve);
        assert_eq!(Zones::heart(&Athlete::default(), Sport::Run), None);
        assert_eq!(Zones::own(&[100.0, 90.0]), None);
        assert_eq!(Zones::own(&[100.0, 120.0]).unwrap().zones[1].name, "Zone 2");
    }

    #[test]
    fn rides_have_their_own_heart_zones() {
        let low = |a: &Athlete, sport| Zones::heart(a, sport).unwrap().zones[1].low;
        let run = Athlete { threshold_heart: Some(170.0), ..athlete() };
        assert_eq!((low(&run, Sport::Run), low(&run, Sport::Ride)), (145.0, 138.0));
        let ride = Athlete { ride_threshold_heart: Some(160.0), ..run };
        assert_eq!((low(&ride, Sport::Run), low(&ride, Sport::Ride)), (145.0, 130.0));
        let most = Athlete { ride_max_heart: Some(170.0), ..run };
        assert_eq!((low(&most, Sport::Run), low(&most, Sport::Ride)), (145.0, 126.0));
        let own = Athlete { ride_own_heart: Some([90.0, 111.0, 130.0, 150.0, 165.0]), ..ride };
        assert_eq!((low(&own, Sport::Walk), low(&own, Sport::Ride)), (145.0, 111.0));
    }

    #[test]
    fn zones_join_without_holes() {
        for z in
            [Zones::heart_by_max(183.0), Zones::pace(3.3), Zones::power(211.0), Zones::heart_by_threshold(167.0, true)]
        {
            assert!(z.zones.windows(2).all(|w| w[0].high == Some(w[1].low) && w[0].low < w[1].low), "{z:?}");
            assert_eq!(z.zones.last().unwrap().high, None);
        }
    }

    #[test]
    fn time_in_zones_adds_up() {
        let mut points = steady(600, 3.0, Some(135));
        points[301..].iter_mut().for_each(|p| p.heart = Some(170));
        let time = Zones::heart(&athlete(), Sport::Run).unwrap().time(&points);
        assert_eq!(time, [0.0, 300.0, 0.0, 0.0, 300.0]);
    }

    #[test]
    fn a_vigorous_minute_counts_twice() {
        let a = athlete();
        let easy = intensity_minutes(&a, Sport::Walk, &steady(600, 1.5, Some(115)));
        let hard = intensity_minutes(&a, Sport::Run, &steady(600, 3.0, Some(150)));
        assert_eq!((easy.total().round(), hard.total().round()), (10.0, 20.0));
        assert!(!hard.without_heart);
        let stroll = intensity_minutes(&a, Sport::Walk, &steady(600, 0.8, None));
        let brisk = intensity_minutes(&a, Sport::Walk, &steady(600, 1.6, None));
        assert_eq!((stroll.total(), brisk.total().round(), brisk.without_heart), (0.0, 10.0, true));
        let calm = intensity_minutes(&a, Sport::Walk, &steady(600, 1.6, Some(90)));
        assert_eq!((calm.moderate.round(), calm.vigorous, calm.without_heart), (10.0, 0.0, false));
        assert_eq!(intensity_minutes_by_sport(Sport::Yoga, 3600.0, None).total(), 0.0);
        assert_eq!(intensity_minutes_by_sport(Sport::Hiit, 600.0, None).total(), 20.0);
    }
}
