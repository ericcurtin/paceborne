// SPDX-License-Identifier: Apache-2.0
//! Whether somebody could have been so fast on their own strength. It finds cars, motors and wrong positions, but only
//! where they beat the best of the world: a motor that helps a slow rider looks like a good rider.

use paceborne_core::Sport;

/// Metres and seconds of about the best that men ran.
const RUNS: [(f64, f64); 8] = [
    (100.0, 9.58),
    (400.0, 43.0),
    (800.0, 100.9),
    (1500.0, 206.0),
    (5000.0, 755.0),
    (10_000.0, 1571.0),
    (42_195.0, 7235.0),
    (100_000.0, 21_935.0),
];
/// Seconds and watts for each kilogram of the best riders, after the power profile by A. Coggan.
const RIDES: [(f64, f64); 4] = [(5.0, 24.0), (60.0, 11.5), (300.0, 7.6), (3600.0, 6.4)];
/// Best values are beaten one day, and lengths and times from positions are a little off.
const SPARE: f64 = 1.15;

/// Between the entries as on paper with two logarithmic scales, and past the ends as at the end.
fn between(table: &[(f64, f64)], x: f64) -> f64 {
    let i = table.partition_point(|l| l.0 < x);
    if i == 0 {
        return table[0].1;
    }
    let Some(&(x1, y1)) = table.get(i) else { return table[i - 1].1 };
    let (x0, y0) = table[i - 1];
    y0 * (y1 / y0).powf((x / x0).ln() / (x1 / x0).ln())
}

/// `rise` is how much higher the end is than the start, in metres. Below zero it goes down.
pub fn possible(sport: Sport, meters: f64, rise: f64, seconds: f64) -> bool {
    if !(meters > 0.0 && seconds > 0.0) || meters / seconds > f64::from(sport.top_speed()) {
        return false;
    }
    let downhill = rise < -0.01 * meters;
    if sport.is_run() || sport.is_walk() {
        let length = meters.clamp(RUNS[0].0, RUNS[7].0);
        let best = length / between(&RUNS, length);
        let help = if downhill { 1.3 } else { SPARE };
        // The best climb about 2000 m in an hour, for half an hour.
        return meters / seconds <= best * help && (rise < 100.0 || rise / seconds * 3600.0 <= 2000.0 * SPARE);
    }
    if sport.is_ride() && sport != Sport::EBike && !downhill {
        // A light rider in the slipstream of a group on good tyres, so that nobody is accused wrongly.
        let (rider, bike, speed) = (75.0, 8.0, meters / seconds);
        let weight = (rider + bike) * 9.81;
        let watts = weight * (rise + 0.003 * meters) / seconds + 0.5 * 1.2 * 0.2 * speed.powi(3);
        return watts / rider <= between(&RIDES, seconds) * SPARE;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_of_the_world_pass() {
        for (meters, seconds) in RUNS {
            assert!(possible(Sport::TrackRun, meters, 0.0, seconds), "{meters}");
        }
        // Alpe d'Huez in 36:40, and a kilometre of a sprint in a big group.
        assert!(possible(Sport::Ride, 13_800.0, 1071.0, 2200.0));
        assert!(possible(Sport::Ride, 1000.0, 0.0, 60.0));
        assert!(possible(Sport::Ride, 5000.0, -400.0, 230.0));
        assert!(possible(Sport::TrailRun, 1900.0, 1000.0, 1728.0));
    }

    #[test]
    fn cars_and_motors_do_not() {
        assert!(!possible(Sport::Run, 5000.0, 0.0, 600.0));
        assert!(!possible(Sport::Run, 1000.0, 0.0, 60.0));
        assert!(!possible(Sport::Ride, 5000.0, 0.0, 240.0));
        assert!(!possible(Sport::Ride, 3000.0, 240.0, 300.0));
        assert!(!possible(Sport::TrailRun, 3000.0, 600.0, 900.0));
        assert!(!possible(Sport::Run, 0.0, 0.0, 0.0));
    }

    #[test]
    fn a_table_is_read_in_between() {
        assert_eq!(between(&RIDES, 1.0), 24.0);
        assert_eq!(between(&RIDES, 9000.0), 6.4);
        assert!((7.6..11.5).contains(&between(&RIDES, 120.0)));
    }
}
