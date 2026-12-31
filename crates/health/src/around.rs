// SPDX-License-Identifier: Apache-2.0
//! The heart rate before and after a quiet exercise.

use crate::Reading;
use std::collections::BTreeMap;

/// So many minutes on each side are looked at.
pub const MINUTES: i64 = 10;
/// A single value on one side can be anything.
const LEAST: usize = 2;

/// The mean heart rate in the ten minutes before `from_ms` and after `to_ms`. Both sides have to come from the
/// same source, because two devices rarely agree.
pub fn around(readings: &[Reading], from_ms: i64, to_ms: i64) -> Option<(f64, f64)> {
    let span = MINUTES * 60_000;
    let mut sides: BTreeMap<&str, [Vec<f64>; 2]> = BTreeMap::new();
    for r in readings.iter().filter(|r| r.value.is_finite()) {
        let side = match r.start_ms {
            t if t >= from_ms - span && t < from_ms => 0,
            t if t >= to_ms && t < to_ms + span => 1,
            _ => continue,
        };
        sides.entry(&r.origin).or_default()[side].push(r.value);
    }
    let [before, after] = sides
        .into_values()
        .filter(|s| s.iter().all(|v| v.len() >= LEAST))
        .max_by_key(|s| s[0].len().min(s[1].len()))?;
    let mean = |v: Vec<f64>| v.iter().sum::<f64>() / v.len() as f64;
    Some((mean(before), mean(after)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    fn all(list: &[(i64, f64, &str)]) -> Vec<Reading> {
        let one = |(minute, value, origin): &(i64, f64, &str)| Reading {
            kind: Kind::Heart,
            start_ms: minute * 60_000,
            end_ms: minute * 60_000,
            value: *value,
            value2: None,
            source: "file".into(),
            origin: (*origin).into(),
            device: String::new(),
            record: String::new(),
        };
        list.iter().map(one).collect()
    }

    #[test]
    fn compares_the_two_sides() {
        let list = all(&[
            (5, 99.0, "a"),
            (12, 70.0, "a"),
            (18, 74.0, "a"),
            (22, 50.0, "a"),
            (25, 64.0, "a"),
            (30, 66.0, "a"),
            (35, 90.0, "a"),
        ]);
        assert_eq!(around(&list, 20 * 60_000, 25 * 60_000), Some((72.0, 65.0)));
    }

    #[test]
    fn does_not_mix_sources_or_guess() {
        let list = all(&[(12, 70.0, "a"), (18, 74.0, "a"), (26, 64.0, "b"), (30, 66.0, "b"), (31, 66.0, "a")]);
        assert_eq!(around(&list, 20 * 60_000, 25 * 60_000), None);
        assert_eq!(around(&[], 0, 1), None);
    }
}
