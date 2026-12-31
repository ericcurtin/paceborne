// SPDX-License-Identifier: Apache-2.0
//! Pulse from a finger on the camera and breathing from the movement of the chest. Both look for
//! the time after which the picture repeats itself. Estimates, not the values of a medical device.

/// How long each one takes, in seconds.
pub const PULSE_S: f64 = 30.0;
pub const BREATH_S: f64 = 60.0;

const RATE: f64 = 30.0;

/// Beats a minute out of (seconds, brightness). `None` when no steady beat is in it.
pub fn pulse(light: &[(f64, f64)]) -> Option<f64> {
    let even = smooth(&level(&even(light, RATE), 1.2), 0.1);
    steady(&even, 10.0, 2.0, (40.0, 200.0), 0.5, 5, 0.12)
}

/// Breaths a minute out of (seconds, how far the chest moved since the picture before).
pub fn breaths(moves: &[(f64, f64)]) -> Option<f64> {
    let even = smooth(&level(&even(&place(moves), RATE), 12.0), 0.7);
    steady(&even, 30.0, 5.0, (5.0, 40.0), 0.55, 4, 0.15)
}

/// The beat of the last `seconds`, for the eye. A beat goes up.
pub fn wave(light: &[(f64, f64)], seconds: f64) -> Vec<f64> {
    smooth(&level(&even(last(light, seconds), RATE), 1.2), 0.1).into_iter().map(|v| -v).collect()
}

/// How the chest went up and down in the last `seconds`, for the eye.
pub fn rise(moves: &[(f64, f64)], seconds: f64) -> Vec<f64> {
    let place = place(last(moves, seconds));
    smooth(&level(&even(&place, 10.0), 4.0), 0.3).into_iter().map(|v| -v).collect()
}

fn last(points: &[(f64, f64)], seconds: f64) -> &[(f64, f64)] {
    let end = points.last().map_or(0.0, |p| p.0);
    &points[points.partition_point(|p| p.0 < end - seconds)..]
}

/// Where the chest is, from how far it moved each time.
fn place(moves: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut at = 0.0;
    let add = |(t, m): &(f64, f64)| {
        at += m;
        (*t, at)
    };
    moves.iter().map(add).collect()
}

/// Whether the picture is that of a finger with the lamp behind it: red, and the same all over.
/// `red` and `blue` are the colour parts of the camera, 128 is none.
pub fn is_finger(red: f64, blue: f64, grid: &[u8]) -> bool {
    let (Some(low), Some(high)) = (grid.iter().min(), grid.iter().max()) else { return false };
    red > 150.0 && blue < 128.0 && high - low < 140
}

/// How many rows the picture moved down between two pictures of `width` columns. The part of the
/// change that a small shift of the whole explains.
pub fn shift(before: &[u8], after: &[u8], width: usize) -> Option<f64> {
    if width == 0 || before.len() != after.len() || before.len() < width * 3 {
        return None;
    }
    let (mut both, mut slope) = (0.0, 0.0);
    for i in width..before.len() - width {
        let down = (f64::from(before[i + width]) - f64::from(before[i - width])) / 2.0;
        both += down * (f64::from(before[i]) - f64::from(after[i]));
        slope += down * down;
    }
    // A picture without edges says nothing.
    (slope > before.len() as f64).then(|| (both / slope).clamp(-1.5, 1.5))
}

/// The same signal with a value at every step of time.
fn even(points: &[(f64, f64)], rate: f64) -> Vec<f64> {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return Vec::new() };
    let mut i = 0;
    (0..((last.0 - first.0).clamp(0.0, 600.0) * rate) as usize)
        .map(|n| {
            let t = first.0 + n as f64 / rate;
            while i + 2 < points.len() && points[i + 1].0 <= t {
                i += 1;
            }
            let (a, b) = (points[i], points[(i + 1).min(points.len() - 1)]);
            let part = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
            a.1 + (b.1 - a.1) * part
        })
        .collect()
}

/// The mean of the values up to `seconds` / 2 away.
fn smooth(values: &[f64], seconds: f64) -> Vec<f64> {
    let half = ((seconds * RATE / 2.0).round() as usize).max(1);
    let mut sums = vec![0.0];
    for v in values {
        sums.push(sums[sums.len() - 1] + v);
    }
    (0..values.len())
        .map(|i| {
            let (from, to) = (i.saturating_sub(half), (i + half + 1).min(values.len()));
            (sums[to] - sums[from]) / (to - from) as f64
        })
        .collect()
}

/// Without what changes more slowly than `seconds`.
fn level(values: &[f64], seconds: f64) -> Vec<f64> {
    values.iter().zip(smooth(values, seconds)).map(|(v, slow)| v - slow).collect()
}

/// The rate that most pieces of the signal agree on.
fn steady(
    signal: &[f64],
    piece: f64,
    step: f64,
    range: (f64, f64),
    least: f64,
    pieces: usize,
    apart: f64,
) -> Option<f64> {
    let (piece, step) = ((piece * RATE) as usize, (step * RATE) as usize);
    let mut rates: Vec<f64> = signal.windows(piece).step_by(step).filter_map(|w| repeats(w, range, least)).collect();
    rates.sort_by(f64::total_cmp);
    let middle = *rates.get(rates.len() / 2)?;
    let close = rates.iter().filter(|r| (*r - middle).abs() <= middle * apart).count();
    let all = signal.len().saturating_sub(piece) / step + 1;
    (close >= pieces && close * 3 >= all * 2).then_some(middle)
}

/// The rate at which one piece is most like itself, when it is at least `least` alike.
fn repeats(piece: &[f64], (low, high): (f64, f64), least: f64) -> Option<f64> {
    let mean = piece.iter().sum::<f64>() / piece.len() as f64;
    let alike = |lag: usize| {
        let (mut both, mut a, mut b) = (0.0, 0.0, 0.0);
        for (x, y) in piece.iter().zip(&piece[lag..]) {
            let (x, y) = (x - mean, y - mean);
            both += x * y;
            a += x * x;
            b += y * y;
        }
        if a * b > 0.0 {
            both / (a * b).sqrt()
        } else {
            0.0
        }
    };
    let (from, to) = ((60.0 * RATE / high) as usize, (60.0 * RATE / low) as usize);
    let to = to.min(piece.len() * 2 / 3);
    let all: Vec<f64> = (from - 1..=to + 1).map(alike).collect();
    let tops: Vec<usize> = (1..all.len() - 1).filter(|i| all[*i] > all[i - 1] && all[*i] >= all[i + 1]).collect();
    let best = tops.iter().map(|i| all[*i]).fold(0.0, f64::max);
    if best < least {
        return None;
    }
    // Two beats together are as alike as one, so the shortest good one counts.
    let i = tops.into_iter().find(|i| all[*i] >= best * 0.85)?;
    let (a, b, c) = (all[i - 1], all[i], all[i + 1]);
    let bend = a - 2.0 * b + c;
    let aside = if bend < 0.0 { (a - c) / (2.0 * bend) } else { 0.0 };
    Some(60.0 * RATE / ((from - 1 + i) as f64 + aside))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// The same numbers in every run.
    fn noise(i: usize) -> f64 {
        let mut x = i as u64 + 1;
        for _ in 0..3 {
            x = (x ^ (x >> 31)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
        (x >> 32) as f64 / f64::from(u32::MAX) * 2.0 - 1.0
    }

    /// Light through a finger: a steep rise, a second small wave, slow drift, uneven times.
    fn finger(bpm: f64, seconds: f64, rough: f64) -> Vec<(f64, f64)> {
        let mut beat = 0.0;
        let mut last = 0.0;
        (0..(seconds * 29.0) as usize)
            .map(|i| {
                let t = i as f64 / 29.0 + noise(i) * 0.006;
                beat += (t - last) * bpm / 60.0 * (1.0 + 0.04 * (t * TAU * 0.22).sin());
                last = t;
                let p = beat.fract() * TAU;
                let wave = p.cos() + 0.4 * (2.0 * p + 0.8).cos();
                (t, 120.0 + 3.0 * (t * 0.3).sin() - 0.6 * wave + rough * noise(i + 7))
            })
            .collect()
    }

    #[test]
    fn a_pulse_is_found_within_two_beats() {
        for bpm in [44.0, 58.0, 72.0, 95.0, 130.0, 178.0] {
            let found = pulse(&finger(bpm, PULSE_S, 0.4)).unwrap_or_else(|| panic!("nothing at {bpm}"));
            assert!((found - bpm).abs() < 2.0, "{bpm} came out as {found}");
        }
    }

    #[test]
    fn a_table_has_no_pulse() {
        let still: Vec<_> = (0..900).map(|i| (i as f64 / 30.0, 80.0 + noise(i))).collect();
        assert_eq!(pulse(&still), None);
        assert_eq!(pulse(&vec![(0.0, 1.0); 900]), None);
        assert_eq!(pulse(&finger(70.0, 6.0, 0.1)), None);
        assert_eq!(pulse(&[]), None);
        // Half of the time without a finger.
        let mut half = finger(70.0, 30.0, 0.2);
        half.iter_mut().skip(330).enumerate().for_each(|(i, p)| p.1 = 60.0 + 20.0 * noise(i));
        assert_eq!(pulse(&half), None);
    }

    /// A jumper with stripes that goes up and down.
    fn chest(t: f64, rate: f64) -> Vec<u8> {
        let up = 0.5 * (t * TAU * rate / 60.0).sin();
        (0..32 * 24)
            .map(|i| {
                let (x, y) = ((i % 32) as f64, (i / 32) as f64);
                let v = 120.0 + 50.0 * ((y - up) * 0.7 + x * 0.1).sin() + 2.0 * noise(i + (t * 97.0) as usize);
                v as u8
            })
            .collect()
    }

    #[test]
    fn breaths_are_counted_from_the_chest() {
        for rate in [7.0, 12.0, 16.0, 24.0] {
            let mut last = chest(0.0, rate);
            let moves: Vec<_> = (1..600)
                .map(|i| {
                    let t = i as f64 / 10.0;
                    let now = chest(t, rate);
                    let moved = shift(&last, &now, 32).unwrap();
                    last = now;
                    (t, moved)
                })
                .collect();
            let found = breaths(&moves).unwrap_or_else(|| panic!("nothing at {rate}"));
            assert!((found - rate).abs() < 0.8, "{rate} came out as {found}");
        }
    }

    #[test]
    fn a_shift_down_is_positive_and_an_empty_wall_gives_none() {
        let picture = |up: f64| -> Vec<u8> {
            (0..32 * 24).map(|i| (120.0 + 50.0 * (((i / 32) as f64 - up) * 0.6).sin()) as u8).collect()
        };
        let moved = shift(&picture(0.0), &picture(0.4), 32).unwrap();
        assert!((moved - 0.4).abs() < 0.1, "{moved}");
        assert_eq!(shift(&[90; 768], &[91; 768], 32), None);
        assert_eq!(shift(&[90; 768], &[91; 700], 32), None);
        let walks = (0..200).filter(|w| {
            let still: Vec<_> = (0..600).map(|i| (i as f64 / 10.0, noise(i + w * 1000) * 0.02)).collect();
            breaths(&still).is_some()
        });
        let count = walks.count();
        assert!(count <= 6, "{count} of 200 pictures that only shook had breaths");
    }

    #[test]
    fn the_eye_sees_the_last_seconds() {
        assert_eq!(wave(&finger(60.0, 20.0, 0.1), 5.0).len() / 10, 14);
        assert!(wave(&[], 5.0).is_empty() && rise(&[(1.0, 0.2)], 5.0).is_empty());
    }

    #[test]
    fn a_finger_is_red_all_over() {
        assert!(is_finger(210.0, 90.0, &[100, 130, 110]));
        assert!(!is_finger(130.0, 126.0, &[100, 130, 110]));
        assert!(!is_finger(210.0, 90.0, &[10, 240]));
        assert!(!is_finger(210.0, 90.0, &[]));
    }
}
