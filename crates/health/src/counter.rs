// SPDX-License-Identifier: Apache-2.0
//! The steps of the whole day from the step sensor of the phone. It counts by itself since the phone
//! was started and is asked for its number now and then, so no service has to run.

use crate::{Kind, Reading};
use serde::{Deserialize, Serialize};

/// Its `Reading::origin`.
pub const ORIGIN: &str = "paceborne-steps";

/// A record grows until it is this long, so a look every half a minute does not make many of them.
const LENGTH_MS: i64 = 10 * 60_000;
/// Nobody can say to which day older steps belong.
const LONGEST_MS: i64 = 24 * 3_600_000;
/// Nobody runs faster than this for long.
const FASTEST: f64 = 5.0 / 1000.0;

/// What the sensor shows.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub at_ms: i64,
    /// Since the phone was started.
    pub total: i64,
    pub boot_ms: i64,
    /// How often the phone was started.
    pub boots: i64,
}

/// What the sensor said last, and where the record begins that still grows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    at_ms: i64,
    pub total: i64,
    boots: i64,
    from_ms: i64,
    from_total: i64,
}

/// Takes in what the sensor shows. A record with the same start as the one before takes its place.
pub fn counted(last: Option<Count>, look: Look) -> (Count, Option<Reading>) {
    let Look { at_ms: now_ms, total, boot_ms, boots } = look;
    let anew = Count { at_ms: now_ms, total, boots, from_ms: now_ms, from_total: total };
    let Some(last) = last.filter(|l| l.at_ms <= now_ms) else { return (anew, None) };
    let (from_ms, from_total) = if boots != last.boots {
        // It began at nothing again.
        (boot_ms.max(last.at_ms), 0)
    } else if total < last.total {
        // Another phone, or the sensor was reset.
        return (anew, None);
    } else if last.total == last.from_total {
        // Nobody had moved until then.
        (last.at_ms, last.total)
    } else {
        (last.from_ms, last.from_total)
    };
    let (steps, length) = (total - from_total, now_ms - from_ms);
    if steps <= 0 || length <= 0 || length > LONGEST_MS || steps as f64 > length as f64 * FASTEST {
        return (anew, None);
    }
    let record = Reading {
        kind: Kind::Steps,
        start_ms: from_ms,
        end_ms: now_ms,
        value: steps as f64,
        value2: None,
        source: "phone".into(),
        origin: ORIGIN.into(),
        device: String::new(),
        record: String::new(),
    };
    let next = if length >= LENGTH_MS { anew } else { Count { from_ms, from_total, ..anew } };
    (next, Some(record))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;
    const BOOT: i64 = 1_000 * MIN;

    /// So many minutes after the start.
    fn look(total: i64, boots: i64, boot_ms: i64, min: i64) -> Look {
        Look { at_ms: boot_ms + min * MIN, total, boot_ms, boots }
    }

    /// The records after looks at these minutes since the phone was started.
    fn looks(all: &[(i64, i64)]) -> Vec<(i64, i64, f64)> {
        let mut last = None;
        let mut out: Vec<(i64, i64, f64)> = Vec::new();
        for (min, total) in all {
            let (next, record) = counted(last, look(*total, 1, BOOT, *min));
            last = Some(next);
            if let Some(r) = record {
                let part = ((r.start_ms - BOOT) / MIN, (r.end_ms - BOOT) / MIN, r.value);
                match out.last_mut().filter(|l| l.0 == part.0) {
                    Some(l) => *l = part,
                    None => out.push(part),
                }
            }
        }
        out
    }

    #[test]
    fn steps_between_two_looks() {
        assert!(looks(&[(60, 5000)]).is_empty(), "nobody knows when those were");
        assert_eq!(looks(&[(60, 5000), (75, 6200), (90, 6200), (105, 6500)]), [(60, 75, 1200.0), (90, 105, 300.0)]);
    }

    #[test]
    fn many_looks_make_one_record() {
        let open = [(60, 0), (61, 0), (62, 100), (63, 200), (70, 900), (72, 1100), (73, 1150)];
        assert_eq!(looks(&open), [(61, 72, 1100.0), (72, 73, 50.0)]);
    }

    #[test]
    fn after_a_restart_it_begins_at_nothing() {
        let (last, _) = counted(None, look(9000, 1, BOOT, 60));
        let boot = BOOT + 90 * MIN;
        let (next, record) = counted(Some(last), look(700, 2, boot, 20));
        let record = record.unwrap();
        assert_eq!((record.start_ms, record.value, next.total), (boot, 700.0, 700));
    }

    #[test]
    fn a_clock_set_forward_is_no_restart() {
        let (last, _) = counted(None, look(9000, 1, BOOT, 60));
        let (_, record) = counted(Some(last), look(9100, 1, BOOT + 120 * MIN, 65));
        assert_eq!(record.unwrap().value, 100.0);
    }

    #[test]
    fn what_cannot_be_is_left_out() {
        // A step counter that jumped, one that was reset, a clock that was set back and a week in a drawer.
        assert!(looks(&[(60, 0), (61, 5000)]).is_empty());
        assert!(looks(&[(60, 5000), (75, 4000)]).is_empty());
        assert!(looks(&[(60, 5000), (30, 6000)]).is_empty());
        assert!(looks(&[(60, 5000), (60 + 7 * 1440, 6000)]).is_empty());
        assert_eq!(looks(&[(60, 5000), (75, 4000), (90, 4100)]), [(75, 90, 100.0)]);
    }
}
