// SPDX-License-Identifier: Apache-2.0
//! Two values that may go together, such as the training of a day and the sleep after it.

use crate::{
    stats::{mean, median, variance},
    Missing, Numbers,
};
use chrono::Days;
use paceborne_core::units::counted;
use paceborne_words::say;
use serde::Serialize;

/// The second value on days with little of the first and on days with much of it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Pair {
    /// Days with more than this count as much.
    pub split: f64,
    pub little: f64,
    pub much: f64,
    pub difference: f64,
    pub low: f64,
    pub high: f64,
    /// Days with little and with much.
    pub days: (usize, usize),
    /// The range does not hold zero.
    pub sure: bool,
}

/// Days that each half needs.
pub const LEAST: usize = 10;

/// Days with more than the middle of `x` against the others. `y` is read `after` days later. Several
/// pairs are looked at together, so the range is a wider one that holds 99 of 100 cases.
pub fn pair(x: &Numbers, y: &Numbers, after: u64) -> Result<Pair, Missing> {
    let both: Vec<(f64, f64)> =
        x.iter().filter_map(|(day, v)| Some((*v, *y.get(&(*day + Days::new(after)))?))).collect();
    let split = median(&both.iter().map(|p| p.0).collect::<Vec<_>>()).unwrap_or_default();
    let half = |much: bool| both.iter().filter(|p| (p.0 > split) == much).map(|p| p.1).collect::<Vec<f64>>();
    let (a, b) = (half(false), half(true));
    if a.len().min(b.len()) < LEAST {
        return Err(Missing::new(
            "Comparison",
            say!(
                "{} both values. At least {} with a difference between them are needed.",
                counted(both.len(), "day has", "days have"),
                2 * LEAST
            ),
        ));
    }
    let (ma, mb) = (mean(&a).unwrap_or_default(), mean(&b).unwrap_or_default());
    let error = |v: &[f64]| variance(v).unwrap_or_default() / v.len() as f64;
    let (ea, eb) = (error(&a), error(&b));
    let free = a.len().min(b.len()) as f64 - 1.0;
    // The 99.5 % point of Student's distribution, to about one per cent from nine on.
    let reach = (2.576 + 5.7 / free) * (ea + eb).sqrt();
    let difference = mb - ma;
    let (low, high) = (difference - reach, difference + reach);
    Ok(Pair {
        split,
        little: ma,
        much: mb,
        difference,
        low,
        high,
        days: (a.len(), b.len()),
        sure: low > 0.0 || high < 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::tests::date;

    fn noise(i: u64) -> f64 {
        let x = (i.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5bd1_e995).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        (x >> 40) as f64 / f64::from(1 << 23) - 1.0
    }

    fn row(n: u64, f: impl Fn(u64) -> f64) -> Numbers {
        (0..n).map(|i| (date("2026-01-01") + Days::new(i), f(i))).collect()
    }

    #[test]
    fn finds_what_follows_a_day_later() {
        let load = row(60, |i| if i % 3 == 0 { 100.0 } else { 0.0 });
        let sleep = row(61, |i| 420.0 + noise(i) * 20.0 + if i % 3 == 1 { 40.0 } else { 0.0 });
        let p = pair(&load, &sleep, 1).unwrap();
        assert!(p.sure && (p.difference - 40.0).abs() < 10.0 && p.days == (40, 20), "{p:?}");
        assert!(!pair(&load, &sleep, 0).unwrap().sure || pair(&load, &sleep, 0).unwrap().difference < 0.0);
    }

    #[test]
    fn chance_is_seldom_called_sure() {
        let sure = (0..100u64)
            .filter(|k| {
                pair(&row(60, |i| noise(i + k * 977)), &row(60, |i| noise(i + 500_000 + k * 311)), 0).unwrap().sure
            })
            .count();
        assert!(sure <= 4, "{sure} of 100");
    }

    #[test]
    fn too_few_days_have_a_reason() {
        let few = pair(&row(12, |i| i as f64), &row(12, |i| i as f64), 0).unwrap_err();
        assert!(few.why.contains("12 days"), "{few:?}");
        assert!(pair(&row(90, |_| 1.0), &row(90, noise), 0).is_err(), "nothing to compare");
    }
}
