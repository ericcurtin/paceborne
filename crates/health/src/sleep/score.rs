// SPDX-License-Identifier: Apache-2.0
//! A score for one night, out of 100, with every part open to see.

use super::{need::Need, regular, Night};
use crate::{
    figure::{total, Part, Score},
    stats::along,
    Missing, StageKind,
};
use paceborne_words::say;

fn hours(minutes: f64) -> String {
    paceborne_core::units::duration(minutes * 60.0)
}

/// `nights` hold the time before, for the usual times. Parts that the source cannot tell are left
/// out, named, and the others count for all.
pub fn score(night: &Night, nights: &[Night], need: Need) -> Score {
    let mut parts = Vec::new();
    let mut missing = Vec::new();
    let slept = night.asleep();
    parts.push(Part::new(
        "duration",
        "Duration",
        along(&[(0.5, 0.0), (0.75, 0.5), (0.9, 0.85), (1.0, 1.0)], slept / need.minutes),
        45.0,
        say!("{} of {}", hours(slept), hours(need.minutes)),
    ));
    match regular::off_usual(nights, night) {
        Some(off) => parts.push(Part::new(
            "regularity",
            "Usual times",
            along(&[(20.0, 1.0), (60.0, 0.7), (150.0, 0.0)], off),
            20.0,
            say!("{} from your usual times", hours(off)),
        )),
        None => missing.push(Missing::new("Usual times", "five nights in the two weeks before are needed.")),
    }
    match (night.efficiency(), night.awake_after(), night.wakings()) {
        (Some(e), Some(awake), Some(times)) => {
            parts.push(Part::new(
                "efficiency",
                "Time in bed asleep",
                along(&[(0.60, 0.0), (0.75, 0.4), (0.85, 0.85), (0.90, 1.0)], e),
                15.0,
                format!("{:.0}%", e * 100.0),
            ));
            let calm = along(&[(20.0, 1.0), (41.0, 0.6), (90.0, 0.0)], awake);
            let often = along(&[(1.0, 1.0), (4.0, 0.4), (7.0, 0.0)], f64::from(times));
            let count = if times == 1 { "once".to_string() } else { say!("{times} times") };
            parts.push(Part::new(
                "continuity",
                "Waking in between",
                (calm + often) / 2.0,
                15.0,
                say!("{} awake, {count} for five minutes or more", hours(awake)),
            ));
        }
        _ => missing.push(Missing::new("Waking", "the source tells only when the night began and ended.")),
    }
    match (night.share(StageKind::Deep), night.share(StageKind::Rem)) {
        (Some(deep), Some(rem)) => {
            let good = |v: f64, low: f64| along(&[(0.0, 0.0), (low, 1.0)], v);
            parts.push(Part::new(
                "stages",
                "Deep and REM sleep",
                (good(deep, 0.13) + good(rem, 0.18)) / 2.0,
                5.0,
                say!("{:.0}% deep, {:.0}% REM, as guessed by the device", deep * 100.0, rem * 100.0),
            ));
        }
        _ => missing.push(Missing::new("Sleep stages", "the source does not tell them.")),
    }
    let figure = total("sleep-score", &parts, missing).from([night.sleep.origin.clone()]);
    let word = match figure.value.unwrap_or_default() {
        v if v >= 85.0 => "Very good",
        v if v >= 70.0 => "Good",
        v if v >= 55.0 => "Fair",
        _ => "Short or broken",
    };
    Score { figure, word, parts }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sleep::{nights, tests::*};

    fn last(list: &[crate::Sleep]) -> Score {
        let (n, _) = nights(list, &[]);
        score(n.last().unwrap(), &n, Need::new(Some(7.5), None))
    }

    #[test]
    fn good_and_bad_nights() {
        let list = even("2026-02-01", 14);
        let good = last(&list);
        assert!(good.figure.value.unwrap() >= 90.0 && good.word == "Very good", "{good:?}");
        assert_eq!((good.parts.len(), good.parts.iter().map(|p| p.of).sum::<f64>()), (5, 100.0));
        assert!(good.figure.missing.is_empty() && good.figure.estimate);
        let mut late = list.clone();
        late.push(sleep("2026-02-15", 120, 420, 60, "band"));
        let late = last(&late);
        assert!((25.0..60.0).contains(&late.figure.value.unwrap()), "{late:?}");
        assert!(late.parts.iter().all(|p| (0.0..=p.of).contains(&p.points)));
    }

    #[test]
    fn stages_weigh_little() {
        let mut list = even("2026-02-01", 14);
        let with = last(&list).figure.value.unwrap();
        list.iter_mut()
            .flat_map(|s| &mut s.stages)
            .filter(|s| s.kind != StageKind::Awake)
            .for_each(|s| s.kind = StageKind::Light);
        let without = last(&list).figure.value.unwrap();
        assert!(with - without <= 5.0 && with > without);
    }

    #[test]
    fn names_what_the_source_cannot_tell() {
        let mut list = even("2026-02-01", 3);
        list.iter_mut().for_each(|s| s.stages.clear());
        let s = last(&list);
        assert_eq!((s.parts.len(), s.figure.missing.len(), s.figure.value), (1, 3, Some(100.0)));
    }
}
