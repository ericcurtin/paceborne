// SPDX-License-Identifier: Apache-2.0
//! Workouts made of steps, such as intervals, and the guide that leads through them.

use crate::units::Units;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepKind {
    WarmUp,
    #[default]
    Work,
    Recover,
    Walk,
    CoolDown,
}

impl StepKind {
    pub fn name(self) -> &'static str {
        match self {
            StepKind::WarmUp => "Warm up",
            StepKind::Work => "Work",
            StepKind::Recover => "Recover",
            StepKind::Walk => "Walk",
            StepKind::CoolDown => "Cool down",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Length {
    Seconds(f64),
    Meters(f64),
    /// Until the lap button is pressed.
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Goal {
    /// Metres per second, from slow to fast.
    Speed(f64, f64),
    Heart(u8, u8),
    Power(u16, u16),
}

impl Goal {
    /// Below, in or above the range. Nothing without a value.
    pub fn side(self, speed: Option<f64>, heart: Option<u8>, power: Option<u16>) -> Option<i8> {
        Some(match self {
            Goal::Speed(low, high) => compare(speed?, low, high),
            Goal::Heart(low, high) => compare(f64::from(heart?), f64::from(low), f64::from(high)),
            Goal::Power(low, high) => compare(f64::from(power?), f64::from(low), f64::from(high)),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub kind: StepKind,
    pub length: Length,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<Goal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub station: Option<Station>,
}

/// An exercise in a circuit or a hybrid race. It ends when the lap button is pressed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    pub name: String,
    pub meters: Option<u32>,
    pub times: Option<u32>,
    pub kg: Option<f32>,
}

impl Station {
    /// Such as "50 m, 100 kg".
    pub fn load(&self, weights: Units) -> String {
        let parts = [
            self.meters.map(|m| format!("{m} m")),
            self.times.map(|n| paceborne_words::say!("{n} times")),
            self.kg.map(|kg| weights.load(f64::from(kg))),
        ];
        parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    pub fn is_run(&self) -> bool {
        self.name.trim().to_lowercase().starts_with("run")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    Once(Step),
    Repeat { times: u32, steps: Vec<Step> },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workout {
    pub name: String,
    pub about: String,
    pub parts: Vec<Part>,
}

impl Step {
    pub fn new(kind: StepKind, length: Length) -> Step {
        Step { kind, length, goal: None, station: None }
    }

    pub fn at(station: Station) -> Step {
        Step { station: Some(station), ..Step::new(StepKind::Work, Length::Open) }
    }

    pub fn name(&self) -> &str {
        self.station.as_ref().map(|s| s.name.trim()).filter(|n| !n.is_empty()).unwrap_or_else(|| self.kind.name())
    }
}

/// A step in its place, such as the third of eight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    pub step: Step,
    pub round: u32,
    pub rounds: u32,
}

impl Placed {
    pub fn label(&self) -> String {
        let name = self.step.name();
        if self.rounds > 1 {
            paceborne_words::say!("{name} {} of {}", self.round, self.rounds)
        } else {
            name.into()
        }
    }

    /// The name with what is to do at a station.
    pub fn full(&self, weights: Units) -> String {
        let load = self.step.station.as_ref().map(|s| s.load(weights)).filter(|l| !l.is_empty());
        load.map_or_else(|| self.label(), |load| format!("{}, {load}", self.label()))
    }
}

impl Workout {
    pub fn steps(&self) -> Vec<Placed> {
        let mut out = Vec::new();
        for part in &self.parts {
            match part {
                Part::Once(step) => out.push(Placed { step: step.clone(), round: 1, rounds: 1 }),
                Part::Repeat { times, steps } => {
                    for round in 1..=(*times).min(200) {
                        out.extend(steps.iter().map(|s| Placed { step: s.clone(), round, rounds: *times }));
                    }
                }
            }
        }
        out
    }

    /// Seconds, with a guess for steps that go by distance.
    pub fn seconds(&self, speed: f64) -> f64 {
        self.steps()
            .iter()
            .map(|p| match p.step.length {
                Length::Seconds(s) => s,
                Length::Meters(m) => m / speed.max(0.5),
                Length::Open => 0.0,
            })
            .sum()
    }

    /// `rounds` times hard and easy, between a warm-up and a cool-down.
    pub fn intervals(name: &str, warm: f64, rounds: u32, hard: Length, easy: Length, cool: f64) -> Workout {
        let step = Step::new;
        Workout {
            name: name.into(),
            about: String::new(),
            parts: vec![
                Part::Once(step(StepKind::WarmUp, Length::Seconds(warm))),
                Part::Repeat { times: rounds, steps: vec![step(StepKind::Work, hard), step(StepKind::Recover, easy)] },
                Part::Once(step(StepKind::CoolDown, Length::Seconds(cool))),
            ],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    Step(Placed),
    /// The step ends in this many seconds.
    Soon(u32),
    TooSlow,
    TooFast,
    /// Inside the range again.
    Back,
    Done,
}

/// Leads through a workout. Give it time and distance in motion once a second.
#[derive(Clone, Debug)]
pub struct Guide {
    steps: Vec<Placed>,
    at: usize,
    from: (f64, f64),
    now: (f64, f64),
    warned: bool,
    off_since: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub label: String,
    pub kind: StepKind,
    pub index: usize,
    pub of: usize,
    /// What is left, in seconds or metres.
    pub left: Option<Length>,
    /// 0 to 1.
    pub done: f64,
    /// Since the step began.
    #[serde(default)]
    pub seconds: f64,
    pub goal: Option<Goal>,
    #[serde(default)]
    pub station: Option<Station>,
    pub next: Option<Placed>,
}

impl Guide {
    pub fn new(workout: &Workout) -> Guide {
        Guide { steps: workout.steps(), at: 0, from: (0.0, 0.0), now: (0.0, 0.0), warned: false, off_since: None }
    }

    pub fn start(&self) -> Option<Say> {
        self.steps.first().cloned().map(Say::Step)
    }

    fn left(&self) -> Option<(Length, f64)> {
        let step = self.steps.get(self.at)?;
        let (s, m) = (self.now.0 - self.from.0, self.now.1 - self.from.1);
        Some(match step.step.length {
            Length::Seconds(all) => (Length::Seconds((all - s).max(0.0)), s / all.max(1.0)),
            Length::Meters(all) => (Length::Meters((all - m).max(0.0)), m / all.max(1.0)),
            // The end of a run in a circuit is pressed too, but how much of it is done is known.
            Length::Open => {
                let run = step.step.station.as_ref().filter(|s| s.is_run()).and_then(|s| s.meters);
                (Length::Open, run.map_or(0.0, |all| m / f64::from(all.max(1))))
            }
        })
    }

    pub fn tick(
        &mut self,
        seconds: f64,
        meters: f64,
        speed: Option<f64>,
        heart: Option<u8>,
        power: Option<u16>,
    ) -> Vec<Say> {
        let mut out = Vec::new();
        self.now = (seconds, meters);
        let Some((left, _)) = self.left() else { return out };
        match left {
            Length::Seconds(s) if s <= 0.0 => out.extend(self.skip()),
            Length::Meters(m) if m <= 0.0 => out.extend(self.skip()),
            Length::Seconds(s) if s <= 10.0 && !self.warned => {
                self.warned = true;
                let long = matches!(self.steps[self.at].step.length, Length::Seconds(all) if all >= 25.0);
                if long {
                    out.push(Say::Soon(s.ceil() as u32));
                }
            }
            _ => out.extend(self.check_goal(speed, heart, power)),
        }
        out
    }

    fn check_goal(&mut self, speed: Option<f64>, heart: Option<u8>, power: Option<u16>) -> Option<Say> {
        let side = self.steps[self.at].step.goal?.side(speed, heart, power)?;
        // The first half minute is for getting there, and after that one word every half minute is enough.
        if side == 0 || self.now.0 - self.from.0 < 20.0 {
            self.off_since = None;
            return None;
        }
        let since = *self.off_since.get_or_insert(self.now.0);
        if self.now.0 - since < 10.0 {
            return None;
        }
        self.off_since = Some(self.now.0 + 20.0);
        Some(if side < 0 { Say::TooSlow } else { Say::TooFast })
    }

    /// To the next step, also when the lap button is pressed.
    pub fn skip(&mut self) -> Option<Say> {
        if self.at >= self.steps.len() {
            return None;
        }
        self.at += 1;
        self.from = self.now;
        self.warned = false;
        self.off_since = None;
        Some(self.steps.get(self.at).cloned().map_or(Say::Done, Say::Step))
    }

    pub fn is_done(&self) -> bool {
        self.at >= self.steps.len()
    }

    pub fn position(&self) -> Option<Position> {
        let placed = self.steps.get(self.at)?;
        let (left, done) = self.left()?;
        Some(Position {
            label: placed.label(),
            kind: placed.step.kind,
            index: self.at + 1,
            of: self.steps.len(),
            left: (left != Length::Open).then_some(left),
            done: done.clamp(0.0, 1.0),
            seconds: self.now.0 - self.from.0,
            goal: placed.step.goal,
            station: placed.step.station.clone(),
            next: self.steps.get(self.at + 1).cloned(),
        })
    }
}

/// Watches one range all the way. It warns after ten seconds outside, not more often than every
/// half minute, and says once when the runner is back inside.
#[derive(Clone, Debug)]
pub struct Hold {
    goal: Goal,
    side: i8,
    since: f64,
    warned: bool,
    next: f64,
}

impl Hold {
    /// A pulse needs minutes to rise, a pace does not.
    const WARM_UP: (f64, f64) = (180.0, 20.0);

    pub fn new(goal: Goal) -> Hold {
        Hold { goal, side: 0, since: 0.0, warned: false, next: 0.0 }
    }

    pub fn goal(&self) -> Goal {
        self.goal
    }

    /// Give it the seconds in motion.
    pub fn tick(&mut self, seconds: f64, speed: Option<f64>, heart: Option<u8>, power: Option<u16>) -> Option<Say> {
        let side = self.goal.side(speed, heart, power)?;
        if side != self.side {
            (self.side, self.since) = (side, seconds);
        }
        let start = if matches!(self.goal, Goal::Heart(..)) && side < 0 { Hold::WARM_UP.0 } else { Hold::WARM_UP.1 };
        if seconds < start || seconds - self.since < if side == 0 { 3.0 } else { 10.0 } {
            return None;
        }
        if side == 0 {
            return std::mem::take(&mut self.warned).then_some(Say::Back);
        }
        if seconds < self.next {
            return None;
        }
        (self.warned, self.next) = (true, seconds + 30.0);
        Some(if side < 0 { Say::TooSlow } else { Say::TooFast })
    }
}

fn compare(value: f64, low: f64, high: f64) -> i8 {
    if value < low {
        -1
    } else {
        i8::from(value > high)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leads_through_intervals() {
        let w = Workout::intervals("4 × 1 min", 300.0, 4, Length::Seconds(60.0), Length::Meters(200.0), 300.0);
        assert_eq!(w.steps().len(), 10);
        assert_eq!(w.steps()[3].label(), "Work 2 of 4");
        let mut guide = Guide::new(&w);
        let mut said = vec![guide.start().unwrap()];
        for s in 0..2000 {
            said.extend(guide.tick(f64::from(s), f64::from(s) * 2.5, Some(2.5), None, None));
        }
        assert_eq!(said.iter().filter(|s| matches!(s, Say::Step(_))).count(), 10);
        assert_eq!(said.iter().filter(|s| matches!(s, Say::Soon(_))).count(), 6);
        assert_eq!(said.last(), Some(&Say::Done));
        assert!(guide.is_done() && guide.position().is_none());
    }

    #[test]
    fn a_range_is_watched_all_the_way() {
        let mut hold = Hold::new(Goal::Speed(2.5, 3.0));
        let speed = |s: u32| if (100..160).contains(&s) { 3.6 } else { 2.8 };
        let said: Vec<_> =
            (0..300).filter_map(|s| hold.tick(f64::from(s), Some(speed(s)), None, None).map(|say| (s, say))).collect();
        assert_eq!(said, [(110, Say::TooFast), (140, Say::TooFast), (163, Say::Back)]);
        // A pulse that is still rising is no fault, one that is too high from the start is.
        let mut low = Hold::new(Goal::Heart(140, 150));
        assert!((0..170).all(|s| low.tick(f64::from(s), None, Some(110), None).is_none()));
        let mut high = Hold::new(Goal::Heart(140, 150));
        assert!((0..60).any(|s| high.tick(f64::from(s), None, Some(170), None) == Some(Say::TooFast)));
    }

    #[test]
    fn says_when_the_goal_is_missed_but_not_all_the_time() {
        let step = Step {
            kind: StepKind::Work,
            length: Length::Seconds(300.0),
            goal: Some(Goal::Heart(140, 150)),
            station: None,
        };
        let w = Workout { parts: vec![Part::Once(step)], ..Workout::default() };
        let mut guide = Guide::new(&w);
        let mut slow = 0;
        for s in 0..200 {
            slow += guide.tick(f64::from(s), 0.0, None, Some(120), None).iter().filter(|s| **s == Say::TooSlow).count();
        }
        assert!((3..=7).contains(&slow), "{slow}");
        // Without a heart rate nothing is said about it.
        let mut guide = Guide::new(&w);
        assert!((0..200).all(|s| guide.tick(f64::from(s), 0.0, None, None, None).is_empty()));
    }

    #[test]
    fn stations_say_what_is_to_do() {
        let sled = Station { name: "Sled push".into(), meters: Some(50), kg: Some(102.5), ..Station::default() };
        let run = Station { name: "Run".into(), meters: Some(1000), ..Station::default() };
        assert!(run.is_run() && !sled.is_run());
        let parts = vec![Part::Once(Step::at(run)), Part::Once(Step::at(sled))];
        let mut guide = Guide::new(&Workout { parts, ..Workout::default() });
        guide.tick(900.0, 2000.0, None, None, None);
        let at = guide.position().unwrap();
        assert_eq!(
            (at.label.as_str(), at.next.map(|n| n.full(Units::Metric))),
            ("Run", Some("Sled push, 50 m, 102.5 kg".into()))
        );
        assert_eq!((at.seconds, at.done), (900.0, 1.0));
        guide.skip();
        assert_eq!(guide.position().unwrap().station.unwrap().meters, Some(50));
        assert_eq!(guide.skip(), Some(Say::Done));
    }
}
