// SPDX-License-Identifier: Apache-2.0
//! A chase measured against the runner's own recent effort, so that it works at any pace,
//! walking included.
//!
//! The runner's usual speed is taken just before the chase. Keeping that speed, the pursuers close
//! in at about 60 % of the time; going faster by the chosen threshold for the whole chase is just
//! enough. Heart rate and step rate can stand in for speed, and the best of them counts.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HowMany {
    /// Every second one of the mission.
    Few,
    /// Those of the mission.
    #[default]
    Normal,
    /// Those of the mission, and short ones without words between its parts.
    Many,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChaseSettings {
    pub on: bool,
    pub many: HowMany,
    /// How much faster than usual, 0.05 to 0.5.
    pub threshold: f32,
    /// Count a rise in heart rate as well as speed.
    pub heart: bool,
    /// Count a rise in the step rate too where there is no way to measure, such as on a treadmill.
    pub steps: bool,
}

impl Default for ChaseSettings {
    fn default() -> Self {
        ChaseSettings { on: true, many: HowMany::Normal, threshold: 0.15, heart: true, steps: true }
    }
}

/// Beats per minute above the usual level that count as much as the whole speed threshold.
const HEART_RISE: f32 = 12.0;
/// The step rate grows less than the speed, because the steps also get longer. This share of the
/// speed threshold counts as much as the whole.
const STEPS_SHARE: f32 = 0.5;
/// The head start, as a share of the way run at the usual speed during the chase.
const LEAD: f32 = 0.3;
/// Slower than a stroll there is no usual speed to compare with.
const SLOWEST: f32 = 0.6;
/// Nobody is asked to go faster than this, m/s.
const FASTEST: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChaseEnd {
    Escaped,
    Caught,
    /// Nothing was known of the effort for most of the chase. It counts as an escape.
    Unseen,
    /// It was called off at a crossing. It counts as an escape.
    CalledOff,
}

/// What is known of the runner's effort at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signs {
    pub speed: Option<f32>,
    pub heart: Option<f32>,
    /// Steps in a minute.
    pub steps: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Chase {
    seconds: f32,
    usual: f32,
    usual_heart: Option<f32>,
    usual_steps: Option<f32>,
    threshold: f32,
    heart: bool,
    steps: bool,
    /// Metres between the runner and the nearest pursuer, and what it was at the start.
    gap: f32,
    lead: f32,
    passed: f32,
    seen: f32,
    speed: f32,
}

impl Chase {
    /// `before` is what the runner usually did until now.
    pub fn new(seconds: u32, before: Signs, settings: ChaseSettings) -> Chase {
        let threshold = settings.threshold.clamp(0.05, 0.5);
        let usual = before.speed.unwrap_or(1.2).clamp(SLOWEST, FASTEST / (1.0 + threshold));
        let lead = usual * seconds as f32 * LEAD;
        Chase {
            seconds: seconds as f32,
            usual,
            usual_heart: before.heart,
            usual_steps: before.steps.filter(|s| *s > 40.0),
            threshold,
            heart: settings.heart,
            steps: settings.steps,
            gap: lead,
            lead,
            passed: 0.0,
            seen: 0.0,
            speed: usual,
        }
    }

    /// The speed that is enough when it is held from start to end, m/s.
    pub fn target(&self) -> f32 {
        self.usual * (1.0 + self.threshold)
    }

    pub fn usual(&self) -> f32 {
        self.usual
    }

    /// 1.0 when a pursuer is at the runner's back, 0.0 at the first lead or more.
    pub fn closeness(&self) -> f32 {
        (1.0 - self.gap / self.lead).clamp(0.0, 1.0)
    }

    pub fn gap(&self) -> f32 {
        self.gap.max(0.0)
    }

    pub fn left(&self) -> f32 {
        (self.seconds - self.passed).max(0.0)
    }

    /// Moves the chase on by `dt` seconds.
    pub fn step(&mut self, dt: f32, now: Signs) -> Option<ChaseEnd> {
        self.passed += dt;
        // 1.0 is just enough.
        let as_speed = |rise: f32| self.usual * (1.0 + self.threshold * rise.clamp(-0.5, 1.5));
        let by_heart = now.heart.zip(self.usual_heart).filter(|_| self.heart);
        let by_heart = by_heart.map(|(now, usual)| as_speed((now - usual) / HEART_RISE));
        let by_steps = now.steps.zip(self.usual_steps).filter(|_| self.steps);
        let by_steps = by_steps.map(|(now, usual)| as_speed((now / usual - 1.0) / (self.threshold * STEPS_SHARE)));
        let counted = [now.speed, by_heart, by_steps].into_iter().flatten().reduce(f32::max);
        if let Some(speed) = counted {
            self.seen += dt;
            // A short average, because satellite speed jumps.
            self.speed += (speed.min(FASTEST * 1.3) - self.speed) * (dt / 4.0).min(1.0);
            let pursuer = self.usual * (1.0 + self.threshold + LEAD);
            self.gap = (self.gap + (self.speed - pursuer) * dt).min(self.lead * 1.5);
        }
        if self.passed >= self.seconds {
            if self.seen < self.passed * 0.4 {
                return Some(ChaseEnd::Unseen);
            }
            // The averaged speed starts late, so the last few steps are given to the runner.
            return Some(if self.gap > -self.usual { ChaseEnd::Escaped } else { ChaseEnd::Caught });
        }
        (self.gap <= -self.usual).then_some(ChaseEnd::Caught)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signs(speed: Option<f32>, heart: Option<f32>, steps: Option<f32>) -> Signs {
        Signs { speed, heart, steps }
    }

    fn play(usual: f32, factor: f32, threshold: f32) -> (ChaseEnd, f32) {
        let settings = ChaseSettings { threshold, ..ChaseSettings::default() };
        let mut chase = Chase::new(60, signs(Some(usual), None, None), settings);
        loop {
            if let Some(end) = chase.step(1.0, signs(Some(usual * factor), None, None)) {
                return (end, chase.passed);
            }
        }
    }

    #[test]
    fn is_fair_from_a_walk_to_a_fast_run() {
        for usual in [0.9, 1.4, 2.5, 3.5, 4.5] {
            for threshold in [0.05, 0.15, 0.3] {
                let (end, at) = play(usual, 1.0, threshold);
                assert_eq!(end, ChaseEnd::Caught, "{usual} {threshold}");
                assert!((25.0..60.0).contains(&at), "caught at {at}");
                assert_eq!(play(usual, 1.02 + threshold, threshold).0, ChaseEnd::Escaped, "{usual} {threshold}");
                assert_eq!(play(usual, 0.0, threshold).0, ChaseEnd::Caught);
            }
        }
    }

    #[test]
    fn never_asks_for_a_sprint() {
        let settings = ChaseSettings { threshold: 0.5, ..ChaseSettings::default() };
        assert!(Chase::new(60, signs(Some(9.0), None, None), settings).target() <= FASTEST + 0.01);
        assert!(Chase::new(60, signs(Some(0.0), None, None), settings).target() < 1.0);
    }

    #[test]
    fn a_higher_heart_rate_is_enough_on_a_treadmill() {
        let mut chase = Chase::new(60, signs(None, Some(130.0), None), ChaseSettings::default());
        let end = (0..60).find_map(|_| chase.step(1.0, signs(None, Some(145.0), None)));
        assert_eq!(end, Some(ChaseEnd::Escaped));
        let settings = ChaseSettings { heart: false, ..Default::default() };
        let mut chase = Chase::new(60, signs(Some(2.0), Some(130.0), None), settings);
        let end = (0..60).find_map(|_| chase.step(1.0, signs(Some(2.0), Some(160.0), None)));
        assert_eq!(end, Some(ChaseEnd::Caught));
    }

    #[test]
    fn quicker_steps_are_enough_indoors() {
        let run = |steps: f32, on: bool| {
            let settings = ChaseSettings { steps: on, ..ChaseSettings::default() };
            let mut chase = Chase::new(60, signs(Some(2.5), None, Some(160.0)), settings);
            (0..60).find_map(|_| chase.step(1.0, signs(Some(2.5), None, Some(steps))))
        };
        assert_eq!(run(175.0, true), Some(ChaseEnd::Escaped));
        assert_eq!(run(161.0, true), Some(ChaseEnd::Caught));
        assert_eq!(run(175.0, false), Some(ChaseEnd::Caught));
    }

    #[test]
    fn lost_signals_do_not_punish() {
        let mut chase = Chase::new(60, signs(Some(2.5), None, None), ChaseSettings::default());
        let end = (0..60).find_map(|s| chase.step(1.0, signs((s < 5).then_some(2.5), None, None)));
        assert_eq!(end, Some(ChaseEnd::Unseen));
    }
}
