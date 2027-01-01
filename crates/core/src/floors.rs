// SPDX-License-Identifier: Apache-2.0
//! Floors climbed, from the air pressure and the steps of the phone. A floor is three metres up on
//! foot. Lifts, cars and the weather are left out.

use crate::geo::height_from_pressure;
use serde::{Deserialize, Serialize};

/// Metres of one floor.
pub const FLOOR: f64 = 3.0;
/// Fewer steps than this for a floor were a lift, an escalator or a car.
const STEPS: f64 = 7.0;
/// After this long without a step, in milliseconds, the pressure moves only by the weather.
const STILL: i64 = 45_000;
/// Slower than this for one floor, in milliseconds, is a gentle hill or the weather.
const SLOW: i64 = 180_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Mark {
    ms: i64,
    height: f64,
    steps: f64,
}

/// Counts while the phone is carried. Give it a value every second or so.
#[derive(Clone, Debug, Default)]
pub struct Counter {
    smooth: Option<f64>,
    low: Option<Mark>,
    last_step: Option<(i64, f64)>,
    pub floors: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Climbed {
    pub ms: i64,
    pub floors: u32,
}

impl Counter {
    /// `steps` is the running count of the step sensor.
    pub fn add(&mut self, ms: i64, hpa: f64, steps: f64) -> Option<Climbed> {
        if !(300.0..=1100.0).contains(&hpa) || !steps.is_finite() {
            return None;
        }
        let raw = height_from_pressure(hpa);
        let smooth = self.smooth.map_or(raw, |s| if (raw - s).abs() > 30.0 { raw } else { s + (raw - s) * 0.3 });
        self.smooth = Some(smooth);
        let here = Mark { ms, height: smooth, steps };
        let since = match self.last_step {
            // The count begins again at zero when the phone was restarted.
            Some((at, n)) if n == steps => ms - at,
            _ => {
                self.last_step = Some((ms, steps));
                0
            }
        };
        let low = match self.low {
            Some(l) if smooth >= l.height && since < STILL && steps >= l.steps && ms - l.ms < SLOW => l,
            _ => {
                self.low = Some(here);
                return None;
            }
        };
        let floors = ((smooth - low.height) / FLOOR).floor();
        if floors < 1.0 {
            return None;
        }
        let on_foot = steps - low.steps >= STEPS * floors;
        self.low = Some(Mark { height: low.height + floors * FLOOR, ..here });
        if !on_foot {
            self.low = Some(here);
            return None;
        }
        self.floors += floors as u32;
        Some(Climbed { ms, floors: floors as u32 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hpa(height: f64) -> f64 {
        1013.25 * (1.0 - height / 44_330.0f64).powf(1.0 / 0.190_263)
    }

    /// Goes up `rise` metres in `seconds` with that many steps.
    fn climb(c: &mut Counter, at: &mut (i64, f64, f64), seconds: i64, rise: f64, steps: f64) {
        for i in 0..seconds {
            at.0 += 1000;
            at.1 += rise / seconds as f64;
            at.2 += steps / seconds as f64;
            // A sensor wavers by about 0.2 m.
            let noise = ((i * 7919) % 5) as f64 * 0.1 - 0.2;
            c.add(at.0, hpa(at.1 + noise), at.2.floor());
        }
    }

    #[test]
    fn stairs_count_and_lifts_do_not() {
        let mut c = Counter::default();
        let mut at = (0, 100.0, 0.0);
        climb(&mut c, &mut at, 60, 0.0, 80.0);
        climb(&mut c, &mut at, 60, 12.4, 72.0);
        climb(&mut c, &mut at, 20, 0.0, 20.0);
        assert!((3..=4).contains(&c.floors), "{}", c.floors);
        let before = c.floors;
        climb(&mut c, &mut at, 60, 0.0, 0.0);
        climb(&mut c, &mut at, 25, 24.0, 0.0);
        climb(&mut c, &mut at, 60, 0.0, 60.0);
        assert_eq!(c.floors, before, "a lift");
        climb(&mut c, &mut at, 60, -12.0, 80.0);
        assert_eq!(c.floors, before, "downstairs");
    }

    #[test]
    fn weather_and_nonsense_do_not_count() {
        let mut c = Counter::default();
        let mut at = (0, 100.0, 0.0);
        // A storm comes: 30 m in six hours while somebody walks about on the flat.
        climb(&mut c, &mut at, 6 * 3600, 30.0, 9000.0);
        assert_eq!(c.floors, 0);
        c.add(at.0 + 1000, 0.0, 9001.0);
        c.add(at.0 + 2000, f64::NAN, 9001.0);
        c.add(at.0 + 3000, hpa(400.0), 9002.0);
        assert!(c.floors < 2);
    }
}
