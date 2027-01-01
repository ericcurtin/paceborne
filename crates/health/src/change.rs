// SPDX-License-Identifier: Apache-2.0
//! How a value changes over weeks and months, and how sure that is.

use crate::{
    stats::{mean, median, variance},
    Missing, Numbers,
};
use chrono::{Days, NaiveDate};
use paceborne_core::units::counted;
use paceborne_words::say;
use serde::Serialize;

/// A steady change, with the range that holds the true one in about 95 of 100 cases.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Change {
    pub per_week: f64,
    pub low: f64,
    pub high: f64,
    /// Over the whole time, in the unit of the value.
    pub whole: f64,
    /// Days with a value.
    pub days: usize,
    pub span_days: i64,
    /// The range does not hold zero, so there is a change and not only noise.
    pub sure: bool,
}

const LEAST: usize = 10;
/// More points than this are joined first, which also keeps the work small.
const MOST: usize = 120;

/// The middle of the slopes between all pairs of days (Theil and Sen). A few wrong values do not
/// matter. Days that follow each other are alike, so the range is made wider by how alike they are.
pub fn change(days: &Numbers, from: NaiveDate, to: NaiveDate) -> Result<Change, Missing> {
    let points: Vec<(f64, f64)> =
        days.range(from..=to.max(from)).map(|(d, v)| ((*d - from).num_days() as f64, *v)).collect();
    let span = points.last().zip(points.first()).map_or(0.0, |(l, f)| l.0 - f.0);
    if points.len() < LEAST || span < 13.0 {
        return Err(Missing::new(
            "Change over time",
            say!(
                "{} a value. {LEAST} days over two weeks or more are needed.",
                counted(points.len(), "day has", "days have")
            ),
        ));
    }
    let used = thin(&points);
    let n = used.len();
    let mut slopes = Vec::with_capacity(n * (n - 1) / 2);
    for (i, a) in used.iter().enumerate() {
        slopes.extend(used[i + 1..].iter().map(|b| (b.1 - a.1) / (b.0 - a.0)));
    }
    slopes.sort_by(f64::total_cmp);
    let slope = median(&slopes).unwrap_or_default();
    let middle = median(&used.iter().map(|p| p.1 - slope * p.0).collect::<Vec<_>>()).unwrap_or_default();
    let rest: Vec<f64> = used.iter().map(|p| p.1 - slope * p.0 - middle).collect();
    let alike = likeness(&rest);
    let nf = n as f64;
    let var = nf * (nf - 1.0) * (2.0 * nf + 5.0) / 18.0 * (1.0 + alike) / (1.0 - alike);
    let reach = 1.96 * var.sqrt();
    let count = slopes.len() as f64;
    let at = |i: f64| slopes[(i.max(0.0) as usize).min(slopes.len() - 1)];
    let (low, high) = (at((count - reach) / 2.0), at((count + reach) / 2.0));
    Ok(Change {
        per_week: slope * 7.0,
        low: low * 7.0,
        high: high * 7.0,
        whole: slope * span,
        days: points.len(),
        span_days: span as i64 + 1,
        sure: low > 0.0 || high < 0.0,
    })
}

/// Joins neighbours to their middle until there are few enough points.
fn thin(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let size = points.len().div_ceil(MOST);
    points
        .chunks(size)
        .map(|c| {
            let x = c.iter().map(|p| p.0).sum::<f64>() / c.len() as f64;
            (x, median(&c.iter().map(|p| p.1).collect::<Vec<_>>()).unwrap_or_default())
        })
        .collect()
}

/// How much a value is like the one before, 0 to 0.9.
fn likeness(rest: &[f64]) -> f64 {
    let all: f64 = rest.iter().map(|r| r * r).sum();
    let pairs: f64 = rest.windows(2).map(|w| w[0] * w[1]).sum();
    if all > 0.0 {
        (pairs / all).clamp(0.0, 0.9)
    } else {
        0.0
    }
}

/// Two stretches of time against each other, such as this month and the last one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Comparison {
    pub before: f64,
    pub after: f64,
    pub difference: f64,
    pub low: f64,
    pub high: f64,
    pub sure: bool,
    /// Days with a value in each.
    pub days: (usize, usize),
}

/// The difference of the means with its range (Welch). Both ends of each stretch count.
pub fn compare(
    days: &Numbers,
    before: (NaiveDate, NaiveDate),
    after: (NaiveDate, NaiveDate),
) -> Result<Comparison, Missing> {
    let take = |(a, b): (NaiveDate, NaiveDate)| -> Vec<f64> {
        if a <= b {
            days.range(a..=b).map(|(_, v)| *v).collect()
        } else {
            Vec::new()
        }
    };
    let (x, y) = (take(before), take(after));
    let (Some(mx), Some(my), Some(vx), Some(vy)) = (mean(&x), mean(&y), variance(&x), variance(&y)) else {
        return Err(Missing::new("Comparison", "both times need at least two days with a value."));
    };
    let (ex, ey) = (vx / x.len() as f64, vy / y.len() as f64);
    let free = (ex + ey).powi(2) / (ex * ex / (x.len() - 1) as f64 + ey * ey / (y.len() - 1) as f64);
    // The 97.5 % point of Student's distribution, to about one per cent from five days on.
    let t = if free.is_finite() { 1.96 + 2.8 / free.max(1.0) } else { 1.96 };
    let reach = t * (ex + ey).sqrt();
    let difference = my - mx;
    let (low, high) = (difference - reach, difference + reach);
    let sure = (low > 0.0 || high < 0.0) && x.len().min(y.len()) >= 4;
    Ok(Comparison { before: mx, after: my, difference, low, high, sure, days: (x.len(), y.len()) })
}

/// The last `days` days against as many before them.
pub fn recent(values: &Numbers, today: NaiveDate, days: u64) -> Result<Comparison, Missing> {
    let split = today - Days::new(days);
    compare(values, (split - Days::new(days - 1), split), (split + Days::new(1), today))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::tests::date;

    /// Noise that is the same in every run.
    fn noise(i: u64) -> f64 {
        let x = (i.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5bd1_e995).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        (x >> 40) as f64 / f64::from(1 << 23) - 1.0
    }

    fn weight(days: u64, per_day: f64, size: f64) -> Numbers {
        (0..days).map(|i| (date("2026-01-01") + Days::new(i), 80.0 + per_day * i as f64 + noise(i) * size)).collect()
    }

    #[test]
    fn finds_a_steady_change_among_noise() {
        let mut days = weight(60, -0.05, 0.6);
        days.insert(date("2026-01-20"), 8.0);
        days.remove(&date("2026-02-02"));
        let c = change(&days, date("2026-01-01"), date("2026-03-01")).unwrap();
        assert!((c.per_week + 0.35).abs() < 0.08 && c.sure && c.low < c.per_week && c.per_week < c.high, "{c:?}");
        assert_eq!((c.days, c.span_days), (59, 60));
        assert!((c.whole + 2.95).abs() < 0.6);
    }

    #[test]
    fn noise_alone_is_no_change() {
        let sure = (0..20)
            .filter(|k| {
                let days: Numbers =
                    (0..60u64).map(|i| (date("2026-01-01") + Days::new(i), noise(i + k * 1000))).collect();
                change(&days, date("2026-01-01"), date("2026-03-01")).unwrap().sure
            })
            .count();
        assert!(sure <= 3, "{sure} of 20");
    }

    #[test]
    fn long_times_and_short_ones() {
        let days = weight(1500, 0.004, 1.0);
        let c = change(&days, date("2026-01-01"), date("2031-01-01")).unwrap();
        assert!((c.per_week - 0.028).abs() < 0.003 && c.sure, "{c:?}");
        assert!(change(&weight(9, 0.1, 0.1), date("2026-01-01"), date("2026-02-01")).is_err());
        assert!(change(&Numbers::new(), date("2026-01-01"), date("2025-02-01")).is_err());
    }

    #[test]
    fn compares_two_months() {
        let mut days = weight(56, 0.0, 0.5);
        days.iter_mut().skip(28).for_each(|(_, v)| *v += 2.0);
        let c = recent(&days, date("2026-02-25"), 28).unwrap();
        assert!((c.difference - 2.0).abs() < 0.3 && c.sure && c.days == (28, 28), "{c:?}");
        assert!(recent(&days, date("2027-02-25"), 28).is_err());
        let same = Numbers::from_iter((0..20u64).map(|i| (date("2026-01-01") + Days::new(i), 5.0)));
        let c = recent(&same, date("2026-01-20"), 10).unwrap();
        assert_eq!((c.difference, c.sure), (0.0, false));
    }
}
