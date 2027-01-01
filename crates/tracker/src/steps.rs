// SPDX-License-Identifier: Apache-2.0
//! Steps from the acceleration, for phones that have no step sensor.

/// So many regular steps in a row, before the first one counts. A hand that takes the phone out of
/// a pocket makes fewer.
const FIRST: u32 = 6;
/// The quickest and the slowest step, in seconds.
const QUICKEST_S: f64 = 0.24;
const SLOWEST_S: f64 = 1.4;
/// The weakest swing that can be a step, in metres per second squared.
const LEAST: f64 = 0.5;

#[derive(Clone, Debug, Default)]
pub struct Paces {
    last_s: Option<f64>,
    /// The mean strength of the acceleration, about the pull of the earth.
    mean: f64,
    swing: f64,
    /// The size of the swings so far.
    size: f64,
    high: bool,
    step_s: f64,
    /// The mean time between two steps, and how many steps in a row had about that time.
    each_s: f64,
    row: u32,
}

impl Paces {
    /// A reading in metres per second squared, with gravity, and its time in seconds. Gives back
    /// how many steps became certain with it.
    pub fn feel(&mut self, at_s: f64, a: [f64; 3]) -> u32 {
        let strength = a.iter().map(|v| v * v).sum::<f64>().sqrt();
        if !strength.is_finite() || !at_s.is_finite() {
            return 0;
        }
        let dt = match self.last_s {
            Some(before) if at_s <= before => return 0,
            Some(before) if at_s - before < 1.0 => at_s - before,
            _ => {
                *self = Paces { last_s: Some(at_s), mean: strength, ..Paces::default() };
                return 0;
            }
        };
        self.last_s = Some(at_s);
        self.mean += (strength - self.mean) * dt / (dt + 1.0);
        self.swing += (strength - self.mean - self.swing) * dt / (dt + 0.06);
        self.size *= 1.0 - dt / (dt + 3.0);
        let enough = (self.size * 0.35).max(LEAST);
        if self.swing > enough {
            self.high = true;
            self.size = self.size.max(self.swing);
        } else if self.high && self.swing < 0.0 {
            self.high = false;
            return self.step(at_s);
        }
        0
    }

    fn step(&mut self, at_s: f64) -> u32 {
        let each = at_s - self.step_s;
        // The second swing of one and the same step.
        if each < QUICKEST_S.max(self.each_s * 0.45) {
            return 0;
        }
        self.step_s = at_s;
        if each > SLOWEST_S {
            (self.row, self.each_s) = (1, 0.0);
            return 0;
        }
        if self.each_s > 0.0 && (each - self.each_s).abs() > self.each_s * 0.45 {
            (self.row, self.each_s) = (2, each);
            return 0;
        }
        self.each_s = if self.each_s > 0.0 { self.each_s + (each - self.each_s) * 0.25 } else { each };
        self.row += 1;
        match self.row {
            n if n < FIRST => 0,
            FIRST => FIRST,
            _ => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn noise(i: usize, size: f64) -> f64 {
        ((i * 7919 % 211) as f64 / 105.0 - 1.0) * size
    }

    /// `rate` steps a second for `seconds`, seen with `hz` readings a second.
    fn goes(rate: f64, strong: f64, seconds: f64, hz: f64) -> u32 {
        let mut p = Paces::default();
        (0..(seconds * hz) as usize)
            .map(|i| {
                let t = i as f64 / hz;
                let w = TAU * rate * t;
                let up = 9.81 + strong * (w.sin() + 0.4 * (2.0 * w + 0.6).sin() + 0.25 * (w / 2.0).sin());
                p.feel(t, [up * 0.3 + noise(i, 0.3), up * 0.9 + noise(i + 5, 0.3), up * 0.316])
            })
            .sum()
    }

    #[test]
    fn a_walk_and_a_run() {
        for (rate, strong) in [(1.6, 1.6), (1.9, 2.6), (2.5, 6.0), (2.8, 8.0), (3.1, 11.0)] {
            for hz in [25.0, 50.0, 100.0] {
                let (is, should) = (f64::from(goes(rate, strong, 60.0, hz)), rate * 60.0);
                assert!((is - should).abs() <= should * 0.03, "{rate} a second at {hz} Hz: {is} of {should}");
            }
        }
    }

    #[test]
    fn a_lying_or_shaken_phone_takes_no_steps() {
        assert_eq!(goes(1.9, 0.0, 60.0, 50.0), 0);
        let mut p = Paces::default();
        let all: u32 = (0..3000)
            .map(|i| {
                let t = f64::from(i) / 50.0;
                // A push every 2.3 seconds, as in a car on a bad road.
                let up = 9.81 + if t % 2.3 < 0.2 { 4.0 } else { 0.0 };
                p.feel(t, [0.0, 0.0, up])
            })
            .sum();
        assert_eq!(all, 0);
    }

    #[test]
    fn a_gap_begins_anew() {
        let mut p = Paces::default();
        assert_eq!(p.feel(1.0, [0.0, 0.0, 9.8]), 0);
        assert_eq!(p.feel(9.0, [0.0, 0.0, 19.8]), 0);
        assert_eq!(p.feel(8.0, [0.0, 0.0, f64::NAN]), 0);
    }
}
