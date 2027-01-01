// SPDX-License-Identifier: Apache-2.0
//! Snoring from the loudness and colour of the sound. A frame holds two numbers for a tenth of a
//! second and nothing that could be heard again. The samples are gone as soon as they are measured.

use crate::{stats::quantile, Missing};
use serde::{Deserialize, Serialize};

/// A tenth of a second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// Loudness against the loudest that the microphone can take, in decibels, so below zero.
    pub level: f32,
    /// The share of the power between 60 and 800 Hz, 0 to 1. Snoring is a low sound.
    pub low: f32,
}

pub const FRAME_MS: i64 = 100;

impl Frame {
    /// A microphone that works always has some noise. Nothing at all comes from one that is switched off or
    /// that another app uses.
    pub fn heard(&self) -> bool {
        self.level > -119.0
    }
}

/// Measures samples between -1 and 1. Nothing is kept.
pub fn measure(samples: &[f32], rate: u32) -> Frame {
    if samples.is_empty() || rate == 0 {
        return Frame { level: -120.0, low: 0.0 };
    }
    // Two simple filters after each other: the high one takes rumble away, the low one keeps the voice band.
    let dt = 1.0 / rate as f32;
    let rc = |hz: f32| 1.0 / (std::f32::consts::TAU * hz);
    let (up, down) = (rc(60.0) / (rc(60.0) + dt), dt / (rc(800.0) + dt));
    let (mut high, mut before, mut low1, mut low2) = (0.0f32, samples[0], 0.0f32, 0.0f32);
    let (mut all, mut part) = (0.0f64, 0.0f64);
    for &s in samples {
        let s = if s.is_finite() { s } else { 0.0 };
        high = up * (high + s - before);
        before = s;
        low1 += down * (high - low1);
        low2 += down * (low1 - low2);
        all += f64::from(high * high);
        part += f64::from(low2 * low2);
    }
    let power = all / samples.len() as f64;
    Frame { level: (10.0 * (power + 1e-12).log10()) as f32, low: (part / all.max(1e-12)).min(1.0) as f32 }
}

/// A time with snoring.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Episode {
    pub from_ms: i64,
    pub to_ms: i64,
    /// Single snores.
    pub snores: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Night {
    pub episodes: Vec<Episode>,
    /// Minutes that hold snoring.
    pub snoring_min: f64,
    pub measured_min: f64,
    /// How far the loudest snore was above the quiet of the room, in decibels.
    pub loudest: f64,
    /// Short sounds that were not snoring.
    pub other: u32,
}

/// A sound that stands out from the room.
struct Burst {
    from: usize,
    to: usize,
    peak: f32,
    low: f32,
}

/// Above the quiet of the room by this many decibels.
const STANDS_OUT: f32 = 8.0;
const LOW: f32 = 0.45;

fn bursts(frames: &[Frame]) -> Vec<Burst> {
    let mut out: Vec<Burst> = Vec::new();
    // The quiet of the room can change in the night, when a heater starts for example, so it is taken from every two minutes.
    const BLOCK: usize = 1200;
    for (b, block) in frames.chunks(BLOCK).enumerate() {
        let levels: Vec<f64> = block.iter().filter(|f| f.heard()).map(|f| f64::from(f.level)).collect();
        let Some(quiet) = quantile(&levels, 0.2).map(|q| q as f32) else { continue };
        for (i, f) in block.iter().enumerate().filter(|(_, f)| f.level > quiet + STANDS_OUT) {
            let at = b * BLOCK + i;
            match out.last_mut() {
                // Holes of a fifth of a second belong to the sound.
                Some(last) if at - last.to <= 2 => {
                    last.to = at + 1;
                    last.peak = last.peak.max(f.level - quiet);
                    last.low += f.low;
                }
                _ => out.push(Burst { from: at, to: at + 1, peak: f.level - quiet, low: f.low }),
            }
        }
    }
    out
}

/// Looks for low sounds of 0.3 to 3 seconds that come back with the breath, every 2 to 8 seconds, at
/// least four in a row. `from_ms` is the time of the first frame.
pub fn find(frames: &[Frame], from_ms: i64) -> Result<Night, Missing> {
    let minutes = |n: usize| n as f64 * FRAME_MS as f64 / 60_000.0;
    let measured_min = minutes(frames.iter().filter(|f| f.heard()).count());
    if minutes(frames.len()) < 5.0 {
        return Err(Missing::new("Snoring", "less than five minutes of sound were measured."));
    }
    if measured_min < 5.0 {
        return Err(Missing::new("Snoring", "the microphone gave no sound. Another app may be using it."));
    }
    let all = bursts(frames);
    let like = |b: &Burst| (3..=30).contains(&(b.to - b.from)) && b.low / (b.to - b.from) as f32 >= LOW;
    let mut night = Night { measured_min, ..Night::default() };
    let mut run: Vec<&Burst> = Vec::new();
    let mut found: Vec<Vec<&Burst>> = Vec::new();
    for b in all.iter().filter(|b| like(b)) {
        // One breath without a sound is allowed, so the gap may be twice as long.
        let fits = run.last().is_some_and(|l| (20..=100).contains(&(b.from - l.from)));
        if !fits && run.len() >= 4 {
            found.push(std::mem::take(&mut run));
        } else if !fits {
            run.clear();
        }
        run.push(b);
    }
    if run.len() >= 4 {
        found.push(run);
    }
    let snores: usize = found.iter().map(Vec::len).sum();
    night.other = (all.len() - snores) as u32;
    let ms = |frame: usize| from_ms + frame as i64 * FRAME_MS;
    for list in found {
        night.loudest = list.iter().map(|b| f64::from(b.peak)).fold(night.loudest, f64::max);
        let (from, to) = (ms(list[0].from), ms(list[list.len() - 1].to));
        match night.episodes.last_mut() {
            Some(e) if from - e.to_ms < 120_000 => {
                e.to_ms = to;
                e.snores += list.len() as u32;
            }
            _ => night.episodes.push(Episode { from_ms: from, to_ms: to, snores: list.len() as u32 }),
        }
    }
    night.snoring_min = night.episodes.iter().map(|e| (e.to_ms - e.from_ms) as f64 / 60_000.0).sum();
    Ok(night)
}

pub const DOCTOR: &str = "Snoring alone is common and mostly harmless. Talk to a doctor if somebody notices that your breath \
stops in the night, if you wake up gasping, or if you are very sleepy by day. This app cannot tell whether your breath stops.";

#[cfg(test)]
mod tests {
    use super::*;

    /// Quiet room with a level around -60 dB.
    fn room(minutes: usize) -> Vec<Frame> {
        (0..minutes * 600).map(|i| Frame { level: -60.0 + ((i * 7919) % 5) as f32 * 0.4, low: 0.3 }).collect()
    }

    fn add(frames: &mut [Frame], at: usize, length: usize, level: f32, low: f32) {
        frames[at..at + length].iter_mut().for_each(|f| *f = Frame { level, low });
    }

    #[test]
    fn finds_snoring_with_the_breath() {
        let mut f = room(60);
        // Ten minutes from minute 20 on, a snore every four seconds, one breath without.
        (0..150).filter(|i| i % 9 != 8).for_each(|i| add(&mut f, 12_000 + i * 40, 12, -38.0, 0.8));
        let n = find(&f, 1_000_000).unwrap();
        assert_eq!(n.episodes.len(), 1);
        assert!((n.snoring_min - 10.0).abs() < 0.3 && (20.0..24.0).contains(&n.loudest), "{n:?}");
        assert_eq!(n.episodes[0].from_ms, 1_000_000 + 1_200_000);
        assert_eq!((n.episodes[0].snores, n.other), (134, 0));
    }

    #[test]
    fn finds_snoring_after_the_room_got_louder() {
        let mut f = room(60);
        // A fan starts at minute 23 and hides nothing: the snores are still 18 dB above it.
        f[13_800..].iter_mut().for_each(|f| f.level += 20.0);
        (0..90).for_each(|i| add(&mut f, 14_400 + i * 40, 12, -22.0, 0.8));
        let n = find(&f, 0).unwrap();
        assert!((n.snoring_min - 6.0).abs() < 0.3 && (16.0..20.0).contains(&n.loudest), "{n:?}");
    }

    #[test]
    fn talk_cars_and_coughs_are_not_snoring() {
        let mut f = room(60);
        // Speech is brighter, a car is longer, coughs have no beat.
        (0..100).for_each(|i| add(&mut f, 3000 + i * 25, 9, -35.0, 0.2));
        add(&mut f, 9000, 200, -40.0, 0.9);
        [15_000, 15_150, 17_000, 21_000].iter().for_each(|at| add(&mut f, *at, 5, -30.0, 0.7));
        let n = find(&f, 0).unwrap();
        assert_eq!((n.episodes.len(), n.snoring_min), (0, 0.0));
        assert!(n.other >= 5);
        assert!(find(&room(2), 0).is_err());
        let mut off = vec![Frame { level: -120.0, low: 0.0 }; 6000];
        // The blip of a microphone that is switched on.
        off[0].level = -84.0;
        assert!(find(&off, 0).is_err());
        // Switched off for half an hour: only the rest counts.
        f[18_000..].iter_mut().for_each(|f| f.level = -120.0);
        assert_eq!(find(&f, 0).unwrap().measured_min, 30.0);
    }

    #[test]
    fn measures_low_and_high_sound() {
        let tone = |hz: f32, size: f32| -> Vec<f32> {
            (0..1600).map(|i| size * (i as f32 / 16_000.0 * hz * std::f32::consts::TAU).sin()).collect()
        };
        let (low, high) = (measure(&tone(200.0, 0.1), 16_000), measure(&tone(4000.0, 0.1), 16_000));
        assert!(low.low > 0.6 && high.low < 0.1, "{low:?} {high:?}");
        assert!((low.level + 23.0).abs() < 1.5 && (high.level + 23.0).abs() < 1.5, "{low:?} {high:?}");
        assert!(measure(&tone(200.0, 0.01), 16_000).level < low.level - 15.0);
        assert_eq!(measure(&[], 16_000).level, -120.0);
    }
}
