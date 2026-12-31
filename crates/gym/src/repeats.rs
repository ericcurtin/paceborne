// SPDX-License-Identifier: Apache-2.0
//! Counts repetitions from the movement of the phone. A count can be wrong, so the app lets the
//! person correct it.
//!
//! Where the body goes up and down, the acceleration along gravity swings once below and once above
//! its rest in each repetition. Where the body or the thigh turns, the direction of gravity seen by
//! the phone turns away and comes back.

/// Where the phone is during the exercise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Chest,
    Pocket,
}

impl Place {
    pub fn text(self) -> &'static str {
        match self {
            Place::Chest => "Hold the phone against your chest.",
            Place::Pocket => "Put the phone into a tight trouser pocket.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// Up and down.
    Lift,
    /// Out and back around a joint.
    Turn,
}

/// Exercises whose repetitions move the phone enough to be counted.
fn moves(key: &str) -> Option<(Place, Way)> {
    Some(match key {
        "chair-squat" | "squat" | "split-squat" => (Place::Chest, Way::Lift),
        "push-up" | "knee-push-up" | "pull-up" | "dip" | "step-up" | "squat-jump" => (Place::Pocket, Way::Lift),
        "sit-up" | "crunch" => (Place::Chest, Way::Turn),
        "bridge" | "one-leg-bridge" | "side-leg-raise" | "leg-lower" => (Place::Pocket, Way::Turn),
        _ => return None,
    })
}

/// Where to have the phone, for an exercise that can be counted.
pub fn place(key: &str) -> Option<Place> {
    moves(key).map(|m| m.0)
}

/// Seconds without movement before the first repetition. They tell how the phone is held.
const STILL_S: f64 = 0.8;
/// Metres per second squared by which a phone in a resting hand may move.
const STILL: f64 = 0.7;
/// No repetition is quicker, in seconds.
const QUICKEST_S: f64 = 0.7;
/// The least swing of a slow repetition, in metres per second squared.
const LEAST: f64 = 0.3;
/// The least turn, in degrees.
const LEAST_TURN: f64 = 16.0;

type Vector = [f64; 3];

fn dot(a: Vector, b: Vector) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn length(a: Vector) -> f64 {
    dot(a, a).sqrt()
}

/// Moves `old` towards `new`, with the time constant `tau` in seconds.
fn ease(old: Vector, new: Vector, dt: f64, tau: f64) -> Vector {
    let k = dt / (dt + tau);
    std::array::from_fn(|i| old[i] + (new[i] - old[i]) * k)
}

#[derive(Clone, Debug)]
pub struct Counter {
    way: Way,
    last_s: Option<f64>,
    smooth: Vector,
    /// How the phone is held at rest, as soon as that is known.
    rest: Option<Vector>,
    still_since: f64,
    still_at: Vector,
    /// Below the rest or turned away, so the next way back counts.
    armed: bool,
    /// Above the rest after that.
    high: bool,
    /// The size of the swings so far, or the end of the turn that runs.
    size: f64,
    counted: Vec<f64>,
}

impl Counter {
    pub fn new(key: &str) -> Option<Counter> {
        let (_, way) = moves(key)?;
        Some(Counter {
            way,
            last_s: None,
            smooth: [0.0; 3],
            rest: None,
            still_since: 0.0,
            still_at: [0.0; 3],
            armed: false,
            high: false,
            size: 0.0,
            counted: Vec::new(),
        })
    }

    /// The person was still for a moment, so the next movement counts.
    pub fn is_ready(&self) -> bool {
        self.rest.is_some()
    }

    pub fn count(&self) -> u32 {
        self.counted.len() as u32
    }

    /// Without what the phone felt when it was taken in the hand at the end.
    pub fn count_before(&self, seconds: f64) -> u32 {
        let end = self.last_s.unwrap_or(0.0) - seconds;
        self.counted.iter().filter(|t| **t <= end).count() as u32
    }

    /// A reading of the acceleration with gravity, in metres per second squared, and its time in seconds.
    pub fn feel(&mut self, at_s: f64, a: [f64; 3]) {
        if !a.iter().all(|v| v.is_finite()) || !at_s.is_finite() {
            return;
        }
        let Some(before) = self.last_s else {
            (self.last_s, self.smooth, self.still_at, self.still_since) = (Some(at_s), a, a, at_s);
            return;
        };
        let dt = at_s - before;
        if dt <= 0.0 {
            return;
        }
        self.last_s = Some(at_s);
        // After a gap the old values say nothing about now.
        if dt > 1.0 {
            (self.smooth, self.still_at, self.still_since) = (a, a, at_s);
            (self.armed, self.high) = (false, false);
            return;
        }
        self.smooth = ease(self.smooth, a, dt, if self.way == Way::Lift { 0.12 } else { 0.2 });
        let Some(rest) = self.rest else {
            let off: Vector = std::array::from_fn(|i| self.smooth[i] - self.still_at[i]);
            if length(off) > STILL {
                (self.still_at, self.still_since) = (self.smooth, at_s);
            } else if at_s - self.still_since >= STILL_S && length(self.smooth) > 5.0 {
                self.rest = Some(self.smooth);
            }
            return;
        };
        match self.way {
            Way::Lift => {
                self.rest = Some(ease(rest, a, dt, 8.0));
                self.lift(at_s, dot(self.smooth, rest) / length(rest) - length(rest));
            }
            Way::Turn => {
                let cos = dot(self.smooth, rest) / (length(self.smooth) * length(rest)).max(1e-9);
                self.turn(at_s, cos.clamp(-1.0, 1.0).acos().to_degrees());
            }
        }
    }

    fn lift(&mut self, at_s: f64, up: f64) {
        let least = (self.size * 0.35).clamp(LEAST, 2.5);
        if !self.high && up < -least {
            self.armed = true;
        } else if self.armed && up > least {
            self.high = true;
            self.size = if self.size == 0.0 { up } else { self.size.max(up) };
        }
        if self.high && up < least / 3.0 {
            (self.armed, self.high) = (false, false);
            // Slowly forgets one very strong swing.
            self.size *= 0.9;
            self.add(at_s);
        }
    }

    fn turn(&mut self, at_s: f64, degrees: f64) {
        if self.armed {
            self.size = self.size.max(degrees);
            if degrees < self.size * 0.5 {
                (self.armed, self.size) = (false, degrees);
                self.add(at_s);
            }
        } else {
            self.size = self.size.min(degrees);
            if degrees > self.size + LEAST_TURN {
                (self.armed, self.size) = (true, degrees);
            }
        }
    }

    fn add(&mut self, at_s: f64) {
        if self.counted.last().is_none_or(|t| at_s - t >= QUICKEST_S) {
            self.counted.push(at_s);
        }
    }
}

/// A movement for the sample data: two still seconds, then one repetition after the other.
pub fn made_up(key: &str, at_s: f64) -> [f64; 3] {
    let (each, inside) = (2.4, (at_s - 2.0).max(0.0) % 2.4);
    let share = (std::f64::consts::TAU * inside / each).cos();
    match moves(key) {
        Some((_, Way::Turn)) => {
            let angle = (1.0 - share) * 0.5;
            [0.0, 9.81 * angle.sin(), 9.81 * angle.cos()]
        }
        _ => [0.0, 0.0, if at_s < 2.0 { 9.81 } else { 9.81 - 1.4 * share }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{PI, TAU};

    const G: f64 = 9.81;
    const RATE: f64 = 50.0;

    /// A little noise that is the same in each run.
    fn noise(i: usize, size: f64) -> f64 {
        ((i * 7919 % 211) as f64 / 105.0 - 1.0) * size
    }

    /// Two still seconds, then the phone goes `depth` metres down and up in `each` seconds, with a
    /// pause at the top.
    fn lift(key: &str, n: usize, each: f64, pause: f64, depth: f64) -> Counter {
        let mut c = Counter::new(key).unwrap();
        let all = 2.0 + n as f64 * (each + pause) + 1.0;
        for i in 0..(all * RATE) as usize {
            let t = i as f64 / RATE;
            let inside = (t - 2.0).rem_euclid(each + pause);
            let moves = t >= 2.0 && t < 2.0 + n as f64 * (each + pause) && inside < each;
            let w = TAU / each;
            let up = if moves { -depth / 2.0 * w * w * (w * inside).cos() } else { 0.0 };
            // Held at an angle, as nobody holds it straight.
            let total = G + up;
            c.feel(t, [total * 0.3 + noise(i, 0.25), total * 0.9 + noise(i + 5, 0.25), total * 0.316]);
        }
        c
    }

    /// The same with a turn of `degrees` and back.
    fn turn(key: &str, n: usize, each: f64, pause: f64, degrees: f64, home: f64) -> Counter {
        let mut c = Counter::new(key).unwrap();
        let all = 2.0 + n as f64 * (each + pause) + 1.0;
        for i in 0..(all * RATE) as usize {
            let t = i as f64 / RATE;
            let inside = (t - 2.0).rem_euclid(each + pause);
            let done = ((t - 2.0) / (each + pause)).floor();
            let share = if t < 2.0 || done >= n as f64 || inside >= each {
                0.0
            } else {
                (1.0 - (TAU * inside / each).cos()) / 2.0
            };
            let low = if t >= 2.0 + each / 2.0 { home } else { 0.0 };
            let angle = (low + (degrees - low) * share) * PI / 180.0;
            c.feel(t, [noise(i, 0.3), G * angle.sin() + noise(i + 3, 0.3), G * angle.cos()]);
        }
        c
    }

    #[test]
    fn squats_are_counted_quick_and_slow() {
        for (each, pause) in [(1.4, 0.0), (2.0, 0.0), (2.6, 0.3), (3.5, 0.0), (3.0, 2.0)] {
            let c = lift("squat", 12, each, pause, 0.45);
            assert!((11..=13).contains(&c.count()), "{each} s: {}", c.count());
        }
    }

    #[test]
    fn push_ups_move_less() {
        for each in [1.2, 1.8, 2.4] {
            let c = lift("push-up", 15, each, 0.2, 0.22);
            assert!((14..=16).contains(&c.count()), "{each} s: {}", c.count());
        }
    }

    #[test]
    fn sit_ups_and_bridges_are_counted_by_the_turn() {
        for (key, degrees, each, pause) in [
            ("sit-up", 75.0, 3.0, 0.0),
            ("crunch", 30.0, 1.6, 0.2),
            ("bridge", 35.0, 2.5, 0.5),
            ("sit-up", 100.0, 2.0, 0.0),
        ] {
            let c = turn(key, 10, each, pause, degrees, 0.0);
            assert_eq!(c.count(), 10, "{key} {degrees} in {each} s");
        }
    }

    #[test]
    fn coming_back_only_part_of_the_way_still_counts() {
        assert_eq!(turn("sit-up", 10, 2.4, 0.0, 80.0, 15.0).count(), 10);
    }

    #[test]
    fn nothing_is_counted_at_rest() {
        assert_eq!(lift("squat", 0, 2.0, 40.0, 0.0).count(), 0);
        assert_eq!(turn("crunch", 0, 2.0, 40.0, 0.0, 0.0).count(), 0);
    }

    #[test]
    fn nothing_counts_before_a_still_moment() {
        let mut c = Counter::new("sit-up").unwrap();
        for i in 0..500 {
            let t = i as f64 / RATE;
            let angle = (t * 3.0).sin();
            c.feel(t, [0.0, G * angle.sin(), G * angle.cos()]);
        }
        assert!(!c.is_ready());
        assert_eq!(c.count(), 0);
    }

    #[test]
    fn the_last_moment_can_be_left_out() {
        let c = lift("squat", 5, 2.0, 0.0, 0.45);
        assert!(c.count_before(3.0) < c.count());
        assert_eq!(c.count_before(0.0), c.count());
    }

    #[test]
    fn the_sample_moves_so_that_it_is_counted() {
        for key in ["squat", "bridge"] {
            let mut c = Counter::new(key).unwrap();
            for i in 0..1300 {
                let at = f64::from(i) / 50.0;
                c.feel(at, made_up(key, at));
            }
            assert!((9..=10).contains(&c.count()), "{key}: {}", c.count());
        }
    }

    #[test]
    fn every_counted_exercise_exists_and_has_repetitions() {
        let counted: Vec<_> = crate::all().filter(|e| place(e.key).is_some()).collect();
        assert_eq!(counted.len(), 15);
        assert!(Counter::new("plank").is_none());
    }
}
