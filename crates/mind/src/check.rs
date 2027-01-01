// SPDX-License-Identifier: Apache-2.0
//! What the heart did in a quiet time. It needs a chest strap or a tracker that sends live values.

use paceborne_health::{Figure, Missing};
use paceborne_words::say;
use serde::Serialize;

/// The variability from the times between beats in milliseconds: the root of the mean square of
/// the differences between neighbours (Task Force 1996, Circulation 93:1043-1065). Beats that are
/// more than a fifth off the one before are left out, and at least a minute of good beats is needed.
pub fn variability(beats: &[f64]) -> Figure {
    let refuse = |why: String| Figure::none("spot-variability", "ms", vec![Missing::new("Beats of the heart", why)]);
    let good = |b: f64| (300.0..=2000.0).contains(&b);
    let pairs = beats.windows(2).filter(|w| good(w[0]) && good(w[1]) && (w[1] - w[0]).abs() <= 0.2 * w[0]);
    let squares: Vec<f64> = pairs.map(|w| (w[1] - w[0]).powi(2)).collect();
    let time: f64 = beats.iter().filter(|b| good(**b)).sum::<f64>() / 1000.0;
    if time < 60.0 {
        return refuse(say!("{time:.0} seconds were measured, 60 are needed."));
    }
    if squares.len() * 10 < beats.len().saturating_sub(1) * 8 {
        return refuse("too many of them could not be measured. Sit still and check the strap.".into());
    }
    let mean = squares.iter().sum::<f64>() / squares.len() as f64;
    Figure::new("spot-variability", mean.sqrt().round(), "ms")
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Effect {
    /// Beats a minute in the first and in the last minute.
    pub before: f64,
    pub after: f64,
    pub lowest: f64,
    pub text: String,
}

/// The heart rate over a quiet time, from seconds and beats a minute. Nothing without two whole
/// minutes that are well filled.
pub fn effect(heart: &[(f64, f64)]) -> Option<Effect> {
    let good: Vec<(f64, f64)> = heart.iter().copied().filter(|h| (30.0..=230.0).contains(&h.1)).collect();
    let (from, to) = (good.first()?.0, good.last()?.0);
    if to - from < 120.0 {
        return None;
    }
    let mean = |a: f64, b: f64| {
        let list: Vec<f64> = good.iter().filter(|h| (a..=b).contains(&h.0)).map(|h| h.1).collect();
        (list.len() >= 10).then(|| list.iter().sum::<f64>() / list.len() as f64)
    };
    let (before, after) = (mean(from, from + 60.0)?, mean(to - 60.0, to)?);
    let lowest = good.iter().map(|h| h.1).fold(f64::MAX, f64::min);
    let change = after.round() - before.round();
    let text = match change {
        c if c <= -3.0 => say!("Your heart beats {:.0} times a minute less than at the start.", -c),
        c if c >= 3.0 => "Your heart beats a little faster than at the start. That happens, and it does not mean that you did it wrong.".into(),
        _ => "Your heart rate stayed about the same.".into(),
    };
    Some(Effect { before, after, lowest, text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variability_of_even_and_broken_beats() {
        let beats: Vec<f64> = (0..80).map(|i| if i % 2 == 0 { 980.0 } else { 1020.0 }).collect();
        assert_eq!(variability(&beats).value, Some(40.0));
        let mut one = beats.clone();
        one[40] = 1900.0;
        assert_eq!(variability(&one).value, Some(40.0));
        assert!(variability(&beats[..40]).value.is_none());
        let broken: Vec<f64> = (0..200).map(|i| if i % 2 == 0 { 500.0 } else { 1000.0 }).collect();
        assert!(variability(&broken).missing[0].why.starts_with("too many"));
    }

    #[test]
    fn tells_the_effect_without_praise() {
        let line = |from: f64, to: f64| {
            (0..300).map(|s| (f64::from(s), from + (to - from) * f64::from(s) / 300.0)).collect::<Vec<_>>()
        };
        let e = effect(&line(80.0, 66.0)).unwrap();
        assert!(e.text.contains("times a minute less") && e.before > e.after);
        assert_eq!(effect(&line(70.0, 70.0)).unwrap().text, "Your heart rate stayed about the same.");
        assert!(effect(&line(60.0, 80.0)).unwrap().text.contains("does not mean"));
        assert!(effect(&line(60.0, 80.0)[..100]).is_none());
    }
}
