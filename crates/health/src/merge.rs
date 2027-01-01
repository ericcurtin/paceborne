// SPDX-License-Identifier: Apache-2.0
//! The same walk can arrive from the phone, a tracker and another app. For sums, the day is cut
//! into quarters of an hour, and in each of them only the best source counts.

use crate::{counter, Kind, Reading};
use std::collections::{BTreeMap, BTreeSet};

pub const SLOT: i64 = 15 * 60_000;

/// A share of a sum in one quarter of an hour.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub start_ms: i64,
    pub value: f64,
    pub origin: String,
}

/// The one name that stands for all origins of the phone.
pub const PHONE: &str = "android";

/// Where the steps come from that the phone itself counts. Health Connect has changed the name over
/// the years, and the newest one ends in a long id of the device.
pub fn is_phone(origin: &str) -> bool {
    matches!(
        origin,
        PHONE
            | "com.google.android.healthconnect.controller"
            | "com.android.healthconnect.controller"
            | counter::ORIGIN
    ) || origin.strip_prefix("com.android.healthconnect.phone").is_some_and(|id| id.is_empty() || id.starts_with('.'))
}

/// The same for every origin of the phone, and any other origin as it is.
pub fn source(origin: &str) -> &str {
    if is_phone(origin) {
        PHONE
    } else {
        origin
    }
}

/// The place of an origin in `order`. The others follow, and last of all the phone, because it
/// lies on the table while a tracker is on the wrist.
pub fn rank(order: &[String], origin: &str) -> (usize, bool) {
    let place = order.iter().position(|o| source(o) == source(origin));
    place.map_or((order.len(), is_phone(origin)), |i| (i, false))
}

/// The slots between two times. `order` names origins from the best to the last; others follow, the
/// one that saw most of the time first. The app keeps what earlier months came to, so a change here
/// needs a higher `VERSION` in its `daily/past.rs`.
pub fn slots(readings: &[Reading], kind: Kind, from_ms: i64, to_ms: i64, order: &[String]) -> Vec<Slot> {
    let mut all: BTreeMap<i64, BTreeMap<&str, f64>> = BTreeMap::new();
    let mut whole: BTreeMap<&str, f64> = BTreeMap::new();
    let here = |r: &&Reading| r.kind == kind && r.end_ms >= from_ms && r.start_ms < to_ms && kind.is_possible(r.value);
    let (mine, others): (Vec<_>, Vec<_>) = readings.iter().filter(here).partition(|r| r.origin == counter::ORIGIN);
    // The app asks the step sensor only now and then, so its steps lie spread over a longer time than they
    // were made in. Beside a source that saw the same walk they would count again in the quarters around it.
    let quarters = |r: &Reading| r.start_ms.div_euclid(SLOT)..=(r.end_ms - 1).max(r.start_ms).div_euclid(SLOT);
    let seen: BTreeSet<i64> = match mine.as_slice() {
        [] => BTreeSet::new(),
        _ => others.iter().filter(|r| r.value > 0.0).flat_map(|r| quarters(r)).collect(),
    };
    let alone = |r: &&Reading| seen.range(quarters(r)).next().is_none();
    for r in others.iter().copied().chain(mine.into_iter().filter(alone)) {
        let length = (r.end_ms - r.start_ms).max(1) as f64;
        let mut at = r.start_ms;
        loop {
            let slot = at.div_euclid(SLOT) * SLOT;
            let end = (slot + SLOT).min(r.end_ms.max(r.start_ms + 1));
            if at >= from_ms && at < to_ms {
                let part = r.value * (end - at) as f64 / length;
                *all.entry(slot).or_default().entry(&r.origin).or_default() += part;
                *whole.entry(&r.origin).or_default() += part;
            }
            at = end;
            if at >= r.end_ms {
                break;
            }
        }
    }
    let amount = |origin: &str| whole.get(origin).copied().unwrap_or(0.0);
    all.into_iter()
        .filter_map(|(start_ms, by)| {
            let best = by.into_iter().filter(|(_, v)| *v > 0.0).min_by(|a, b| {
                (rank(order, a.0), amount(b.0)).partial_cmp(&(rank(order, b.0), amount(a.0))).unwrap()
            })?;
            Some(Slot { start_ms, value: best.1, origin: best.0.to_string() })
        })
        .collect()
}

/// A sum and the origins that it is made of, the largest share first.
pub fn total(slots: &[Slot]) -> (f64, Vec<String>) {
    let mut shares: BTreeMap<&str, f64> = BTreeMap::new();
    for s in slots {
        *shares.entry(&s.origin).or_default() += s.value;
    }
    let mut origins: Vec<(&str, f64)> = shares.into_iter().collect();
    origins.sort_by(|a, b| b.1.total_cmp(&a.1));
    (slots.iter().map(|s| s.value).sum(), origins.into_iter().map(|o| o.0.to_string()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(origin: &str, start_min: i64, end_min: i64, value: f64) -> Reading {
        Reading {
            kind: Kind::Steps,
            start_ms: start_min * 60_000,
            end_ms: end_min * 60_000,
            value,
            value2: None,
            source: "health-connect".into(),
            origin: origin.into(),
            device: String::new(),
            record: String::new(),
        }
    }

    #[test]
    fn a_walk_seen_by_three_counts_once() {
        let order = ["tracker".to_string(), "phone".to_string()];
        let all = [
            // The tracker saw the walk, the phone too, and an app wrote it as one block.
            steps("tracker", 60, 75, 1500.0),
            steps("tracker", 75, 90, 1500.0),
            steps("phone", 60, 90, 2700.0),
            steps("app", 60, 90, 3100.0),
            // Later the tracker was on the charger.
            steps("phone", 120, 135, 800.0),
        ];
        let slots = slots(&all, Kind::Steps, 0, 24 * 3_600_000, &order);
        let (sum, origins) = total(&slots);
        assert_eq!((sum.round(), origins), (3800.0, vec!["tracker".to_string(), "phone".to_string()]));
        // The other way round, when somebody trusts the phone more.
        let order = ["phone".to_string(), "tracker".to_string()];
        assert_eq!(total(&super::slots(&all, Kind::Steps, 0, 24 * 3_600_000, &order)).0.round(), 3500.0);
    }

    #[test]
    fn unknown_sources_are_ranked_by_how_much_they_saw() {
        let all = [steps("a", 0, 15, 100.0), steps("b", 0, 15, 90.0), steps("b", 15, 60, 900.0)];
        let (sum, _) = total(&slots(&all, Kind::Steps, 0, 3_600_000, &[]));
        assert_eq!(sum.round(), 990.0);
    }

    #[test]
    fn a_tracker_comes_before_the_phone() {
        let all = [
            steps("android", 0, 15, 500.0),
            steps("tracker", 0, 15, 420.0),
            // The tracker lay on its charger.
            steps("android", 15, 45, 1400.0),
        ];
        let (sum, origins) = total(&slots(&all, Kind::Steps, 0, 3_600_000, &[]));
        assert_eq!((sum.round(), origins), (1820.0, vec!["android".to_string(), "tracker".to_string()]));
        // Whoever puts the phone first is believed.
        let order = ["android".to_string()];
        assert_eq!(total(&slots(&all, Kind::Steps, 0, 3_600_000, &order)).0.round(), 1900.0);
    }

    /// A made-up id.
    const LONG: &str = "com.android.healthconnect.phone.0123456789abcdef0123456789abcdef";

    #[test]
    fn every_name_of_the_phone_is_the_phone() {
        for origin in [LONG, "com.android.healthconnect.phone", "android", counter::ORIGIN] {
            assert!(is_phone(origin), "{origin}");
            assert_eq!(source(origin), PHONE);
        }
        for origin in ["com.android.healthconnect.phonebook", "com.android.healthconnect", "com.maker.phone.1", ""] {
            assert!(!is_phone(origin), "{origin}");
            assert_eq!(source(origin), origin);
        }
    }

    #[test]
    fn a_phone_with_a_long_id_does_not_win_over_the_tracker() {
        let all = [
            steps(LONG, 0, 15, 500.0),
            steps("com.maker", 0, 15, 420.0),
            // The app's own look at the step sensor, over the same walk and the time around it.
            steps(counter::ORIGIN, 0, 40, 1900.0),
            // The tracker lay on its charger, and the system wrote the walk under two names.
            steps(LONG, 15, 30, 700.0),
            steps("android", 15, 30, 690.0),
        ];
        let sum = |order: &[&str]| {
            let order: Vec<String> = order.iter().map(|o| o.to_string()).collect();
            total(&slots(&all, Kind::Steps, 0, 3_600_000, &order))
        };
        assert_eq!(sum(&[]), (1120.0, vec![LONG.to_string(), "com.maker".to_string()]));
        // An order from before the phone had this name still counts.
        assert_eq!(sum(&["com.maker", "android"]).0, 1120.0);
        assert_eq!(sum(&["android", "com.maker"]).0, 1200.0);
    }

    #[test]
    fn the_step_sensor_fills_what_nobody_else_saw() {
        let all = [
            steps("android", 20, 28, 900.0),
            // The same walk, and more steps before and after it.
            steps(counter::ORIGIN, 10, 35, 1000.0),
            steps(counter::ORIGIN, 60, 75, 400.0),
        ];
        let (sum, _) = total(&slots(&all, Kind::Steps, 0, 2 * 3_600_000, &[]));
        assert_eq!(sum.round(), 1300.0);
    }

    #[test]
    fn a_record_over_midnight_is_shared() {
        let day = 24 * 60;
        let all = [steps("a", day - 30, day + 30, 600.0)];
        let ms = day * 60_000;
        assert_eq!(total(&slots(&all, Kind::Steps, 0, ms, &[])).0.round(), 300.0);
        assert_eq!(total(&slots(&all, Kind::Steps, ms, 2 * ms, &[])).0.round(), 300.0);
    }
}
