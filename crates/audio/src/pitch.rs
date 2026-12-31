// SPDX-License-Identifier: Apache-2.0
//! Makes a recorded voice deeper or brighter, as if somebody else spoke, at the same speed.

use crate::synth::RATE;

/// Half of a piece that is moved in one go, in seconds.
const HOP: f32 = 0.015;
/// How far a piece may be moved so that its waves fit the piece before it.
const REACH: f32 = 0.008;

/// `ratio` above 1 is higher. The length stays.
pub fn shift(sound: &[f32], ratio: f32) -> Vec<f32> {
    if (ratio - 1.0).abs() < 0.01 || sound.len() < 2 {
        return sound.to_vec();
    }
    let ratio = ratio.clamp(0.5, 2.0);
    let last = sound.len() - 1;
    let quick: Vec<f32> = (0..(sound.len() as f32 / ratio) as usize)
        .map(|i| {
            let at = i as f32 * ratio;
            let (n, part) = ((at as usize).min(last), at.fract());
            sound[n] * (1.0 - part) + sound[(n + 1).min(last)] * part
        })
        .collect();
    stretch(&quick, sound.len())
}

/// Lays pieces over each other until the sound has the length `len`.
fn stretch(sound: &[f32], len: usize) -> Vec<f32> {
    let (hop, reach) = ((HOP * RATE) as usize, (REACH * RATE) as usize);
    let get = |i: usize| sound.get(i).copied().unwrap_or(0.0);
    let mut out = vec![0.0; len + 2 * hop];
    let step = sound.len() as f32 / len as f32;
    // Where the piece before would go on.
    let mut follows = 0;
    for k in 0..len.div_ceil(hop) {
        let place = (k as f32 * hop as f32 * step) as usize;
        let from = if k == 0 {
            0
        } else {
            let fit = |from: usize| -> f32 {
                let (mut same, mut power) = (0.0, 1e-6);
                for i in (0..hop).step_by(4) {
                    let x = get(from + i);
                    same += x * get(follows + i);
                    power += x * x;
                }
                same / power.sqrt()
            };
            let near = (place.saturating_sub(reach)..place + reach).step_by(4);
            near.map(|from| (from, fit(from))).fold((place, f32::MIN), |a, b| if b.1 > a.1 { b } else { a }).0
        };
        for i in 0..2 * hop {
            let rise = 0.5 - 0.5 * (std::f32::consts::PI * i as f32 / hop as f32).cos();
            // Nothing lies under the first half of the first piece.
            let weight = if k == 0 && i < hop { 1.0 } else { rise };
            out[k * hop + i] += get(from + i) * weight;
        }
        follows = from + hop;
    }
    out.truncate(len);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hertz: f32) -> Vec<f32> {
        (0..RATE as usize).map(|i| 0.5 * (std::f32::consts::TAU * hertz * i as f32 / RATE).sin()).collect()
    }

    /// Waves in a second.
    fn waves(sound: &[f32]) -> usize {
        sound.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
    }

    #[test]
    fn a_voice_gets_deeper_or_brighter_and_keeps_its_length() {
        let sound = tone(200.0);
        for ratio in [0.84, 1.16] {
            let other = shift(&sound, ratio);
            assert_eq!(other.len(), sound.len());
            assert!(waves(&other).abs_diff((200.0 * ratio) as usize) <= 4, "{ratio}: {}", waves(&other));
            let power = |s: &[f32]| s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32;
            assert!((power(&other) / power(&sound) - 1.0).abs() < 0.1, "{ratio}: {}", power(&other));
            assert!(other.iter().all(|x| x.abs() < 0.6));
        }
        assert_eq!(shift(&sound, 1.0), sound);
        assert!(shift(&[], 1.2).is_empty());
    }
}
