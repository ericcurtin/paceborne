// SPDX-License-Identifier: Apache-2.0
//! A plan for a race: the time for every kilometre, so that the effort stays even over the hills.

use crate::grade::factor;
use paceborne_core::Sport;
use serde::{Deserialize, Serialize};

/// One kilometre or mile, or the rest of it at the end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Part {
    pub meters: f64,
    pub seconds: f64,
    /// Since the start.
    pub at: f64,
    /// Metres higher at the end than at the beginning.
    pub rise: f64,
}

/// Metres between the places where the slope is taken.
const STEP: f64 = 25.0;
/// Nobody gets back downhill all that the slope gives: legs have to brake. Our own judgement.
const LEAST: f64 = 0.88;

/// Shares a time out over a way. `way` has metres since the start with the height, `long` is the
/// length of a part. Without heights every part is equally quick.
pub fn even(sport: Sport, way: &[(f64, Option<f64>)], seconds: f64, long: f64) -> Vec<Part> {
    let Some(end) = way.last().map(|w| w.0).filter(|m| *m >= 100.0) else { return Vec::new() };
    if long < STEP || seconds <= 0.0 {
        return Vec::new();
    }
    let known: Vec<(f64, f64)> = way.iter().filter_map(|(m, h)| Some((*m, (*h)?))).collect();
    let height = |at: f64| {
        let n = known.partition_point(|k| k.0 < at);
        match (n.checked_sub(1).and_then(|i| known.get(i)), known.get(n)) {
            (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (at - a.0) / (b.0 - a.0).max(1e-6),
            (Some(a), None) | (None, Some(a)) => a.1,
            _ => 0.0,
        }
    };
    let mut parts: Vec<Part> = Vec::new();
    let mut whole = 0.0;
    let mut at = 0.0;
    while at < end - 1e-6 {
        let to_mark = long - at % long;
        let step = STEP.min(end - at).min(if to_mark < 1e-6 { long } else { to_mark });
        // Over a longer piece, because heights waver.
        let (low, high) = ((at - 2.0 * STEP).max(0.0), (at + 3.0 * STEP).min(end));
        let slope = (height(high) - height(low)) / (high - low).max(1.0);
        let cost = step * factor(sport, slope).max(LEAST);
        let n = ((at + 1e-6) / long) as usize;
        if parts.len() <= n {
            parts.push(Part::default());
        }
        let part = &mut parts[n];
        part.meters += step;
        part.seconds += cost;
        part.rise += height(at + step) - height(at);
        whole += cost;
        at += step;
    }
    let mut sum = 0.0;
    for part in &mut parts {
        part.seconds *= seconds / whole;
        sum += part.seconds;
        part.at = sum;
    }
    parts
}

/// Metres between the marks of a plan that is followed.
const MARK: f64 = 50.0;
/// The clock of the race starts when this much of the way is done.
const LINE: f64 = 20.0;

/// Says on the way how far ahead of the plan somebody is.
#[derive(Clone, Debug)]
pub struct Pacer {
    parts: Vec<Part>,
    seconds: f64,
    /// The moment and the planned second at which the clock started.
    from: Option<(f64, f64)>,
    at: f64,
    now: f64,
}

/// The state against the plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Against {
    /// The planned time for the whole way.
    pub goal_s: f64,
    /// Seconds ahead of the plan, below 0 behind it.
    pub ahead: f64,
    /// The time at the end with the same effort from here on. Nothing on the first metres.
    pub likely: Option<f64>,
    /// The planned speed for the next stretch, in metres a second.
    pub speed: Option<f64>,
}

impl Pacer {
    pub fn new(sport: Sport, way: &[(f64, Option<f64>)], seconds: f64) -> Option<Pacer> {
        let parts = even(sport, way, seconds, MARK);
        (!parts.is_empty()).then_some(Pacer { parts, seconds, from: None, at: 0.0, now: 0.0 })
    }

    /// The planned seconds to a place.
    fn planned(&self, meters: f64) -> f64 {
        let i = ((meters / MARK) as usize).min(self.parts.len() - 1);
        let p = self.parts[i];
        let share = (meters - i as f64 * MARK) / p.meters.max(1e-6);
        p.at - p.seconds * (1.0 - share.clamp(0.0, 1.0))
    }

    /// A new place on the way, at a second of the recording.
    pub fn update(&mut self, now: f64, meters: f64) {
        if self.from.is_none() || (meters < LINE && self.at < LINE) {
            let planned = self.planned(meters);
            // A late first position near the start is no way joined later.
            self.from = Some(if meters < 2.0 * MARK { (now - planned, 0.0) } else { (now, planned) });
        }
        (self.at, self.now) = (meters, now);
    }

    pub fn against(&self) -> Option<Against> {
        let (began, skipped) = self.from?;
        let (planned, took) = (self.planned(self.at) - skipped, self.now - began);
        let rest = self.seconds - self.planned(self.at);
        // Over the next 200 metres, so that it does not jump about.
        let to = (self.at + 4.0 * MARK).min(self.parts.iter().map(|p| p.meters).sum());
        let needs = self.planned(to) - self.planned(self.at);
        Some(Against {
            goal_s: self.seconds - skipped,
            ahead: planned - took,
            likely: (planned > 120.0).then_some(took + rest * took / planned),
            speed: (needs > 1.0).then_some((to - self.at) / needs),
        })
    }
}

/// Grams of carbohydrate to eat or drink in each hour of a race, from and to. `None` when it is so
/// short that the body has enough. Thomas, Erdman and Burke 2016, Med Sci Sports Exerc 48:543-568.
pub fn fuel(seconds: f64) -> Option<(f64, f64)> {
    match seconds / 60.0 {
        m if m < 75.0 => None,
        m if m <= 150.0 => Some((30.0, 60.0)),
        _ => Some((60.0, 90.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_long_races_need_food() {
        assert_eq!(fuel(3600.0), None);
        assert_eq!(fuel(7200.0), Some((30.0, 60.0)));
        assert_eq!(fuel(4.0 * 3600.0), Some((60.0, 90.0)));
    }

    #[test]
    fn a_pacer_knows_the_hills() {
        let way = [(0.0, Some(0.0)), (1000.0, Some(50.0)), (2000.0, Some(0.0)), (3000.0, Some(0.0))];
        let parts = even(Sport::Run, &way, 900.0, 1000.0);
        let mut pacer = Pacer::new(Sport::Run, &way, 900.0).unwrap();
        assert_eq!(pacer.against(), None);
        // Waiting at the start costs nothing.
        pacer.update(0.0, 0.0);
        pacer.update(300.0, 2.0);
        pacer.update(300.0 + parts[0].seconds, 1000.0);
        let top = pacer.against().unwrap();
        assert!(top.ahead.abs() < 2.0 && (top.likely.unwrap() - 900.0).abs() < 3.0, "{top:?}");
        assert!(top.speed.unwrap() > 1000.0 / parts[0].seconds, "quicker down than up");
        // Slower than planned on the way down.
        pacer.update(330.0 + parts[1].at, 2000.0);
        let down = pacer.against().unwrap();
        assert!((down.ahead + 30.0).abs() < 2.0 && down.likely.unwrap() > 935.0, "{down:?}");
        pacer.update(310.0 + 900.0, 3000.0);
        let end = pacer.against().unwrap();
        assert!((end.ahead + 10.0).abs() < 2.0 && (end.likely.unwrap() - 910.0).abs() < 3.0 && end.speed.is_none());
    }

    #[test]
    fn a_way_can_be_joined_later() {
        let way = [(0.0, None), (4000.0, None)];
        let mut pacer = Pacer::new(Sport::Run, &way, 1200.0).unwrap();
        pacer.update(10.0, 1000.0);
        pacer.update(310.0, 2000.0);
        let mut late = Pacer::new(Sport::Run, &way, 1200.0).unwrap();
        late.update(20.0, 60.0);
        assert!(late.against().is_some_and(|a| a.goal_s == 1200.0 && a.ahead.abs() < 0.1));
        let now = pacer.against().unwrap();
        assert!(now.ahead.abs() < 0.1 && (now.goal_s - 900.0).abs() < 0.1 && (now.likely.unwrap() - 900.0).abs() < 0.1);
        assert!(Pacer::new(Sport::Run, &[], 1200.0).is_none());
    }

    #[test]
    fn a_flat_race_is_even() {
        let parts = even(Sport::Run, &[(0.0, Some(5.0)), (10_500.0, Some(5.0))], 3150.0, 1000.0);
        assert_eq!(parts.len(), 11);
        assert!(parts[..10].iter().all(|p| (p.seconds - 300.0).abs() < 0.01 && (p.meters - 1000.0).abs() < 0.01));
        assert!((parts[10].meters - 500.0).abs() < 0.01 && (parts[10].at - 3150.0).abs() < 0.01);
        // Without heights it is the same.
        assert_eq!(even(Sport::Run, &[(0.0, None), (10_500.0, None)], 3150.0, 1000.0), parts);
    }

    #[test]
    fn hills_take_longer_and_give_only_some_of_it_back() {
        let way = [(0.0, Some(0.0)), (1000.0, Some(50.0)), (2000.0, Some(0.0)), (3000.0, Some(0.0))];
        let parts = even(Sport::Run, &way, 900.0, 1000.0);
        let [up, down, flat] = parts[..] else { panic!("{parts:?}") };
        assert!(up.seconds > flat.seconds * 1.2 && down.seconds < flat.seconds, "{parts:?}");
        assert!(up.seconds + down.seconds > 2.0 * flat.seconds);
        assert!((flat.at - 900.0).abs() < 0.01 && (up.rise - 50.0).abs() < 0.01 && (down.rise + 50.0).abs() < 0.01);
    }

    #[test]
    fn nonsense_gives_nothing() {
        assert!(even(Sport::Run, &[], 900.0, 1000.0).is_empty());
        assert!(even(Sport::Run, &[(0.0, None), (50.0, None)], 900.0, 1000.0).is_empty());
        assert!(even(Sport::Run, &[(0.0, None), (5000.0, None)], 0.0, 1000.0).is_empty());
        let miles = even(Sport::Walk, &[(0.0, None), (5000.0, None)], 3600.0, 1609.344);
        assert_eq!(miles.len(), 4);
    }
}
