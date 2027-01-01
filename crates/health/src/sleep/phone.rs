// SPDX-License-Identifier: Apache-2.0
//! Sleep from a phone that lies on the mattress or beside the bed. Movement is scored minute by
//! minute with a published method for wrist sensors, and the use of the screen says when somebody
//! was surely awake. The result is an estimate and never has stages.

use crate::{stats::quantile, Missing, Sleep, Stage, StageKind};

/// `Sleep::source` of such an estimate.
pub const SOURCE: &str = "phone";
/// Its `Sleep::origin`. It is not the one of times that somebody wrote down, which count before those
/// of a tracker.
pub const ORIGIN: &str = "paceborne-phone";

/// One minute.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Epoch {
    pub start_ms: i64,
    /// Mean change of the acceleration from sample to sample, in thousandths of g.
    pub movement: f32,
    /// The screen was on for some of the minute, by the hand of a person.
    pub screen: bool,
}

/// Makes epochs out of samples of the acceleration in g. No sample is kept.
#[derive(Clone, Debug, Default)]
pub struct Meter {
    minute: Option<i64>,
    last: Option<[f32; 3]>,
    sum: f64,
    count: u32,
    screen: bool,
}

impl Meter {
    pub fn screen(&mut self) {
        self.screen = true;
    }

    /// Gives the finished minute when a new one begins.
    pub fn add(&mut self, ms: i64, g: [f32; 3]) -> Option<Epoch> {
        let minute = ms.div_euclid(60_000);
        let mut done = None;
        if let Some(open) = self.minute.filter(|m| *m != minute) {
            let movement = if self.count > 0 { (self.sum / f64::from(self.count) * 1000.0) as f32 } else { 0.0 };
            done = Some(Epoch { start_ms: open * 60_000, movement, screen: self.screen });
            (self.sum, self.count, self.screen) = (0.0, 0, false);
        }
        self.minute = Some(minute);
        if let Some(l) = self.last {
            let change = (0..3).map(|i| f64::from(g[i] - l[i]).powi(2)).sum::<f64>().sqrt();
            if change.is_finite() {
                self.sum += change;
                self.count += 1;
            }
        }
        self.last = Some(g);
        done
    }
}

/// The weights of Cole and others 1992 for the four minutes before, this one and two after.
const WEIGHTS: [f64; 7] = [106.0, 54.0, 58.0, 76.0, 230.0, 74.0, 67.0];

/// Activity of each minute on the scale of that method. A phone on a mattress moves much less than a
/// wrist, so the noise of the night is taken away and movement is measured against it.
fn counts(epochs: &[Epoch]) -> Vec<f64> {
    let all: Vec<f64> = epochs.iter().map(|e| f64::from(e.movement)).collect();
    // The quietest third of a night is the noise of the sensor.
    let quiet = quantile(&all, 0.33).unwrap_or(0.0);
    let step = quantile(&all, 0.33).unwrap_or(0.0) - quantile(&all, 0.05).unwrap_or(0.0);
    // More than this is no noise: the phone was carried about.
    let (quiet, step) = (quiet.min(8.0), step.clamp(0.6, 4.0));
    all.iter()
        .zip(epochs)
        .map(|(m, e)| {
            let count = ((m - quiet - 2.0 * step).max(0.0) / step * 0.8).min(12.0);
            if e.screen {
                12.0
            } else {
                count
            }
        })
        .collect()
}

/// True for minutes asleep.
pub fn score(epochs: &[Epoch]) -> Vec<bool> {
    let counts = counts(epochs);
    let mut asleep: Vec<bool> = (0..counts.len())
        .map(|i| {
            let sum: f64 =
                WEIGHTS.iter().enumerate().filter_map(|(k, w)| Some(w * counts.get((i + k).checked_sub(4)?)?)).sum();
            0.001 * sum < 1.0
        })
        .collect();
    // Nobody sleeps right before and after using the screen.
    for i in epochs.iter().enumerate().filter(|(_, e)| e.screen).map(|(i, _)| i) {
        let end = (i + 6).min(asleep.len());
        asleep[i.saturating_sub(2)..end].iter_mut().for_each(|a| *a = false);
    }
    rescore(&mut asleep);
    asleep
}

/// Rules of Webster and others 1982: a short sleep after a long time awake was most likely only
/// lying still.
fn rescore(asleep: &mut [bool]) {
    let runs = runs(asleep);
    for (i, &(from, to, sleeping)) in runs.iter().enumerate() {
        let length = to - from;
        if !sleeping {
            let after = match length {
                15.. => 4,
                10.. => 3,
                4.. => 1,
                _ => 0,
            };
            let end = (to + after).min(asleep.len());
            asleep[to..end].iter_mut().for_each(|a| *a = false);
            continue;
        }
        let before = if i > 0 { runs[i - 1].1 - runs[i - 1].0 } else { 0 };
        let next = runs.get(i + 1).map_or(0, |r| r.1 - r.0);
        if (length <= 6 && before >= 10 && next >= 10) || (length <= 10 && before >= 20 && next >= 20) {
            asleep[from..to].iter_mut().for_each(|a| *a = false);
        }
    }
}

fn runs(asleep: &[bool]) -> Vec<(usize, usize, bool)> {
    let mut out: Vec<(usize, usize, bool)> = Vec::new();
    for (i, a) in asleep.iter().enumerate() {
        match out.last_mut() {
            Some(r) if r.2 == *a => r.1 = i + 1,
            _ => out.push((i, i + 1, *a)),
        }
    }
    out
}

/// Awake for longer than this, in minutes, ends the night.
const APART: usize = 60;
const LEAST: usize = 180;

/// The longest sleep in the epochs. They should reach from the evening to the morning.
pub fn night(epochs: &[Epoch], offset_min: i32) -> Result<Sleep, Missing> {
    let fail = |why: &str| Err(Missing::new("Sleep from the phone", why));
    let mut epochs = epochs.to_vec();
    epochs.sort_by_key(|e| e.start_ms);
    epochs.dedup_by_key(|e| e.start_ms);
    let holes = epochs.windows(2).any(|w| w[1].start_ms - w[0].start_ms > 30 * 60_000);
    if holes {
        return fail("The phone stopped measuring for more than half an hour. Its battery settings may be the reason.");
    }
    if epochs.len() < LEAST {
        return fail("Less than three hours were measured.");
    }
    if epochs.iter().all(|e| e.movement == 0.0) {
        return fail("The phone gave no movement at all.");
    }
    let asleep = score(&epochs);
    // Stretches of sleep with short times awake between them belong together.
    let mut best: Option<(usize, usize)> = None;
    let mut open: Option<(usize, usize)> = None;
    for (from, to, sleeping) in runs(&asleep) {
        if !sleeping {
            continue;
        }
        open = Some(match open {
            Some((a, b)) if from - b <= APART => (a, to),
            _ => (from, to),
        });
        if open.map(|(a, b)| b - a) > best.map(|(a, b)| b - a) {
            best = open;
        }
    }
    let Some((from, to)) = best.filter(|(a, b)| b - a >= LEAST) else {
        return fail("No sleep of three hours or more was seen.");
    };
    let end = |i: usize| epochs[i - 1].start_ms + 60_000;
    let stages: Vec<Stage> = runs(&asleep[from..to])
        .into_iter()
        .map(|(a, b, s)| Stage {
            from_ms: epochs[from + a].start_ms,
            to_ms: end(from + b),
            kind: if s { StageKind::Asleep } else { StageKind::Awake },
        })
        .collect();
    let start_ms = epochs[from].start_ms;
    Ok(Sleep {
        record: format!("phone-{start_ms}"),
        start_ms,
        end_ms: end(to),
        offset_min,
        stages,
        source: SOURCE.into(),
        origin: ORIGIN.into(),
        device: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    /// Ten hours: up to 45 with the phone in use, asleep to 500 with a waking at 240, then up.
    fn evening() -> Vec<Epoch> {
        (0..600i64)
            .map(|i| {
                let noise = 1.0 + ((i * 7919) % 13) as f32 / 40.0;
                let turn = i % 37 == 0 && i > 60;
                let movement = match i {
                    0..45 => 45.0 + ((i * 31) % 17) as f32,
                    240..258 => 22.0,
                    500.. => 60.0,
                    _ if turn => 9.0,
                    _ => noise,
                };
                Epoch { start_ms: i * MIN, movement, screen: i < 40 && i % 3 == 0 || i > 510 }
            })
            .collect()
    }

    #[test]
    fn finds_the_night_and_the_waking() {
        let s = night(&evening(), 60).unwrap();
        assert!((40..70).contains(&(s.start_ms / MIN)), "{}", s.start_ms / MIN);
        assert!((485..=500).contains(&(s.end_ms / MIN)), "{}", s.end_ms / MIN);
        let awake = s.minutes(StageKind::Awake);
        assert!((15.0..60.0).contains(&awake), "{awake}");
        assert!(!s.has_stages() && s.source == SOURCE);
        assert!(s.stages.iter().any(|x| x.kind == StageKind::Awake && x.from_ms <= 245 * MIN && x.to_ms >= 255 * MIN));
    }

    #[test]
    fn a_phone_that_slept_too_is_no_night() {
        let mut holes = evening();
        holes.drain(200..260);
        assert!(night(&holes, 0).unwrap_err().why.contains("battery settings"));
        assert!(night(&evening()[..100], 0).is_err());
        let still: Vec<Epoch> = (0..600).map(|i| Epoch { start_ms: i * MIN, ..Epoch::default() }).collect();
        assert!(night(&still, 0).unwrap_err().why.contains("no movement"));
        let busy: Vec<Epoch> = (0..600)
            .map(|i| Epoch { start_ms: i * MIN, movement: 40.0 + (i % 60) as f32, screen: i % 5 == 0 })
            .collect();
        assert!(night(&busy, 0).is_err());
    }

    #[test]
    fn lying_still_for_a_moment_is_not_sleep() {
        let mut a = [vec![false; 25], vec![true; 9], vec![false; 25], vec![true; 60]].concat();
        rescore(&mut a);
        assert!(!a[..63].contains(&true) && a[63..].iter().all(|x| *x));
    }

    #[test]
    fn samples_become_minutes() {
        let mut m = Meter::default();
        let mut out = Vec::new();
        for i in 0..1300i64 {
            let shake = if i >= 600 { 0.05 * (i % 2) as f32 } else { 0.0 };
            if i == 100 {
                m.screen();
            }
            out.extend(m.add(i * 100, [shake, 0.0, 1.0]));
        }
        assert_eq!(out.len(), 2);
        assert!(out[0].screen && out[0].movement < 0.1 && !out[1].screen && (out[1].movement - 50.0).abs() < 1.0);
    }
}
