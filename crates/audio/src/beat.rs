// SPDX-License-Identifier: Apache-2.0
//! Endless music with one beat for each step. It is put together from short sounds while it plays,
//! so its speed can follow the runner without a jump.

use crate::synth::{level, pluck, render, sine, Filter, Noise, Stereo, RATE};
use std::sync::Arc;

/// Steps a minute while nobody has counted any.
pub const USUAL: u8 = 170;
pub const RATES: std::ops::RangeInclusive<u8> = 80..=210;

/// Smaller changes of the step rate are not followed, or the music would never be even.
const CALM: f32 = 2.5;

// Half steps from A3: the lowest note of each chord, then the rest of it.
const CHORDS: [[i8; 4]; 6] =
    [[-12, 0, 3, 7], [-16, -4, 0, 3], [-9, 3, 7, 10], [-14, -2, 2, 5], [-7, 0, 5, 8], [-17, -5, -1, 2]];
/// Four chords of sixteen steps each.
const PARTS: [[usize; 4]; 4] = [[0, 1, 2, 3], [0, 4, 1, 3], [1, 3, 0, 0], [0, 1, 4, 5]];
/// For each half step of a bar the note of the chord that is plucked.
const RUNS: [[Option<u8>; 16]; 4] = {
    const O: Option<u8> = None;
    const A: Option<u8> = Some(1);
    const B: Option<u8> = Some(2);
    const C: Option<u8> = Some(3);
    [
        [A, O, O, B, O, O, C, O, O, B, O, O, A, O, B, O],
        [A, O, B, O, C, O, B, O, A, O, B, O, C, O, O, O],
        [C, O, O, O, O, O, B, O, O, O, O, O, A, O, O, O],
        [O, O, C, O, O, B, O, O, C, O, O, B, O, A, O, O],
    ]
};
const BASS: [bool; 16] = {
    const X: bool = true;
    const O: bool = false;
    [X, O, O, X, O, O, X, O, X, O, O, X, O, X, O, O]
};

struct Hit {
    sound: Arc<Stereo>,
    at: usize,
    gain: f32,
}

pub struct Beat {
    /// Set by the listener.
    fixed: Option<u8>,
    want: f32,
    rate: f32,
    /// In half steps.
    place: f64,
    half: u64,
    hits: Vec<Hit>,
    kick: Arc<Stereo>,
    clap: Arc<Stereo>,
    hat: Arc<Stereo>,
    bass: Vec<Arc<Stereo>>,
    chords: Vec<Arc<Stereo>>,
    notes: Vec<[Arc<Stereo>; 3]>,
}

fn hz(note: i8) -> f32 {
    220.0 * 2f32.powf(f32::from(note) / 12.0)
}

fn string(note: i8) -> Stereo {
    let f = hz(note);
    let side = f32::from(note.rem_euclid(5)) / 10.0 - 0.2;
    let one = |t: f32| {
        let tone = sine(f, t)
            + 0.45 * sine(f * 2.0, t) * pluck(t, 0.002, 0.12)
            + 0.2 * sine(f * 3.01, t) * pluck(t, 0.001, 0.05);
        tone * pluck(t, 0.004, 0.32)
    };
    let sound = render(1.4, |t| {
        // Two quieter repeats, one on each side.
        let (dry, left, right) = (one(t), one(t - 0.19) * 0.3, one(t - 0.31) * 0.22);
        (dry * (1.0 - side) + left, dry * (1.0 + side) + right)
    });
    level(sound, 0.16)
}

fn chord(notes: [i8; 4]) -> Stereo {
    let mut soft = [Filter::default().low(1500.0, 0.7), Filter::default().low(1500.0, 0.7)];
    let sound = render(4.5, |t| {
        let mut sides = [0.0; 2];
        for (i, note) in notes[1..].iter().enumerate() {
            let f = hz(*note);
            for (side, off) in sides.iter_mut().zip([0.997, 1.003]) {
                *side += sine(f * off, t) + 0.3 * sine(f * 2.0 * off, t + i as f32 * 0.1) + 0.12 * sine(f * 3.0, t);
            }
        }
        let shape = pluck(t, 0.09, 1.5) * ((4.5 - t) * 2.0).min(1.0);
        (soft[0].run(sides[0]) * shape, soft[1].run(sides[1]) * shape)
    });
    level(sound, 0.12)
}

fn low(note: i8) -> Stereo {
    let f = hz(note - 12);
    let sound = render(0.5, |t| {
        let x = (sine(f, t) + 0.5 * sine(f * 2.0, t) + 0.2 * sine(f * 3.0, t)) * pluck(t, 0.005, 0.18);
        (x, x)
    });
    level(sound, 0.24)
}

impl Beat {
    /// `rate`: steps a minute, or nothing to follow the runner.
    pub fn new(rate: Option<u8>) -> Beat {
        let mut noise = Noise::new(7);
        let kick = render(0.3, |t| {
            let x = (sine(1.0, 48.0 * t + 7.0 * (1.0 - (-t * 38.0).exp()))
                + 0.1 * noise.next() * pluck(t, 0.0005, 0.004))
                * pluck(t, 0.001, 0.085);
            (x, x)
        });
        let mut band = Filter::default().band(1500.0, 0.8);
        let clap = render(0.25, |t| {
            let burst = pluck(t, 0.001, 0.006) + pluck(t - 0.011, 0.001, 0.006) + pluck(t - 0.022, 0.001, 0.055);
            let x = band.run(noise.next()) * burst;
            (x, x * 0.9)
        });
        let mut high = Filter::default().high(7500.0, 0.8);
        let hat = render(0.08, |t| {
            let x = high.run(noise.next()) * pluck(t, 0.001, 0.018);
            (x * 0.8, x)
        });
        let start = f32::from(rate.unwrap_or(USUAL).clamp(*RATES.start(), *RATES.end()));
        Beat {
            fixed: rate,
            want: start,
            rate: start,
            place: 0.0,
            half: 0,
            hits: Vec::new(),
            kick: Arc::new(level(kick, 0.34)),
            clap: Arc::new(level(clap, 0.15)),
            hat: Arc::new(level(hat, 0.07)),
            bass: CHORDS.iter().map(|c| Arc::new(low(c[0]))).collect(),
            chords: CHORDS.iter().map(|c| Arc::new(chord(*c))).collect(),
            notes: CHORDS.iter().map(|c| [c[1], c[2], c[3]].map(|n| Arc::new(string(n + 12)))).collect(),
        }
    }

    /// What the runner does now. A fixed rate stays.
    pub fn follow(&mut self, steps: Option<u8>) {
        let Some(steps) = steps.filter(|s| self.fixed.is_none() && RATES.contains(s)) else { return };
        if (f32::from(steps) - self.want).abs() >= CALM {
            self.want = f32::from(steps);
        }
    }

    pub fn rate(&self) -> u8 {
        self.want.round() as u8
    }

    fn hit(&mut self, sound: &Arc<Stereo>, gain: f32) {
        self.hits.push(Hit { sound: sound.clone(), at: 0, gain });
    }

    /// Begins the sounds of the present half step.
    fn strike(&mut self) {
        let half = self.half;
        let (step, off) = (half / 2, half % 2 == 1);
        let bar = step / 8;
        let part = bar / 8;
        let chord = PARTS[(part % 4) as usize][(bar / 2 % 4) as usize];
        // The first bars are only a beat, and each part ends with a breath.
        let full = bar >= 2;
        let breath = bar % 8 == 7 && step % 8 >= 6;
        if !off {
            let kick = self.kick.clone();
            self.hit(&kick, if step.is_multiple_of(2) { 1.0 } else { 0.62 });
            if step % 4 == 2 && bar >= 1 {
                let clap = self.clap.clone();
                self.hit(&clap, 1.0);
            }
            if step.is_multiple_of(16) && full {
                let sound = self.chords[chord].clone();
                self.hit(&sound, 1.0);
            }
        } else if !breath {
            let hat = self.hat.clone();
            self.hit(&hat, if step % 4 == 3 { 1.0 } else { 0.7 });
        }
        let place = (half % 16) as usize;
        if full && !breath && BASS[place] {
            let sound = self.bass[chord].clone();
            self.hit(&sound, 1.0);
        }
        if bar >= 4 && !breath {
            if let Some(note) = RUNS[((part + bar / 4) % 4) as usize][place] {
                let sound = self.notes[chord][usize::from(note) - 1].clone();
                self.hit(&sound, if off { 0.7 } else { 1.0 });
            }
        }
    }

    pub fn frame(&mut self) -> [f32; 2] {
        if self.place >= self.half as f64 {
            self.strike();
            self.half += 1;
        }
        // Half of the way to a new rate takes about a second.
        self.rate += (self.want - self.rate) * (0.7 / RATE);
        self.place += f64::from(self.rate) * 2.0 / 60.0 / f64::from(RATE);
        let mut out = [0.0; 2];
        for hit in &mut self.hits {
            if let Some(pair) = hit.sound.get(hit.at..hit.at + 2) {
                out[0] += pair[0] * hit.gain;
                out[1] += pair[1] * hit.gain;
            }
            hit.at += 2;
        }
        self.hits.retain(|h| h.at < h.sound.len());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many steps are heard in a minute.
    fn steps(beat: &mut Beat) -> u64 {
        let before = beat.half;
        for _ in 0..(60.0 * RATE) as usize {
            beat.frame();
        }
        (beat.half - before) / 2
    }

    #[test]
    fn one_beat_for_each_step() {
        let mut beat = Beat::new(None);
        assert!(steps(&mut beat).abs_diff(170) <= 1);
        beat.follow(Some(182));
        beat.follow(Some(181));
        assert_eq!(beat.rate(), 182, "a small change is not followed");
        for _ in 0..RATE as usize * 6 {
            beat.frame();
        }
        assert!(steps(&mut beat).abs_diff(182) <= 1);
        beat.follow(Some(30));
        beat.follow(None);
        assert_eq!(beat.rate(), 182);
    }

    #[test]
    fn a_fixed_rate_stays() {
        let mut beat = Beat::new(Some(165));
        beat.follow(Some(150));
        assert_eq!(beat.rate(), 165);
        let loudest = (0..30 * RATE as usize).fold(0.0f32, |m, _| m.max(beat.frame()[0].abs()));
        assert!((0.3..1.0).contains(&loudest), "{loudest}");
    }
}
