// SPDX-License-Identifier: Apache-2.0
//! Breathing in a rhythm. A circle grows and shrinks with it, and the phone can tap along.
//!
//! That slow breathing calms for a while: Zaccaro and others 2018, Front Hum Neurosci 12:353, and
//! Laborde and others 2022, Neurosci Biobehav Rev 138:104711.

use serde::{Deserialize, Serialize};
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    In,
    /// A second, short breath on top of the first.
    More,
    Hold,
    Out,
    Rest,
}

impl Phase {
    /// Spoken and shown.
    pub fn word(self) -> &'static str {
        match self {
            Phase::In => "Breathe in",
            Phase::More => "A little more",
            Phase::Hold => "Hold",
            Phase::Out => "Breathe out",
            Phase::Rest => "Wait",
        }
    }
}

/// Phases with their seconds, over and over.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub key: Cow<'static, str>,
    pub name: Cow<'static, str>,
    pub text: Cow<'static, str>,
    pub phases: Vec<(Phase, f64)>,
    pub minutes: u32,
}

/// Said before the first exercise, and always for patterns with holds.
pub const CARE: &str = "Sit or lie down, never in water or while driving. Breathe as deep as is comfortable. If you get \
dizzy, stop and breathe as usual. With a disease of the heart or lungs, epilepsy or in pregnancy, skip the holds and ask your \
doctor first.";

pub fn patterns() -> Vec<Pattern> {
    use Phase::*;
    let make = |key, name, text, minutes, phases: &[(Phase, f64)]| Pattern {
        key: Cow::Borrowed(key),
        name: Cow::Borrowed(name),
        text: Cow::Borrowed(text),
        phases: phases.to_vec(),
        minutes,
    };
    vec![
        make(
            "even",
            "Even waves",
            "Slow and even, five and a half breaths a minute. A good one to begin with.",
            5,
            &[(In, 5.5), (Out, 5.5)],
        ),
        make(
            "long-out",
            "Long way out",
            "The breath out takes longer than the breath in. For winding down.",
            5,
            &[(In, 4.0), (Out, 6.0)],
        ),
        make(
            "square",
            "Four corners",
            "In, hold, out, wait, each for four counts. For a clear head before something hard.",
            4,
            &[(In, 4.0), (Hold, 4.0), (Out, 4.0), (Rest, 4.0)],
        ),
        make(
            "sigh",
            "Double sigh",
            "Breathe in, add a little more, then let it all go slowly. For a quick relief.",
            3,
            &[(In, 2.5), (More, 1.0), (Out, 6.5)],
        ),
        make(
            "sleepy",
            "Heavy eyes",
            "In for four, hold for seven, out for eight. A few rounds in bed are enough.",
            2,
            &[(In, 4.0), (Hold, 7.0), (Out, 8.0)],
        ),
        make(
            "wake",
            "Wide awake",
            "A little faster and deeper than at rest, for the middle of the afternoon.",
            1,
            &[(In, 2.0), (Out, 2.0)],
        ),
    ]
}

/// The key of the exercise that follows the heart.
pub const PULSE: &str = "pulse";

/// Whole heartbeats in and out for a pulse, so that a round comes near to eleven seconds, two parts of it in
/// and three out.
pub fn beats(bpm: f64) -> (u32, u32) {
    let round = (bpm.clamp(35.0, 180.0) / 60.0 * 11.0).round() as u32;
    let into = (f64::from(round) * 0.4).round() as u32;
    (into, round - into)
}

/// One round of so many beats at this pulse.
pub fn by_pulse(bpm: f64) -> Pattern {
    let (into, out) = beats(bpm);
    let beat = 60.0 / bpm.clamp(35.0, 180.0);
    Pattern {
        key: PULSE.into(),
        name: "With your heart".into(),
        text: "Count your heartbeats, fewer in and more out. Each breath fits the pulse of that moment.".into(),
        phases: vec![(Phase::In, f64::from(into) * beat), (Phase::Out, f64::from(out) * beat)],
        minutes: 5,
    }
}

/// What the circle does at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Now {
    pub phase: Phase,
    /// 0 to 1 inside of the phase.
    pub share: f64,
    /// Seconds to the end of the phase.
    pub left: f64,
    /// 0 is empty, 1 is full. It moves softly at both ends.
    pub size: f64,
    pub round: u32,
}

impl Pattern {
    /// One that somebody made. It says what is wrong with it.
    pub fn own(name: &str, phases: &[(Phase, f64)], minutes: u32) -> Result<Pattern, &'static str> {
        let has = |p: Phase| phases.iter().any(|x| x.0 == p);
        let round: f64 = phases.iter().map(|p| p.1).sum();
        if !has(Phase::In) || !has(Phase::Out) {
            return Err("A pattern needs a breath in and a breath out.");
        }
        if phases.iter().any(|p| !(0.5..=20.0).contains(&p.1)) {
            return Err("Each part takes half a second to 20 seconds.");
        }
        if !(3.0..=40.0).contains(&round) {
            return Err("One round takes 3 to 40 seconds.");
        }
        if !(1..=60).contains(&minutes) {
            return Err("Choose 1 to 60 minutes.");
        }
        let name = if name.trim().is_empty() { "My pattern" } else { name.trim() };
        Ok(Pattern {
            key: "own".into(),
            name: name.to_string().into(),
            text: "Made by you.".into(),
            phases: phases.to_vec(),
            minutes,
        })
    }

    pub fn round(&self) -> f64 {
        self.phases.iter().map(|p| p.1).sum()
    }

    /// Breaths in a minute.
    pub fn rate(&self) -> f64 {
        60.0 / self.round()
    }

    pub fn has_holds(&self) -> bool {
        self.phases.iter().any(|p| matches!(p.0, Phase::Hold | Phase::Rest))
    }

    /// Whole rounds only, so that nobody stops with full lungs.
    pub fn seconds(&self, minutes: u32) -> f64 {
        (f64::from(minutes.max(1)) * 60.0 / self.round()).round().max(1.0) * self.round()
    }

    /// The moment `t` seconds after the start.
    pub fn at(&self, t: f64) -> Now {
        let round = self.round();
        let t = t.max(0.0);
        let mut into = t % round;
        let soft = |x: f64| x * x * (3.0 - 2.0 * x);
        let more = self.phases.iter().any(|p| p.0 == Phase::More);
        let top = if more { 0.8 } else { 1.0 };
        let mut full = 0.0;
        for (phase, seconds) in &self.phases {
            let to = match phase {
                Phase::In => top,
                Phase::More => 1.0,
                Phase::Hold | Phase::Rest => full,
                Phase::Out => 0.0,
            };
            if into < *seconds {
                let share = into / seconds;
                let size = full + (to - full) * soft(share);
                return Now { phase: *phase, share, left: seconds - into, size, round: (t / round) as u32 };
            }
            into -= seconds;
            full = to;
        }
        Now { phase: self.phases[0].0, share: 0.0, left: self.phases[0].1, size: 0.0, round: (t / round) as u32 }
    }

    /// When each phase begins, for a tap of the phone or a spoken word.
    pub fn cues(&self, minutes: u32) -> Vec<(f64, Phase)> {
        let (end, mut t, mut out) = (self.seconds(minutes) - 1e-6, 0.0, Vec::new());
        while t < end {
            for (phase, seconds) in &self.phases {
                out.push((t, *phase));
                t += seconds;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_circle_follows_the_breath() {
        let all = patterns();
        let square = all.iter().find(|p| p.key == "square").unwrap();
        assert_eq!((square.at(0.0).size, square.at(2.0).size, square.at(5.0).size), (0.0, 0.5, 1.0));
        let n = square.at(16.0 + 9.0);
        assert_eq!((n.phase, n.round, n.left), (Phase::Out, 1, 3.0));
        for p in &all {
            let steps: Vec<f64> = (0..4000).map(|i| p.at(f64::from(i) * 0.02).size).collect();
            assert!(steps.windows(2).all(|w| (w[0] - w[1]).abs() < 0.03), "{} jumps", p.name);
            assert!(steps.iter().all(|s| (0.0..=1.0).contains(s)));
            assert!((2.0..=20.0).contains(&p.rate()));
        }
    }

    #[test]
    fn a_round_of_beats_is_slow_at_every_pulse() {
        assert_eq!((beats(60.0), beats(75.0)), ((4, 7), (6, 8)));
        for bpm in 40..=170 {
            let p = by_pulse(f64::from(bpm));
            assert!((10.0..12.1).contains(&p.round()), "{bpm}: {}", p.round());
            assert!(p.phases[0].1 < p.phases[1].1, "{bpm}");
        }
    }

    #[test]
    fn ends_after_a_whole_round() {
        let p = &patterns()[0];
        assert_eq!((p.seconds(5), p.cues(1).len()), (297.0, 10));
        assert_eq!(p.at(297.0).size, 0.0);
    }

    #[test]
    fn refuses_what_does_not_work() {
        use Phase::*;
        assert!(Pattern::own("", &[(In, 4.0), (Out, 5.0)], 5).is_ok_and(|p| p.name == "My pattern" && !p.has_holds()));
        assert!(Pattern::own("", &[(In, 4.0)], 5).is_err());
        assert!(Pattern::own("", &[(In, 4.0), (Hold, 60.0), (Out, 4.0)], 5).is_err());
        assert!(Pattern::own("", &[(In, 0.5), (Out, 0.5)], 5).is_err());
        assert!(Pattern::own("", &[(In, 4.0), (Out, 5.0)], 0).is_err());
    }
}
