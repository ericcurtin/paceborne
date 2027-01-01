// SPDX-License-Identifier: Apache-2.0
//! Leads through a workout second by second. The app passes the time in, so a phone that slept
//! between two calls loses nothing.

use crate::moves::Exercise;
use crate::workout::{Amount, Step, Workout, TURN};
use paceborne_core::units::Units;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ready,
    Work,
    Turn,
    Rest,
}

/// One thing after the other.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    pub kind: Kind,
    /// The exercise that runs, or the next one while resting.
    pub step: Step,
    pub block: usize,
    pub round: u32,
    /// The second side is shown as in a mirror.
    pub second_side: bool,
    /// Nothing for repetitions: they end when somebody says so.
    pub seconds: Option<u32>,
}

/// All stages of a workout. It starts with ten seconds to get ready.
pub fn stages(w: &Workout) -> Vec<Stage> {
    let mut out: Vec<Stage> = Vec::new();
    for (block, b) in w.blocks.iter().enumerate() {
        for round in 1..=b.rounds {
            for (i, step) in b.steps.iter().filter(|s| s.find().is_some()).enumerate() {
                let stage =
                    |kind, second_side, seconds| Stage { kind, step: step.clone(), block, round, second_side, seconds };
                let rest = match (out.is_empty(), i, round) {
                    (true, ..) => 10,
                    (_, 0, 1) => w.blocks[block - 1].round_rest,
                    (_, 0, _) => b.round_rest,
                    _ => b.rest,
                };
                let kind = if out.is_empty() { Kind::Ready } else { Kind::Rest };
                if rest > 0 {
                    out.push(stage(kind, false, Some(rest)));
                }
                let seconds = match step.amount {
                    Amount::Seconds(s) => Some(s),
                    Amount::Reps(_) => None,
                };
                out.push(stage(Kind::Work, false, seconds));
                if step.find().is_some_and(|e| e.sides) {
                    out.push(stage(Kind::Turn, true, Some(TURN)));
                    out.push(stage(Kind::Work, true, seconds));
                }
            }
        }
    }
    out
}

/// For the voice and the sounds.
#[derive(Clone, Debug, PartialEq)]
pub enum Cue {
    /// `Next: squat, 10 times`
    Say(String),
    /// Three, two, one.
    Tick(u32),
    Go,
    Half,
    End,
    Done,
}

pub struct Timer {
    stages: Vec<Stage>,
    now: usize,
    /// When the stage began, with all pauses taken off.
    since: f64,
    paused: Option<f64>,
    /// The last whole second that was spoken about.
    told: Option<i64>,
    seen: Vec<String>,
    /// The unit of the weights it speaks about.
    weights: Units,
}

impl Timer {
    pub fn new(w: &Workout, now_s: f64, weights: Units) -> Timer {
        Timer { stages: stages(w), now: 0, since: now_s, paused: None, told: None, seen: Vec::new(), weights }
    }

    /// For a workout that was cut off: at that stage again. A clock waits for "Go on".
    pub fn at(w: &Workout, place: usize, now_s: f64, weights: Units) -> Timer {
        let mut t = Timer::new(w, now_s, weights);
        t.go(place, now_s);
        if t.stage().is_some_and(|s| s.seconds.is_some()) {
            t.pause(now_s);
        }
        t
    }

    pub fn stage(&self) -> Option<&Stage> {
        self.stages.get(self.now)
    }

    pub fn exercise(&self) -> Option<&'static Exercise> {
        self.stage()?.step.find()
    }

    pub fn stages(&self) -> &[Stage] {
        &self.stages
    }

    pub fn place(&self) -> usize {
        self.now
    }

    pub fn finished(&self) -> bool {
        self.now >= self.stages.len()
    }

    pub fn is_paused(&self) -> bool {
        self.paused.is_some()
    }

    /// Seconds in this stage. The figure moves with it.
    pub fn spent(&self, now_s: f64) -> f64 {
        (self.paused.unwrap_or(now_s) - self.since).max(0.0)
    }

    pub fn left(&self, now_s: f64) -> Option<f64> {
        Some((f64::from(self.stage()?.seconds?) - self.spent(now_s)).max(0.0))
    }

    pub fn pause(&mut self, now_s: f64) {
        self.paused.get_or_insert(now_s);
    }

    pub fn resume(&mut self, now_s: f64) {
        if let Some(at) = self.paused.take() {
            self.since += now_s - at;
        }
    }

    /// Done with the repetitions, or no more rest wanted.
    pub fn next(&mut self, now_s: f64) {
        self.go(self.now + 1, now_s);
    }

    /// The start of this stage, or the one before when it has only just begun.
    pub fn back(&mut self, now_s: f64) {
        let to = if self.spent(now_s) < 3.0 { self.now.saturating_sub(1) } else { self.now };
        self.go(to, now_s);
    }

    pub fn more_rest(&mut self, seconds: u32) {
        if let Some(Stage { kind: Kind::Rest | Kind::Ready, seconds: Some(s), .. }) = self.stages.get_mut(self.now) {
            *s += seconds;
        }
    }

    fn go(&mut self, to: usize, now_s: f64) {
        self.now = to.min(self.stages.len());
        self.since = now_s;
        self.told = None;
        if self.paused.is_some() {
            self.paused = Some(now_s);
        }
    }

    /// Call it a few times a second. It moves on by itself and returns what to say now.
    pub fn tick(&mut self, now_s: f64) -> Vec<Cue> {
        let mut out = Vec::new();
        if self.paused.is_some() {
            return out;
        }
        while let Some(stage) = self.stages.get(self.now).cloned() {
            let spent = now_s - self.since;
            if self.told.is_none() {
                self.told = Some(-1);
                out.extend(self.begin());
            }
            let Some(whole) = stage.seconds.map(f64::from) else { return out };
            if spent < whole {
                let left = (whole - spent).ceil() as i64;
                if self.told != Some(left) {
                    self.told = Some(left);
                    if left <= 3 {
                        out.push(Cue::Tick(left as u32));
                    } else if stage.kind == Kind::Work && whole >= 30.0 && left == (whole / 2.0) as i64 {
                        out.push(Cue::Half);
                    }
                }
                return out;
            }
            let end = self.since + whole;
            let work = stage.kind == Kind::Work;
            self.go(self.now + 1, end);
            // After a long sleep of the phone only the last words count.
            out.clear();
            if work {
                out.push(Cue::End);
            }
        }
        if self.told.is_none() {
            self.told = Some(0);
            out.push(Cue::Done);
        }
        out
    }

    fn begin(&mut self) -> Vec<Cue> {
        let Some(stage) = self.stages.get(self.now) else { return Vec::new() };
        let Some(e) = stage.step.find() else { return Vec::new() };
        match stage.kind {
            Kind::Work => vec![Cue::Go],
            Kind::Turn => vec![Cue::Say("Now the other side.".into())],
            Kind::Ready | Kind::Rest => {
                let word = if stage.kind == Kind::Ready { "First" } else { "Rest. Next" };
                let mut out = vec![Cue::Say(format!("{word}: {}, {}.", e.name, stage.step.text(self.weights)))];
                // How it goes is only told once.
                if !self.seen.iter().any(|k| k == e.key) {
                    self.seen.push(e.key.into());
                    out.extend(e.how.iter().map(|h| Cue::Say(h.to_string())));
                }
                out
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workout::Block;

    fn timer() -> Timer {
        let steps = vec![Step::new("squat", Amount::Reps(10)), Step::new("side-plank", Amount::Seconds(30))];
        Timer::new(&Workout::new("a", "Test", "", vec![Block::new("Main", 2, 15, 60, steps)]), 100.0, Units::Metric)
    }

    #[test]
    fn order_of_the_stages() {
        let t = timer();
        let kinds: Vec<_> = t.stages().iter().map(|s| (s.kind, s.seconds)).collect();
        use Kind::*;
        let round = [(Work, None), (Rest, Some(15)), (Work, Some(30)), (Turn, Some(5)), (Work, Some(30))];
        let want: Vec<_> =
            [(Ready, Some(10))].into_iter().chain(round).chain([(Rest, Some(60))]).chain(round).collect();
        assert_eq!(kinds, want);
    }

    #[test]
    fn runs_by_itself_and_waits_for_repetitions() {
        let mut t = timer();
        let first = t.tick(100.0);
        assert_eq!(first[0], Cue::Say("First: Squat, 10 times.".into()));
        assert!(first.len() > 3);
        assert_eq!(t.tick(107.5), [Cue::Tick(3)]);
        assert!(t.tick(107.6).is_empty());
        assert_eq!(t.tick(110.0), [Cue::Go]);
        assert!(t.tick(900.0).is_empty() && t.left(900.0).is_none());
        t.next(900.0);
        assert!(matches!(&t.tick(900.0)[0], Cue::Say(s) if s.starts_with("Rest. Next: Side plank, 30 s each side")));
        assert_eq!(t.tick(915.0), [Cue::Go]);
        assert_eq!(t.tick(930.0), [Cue::Half]);
        assert_eq!(t.tick(945.0), [Cue::End, Cue::Say("Now the other side.".into())]);
        assert!(t.stage().unwrap().second_side);
        t.next(950.0);
        t.tick(950.0);
        // The phone slept through the side and through the rest.
        assert_eq!(t.tick(1100.0), [Cue::Go]);
        for _ in 0..5 {
            t.next(1100.0);
        }
        assert_eq!((t.tick(1100.0), t.finished()), (vec![Cue::Done], true));
        assert!(t.tick(1101.0).is_empty());
    }

    #[test]
    fn pause_back_and_more_rest() {
        let mut t = timer();
        t.tick(100.0);
        t.pause(104.0);
        assert!(t.tick(500.0).is_empty() && t.is_paused());
        t.resume(500.0);
        assert_eq!(t.left(500.0), Some(6.0));
        t.more_rest(20);
        assert_eq!(t.left(500.0), Some(26.0));
        t.next(500.0);
        t.back(501.0);
        assert_eq!((t.place(), t.stage().unwrap().kind), (0, Kind::Ready));
    }

    #[test]
    fn stays_sound_whatever_is_pressed() {
        for seed in 1..200_u64 {
            let (mut t, mut now, mut r) = (timer(), 100.0, seed);
            for _ in 0..60 {
                r = r.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                match (r >> 33) % 7 {
                    0 => t.next(now),
                    1 => t.back(now),
                    2 => t.pause(now),
                    3 => t.resume(now),
                    4 => t.more_rest(15),
                    _ => now += ((r >> 40) % 400) as f64 / 10.0,
                }
                let (place, paused) = (t.place(), t.is_paused());
                t.tick(now);
                assert!(t.place() >= place && t.place() <= t.stages().len());
                assert!(!paused || t.place() == place);
                assert_eq!(t.finished(), t.stage().is_none());
                let whole = t.stage().and_then(|s| s.seconds).map(f64::from);
                assert!(t.spent(now) >= 0.0);
                assert!(t.left(now).is_none_or(|l| l >= 0.0 && whole.is_some_and(|w| l <= w)), "{seed}");
            }
        }
    }
}
