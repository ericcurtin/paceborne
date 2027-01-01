// SPDX-License-Identifier: Apache-2.0
//! The sessions of a plan as workouts with steps.

use super::{Aim, Kind, Session};
use crate::{athlete::Athlete, race};
use paceborne_core::{
    sport::Sport,
    workout::{Goal, Length, Part, Step, StepKind, Workout},
};
use serde::{Deserialize, Serialize};

/// What the steps can aim at. Everything is optional; without it the words say how it should feel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Targets {
    /// The running index of a recent race, see `race::running_index`.
    pub index: Option<f64>,
    pub athlete: Athlete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Load {
    Easy,
    Tempo,
    Interval,
    Event(Aim),
}

impl Targets {
    /// Easy running lies at about 60 to 72 % of the maximal oxygen uptake, tempo at 84 to 90 %,
    /// intervals at 95 to 100 % (Daniels). Riding uses shares of the threshold power (Coggan).
    fn goal(&self, sport: Sport, load: Load) -> Option<Goal> {
        if sport.is_ride() {
            let watts = self.athlete.threshold_power?;
            let (low, high) = match load {
                Load::Easy => (0.56, 0.75),
                Load::Tempo => (0.84, 0.97),
                Load::Interval => (1.06, 1.18),
                Load::Event(Aim::RideForty) => (0.80, 0.92),
                Load::Event(_) => (0.62, 0.76),
            };
            return Some(Goal::Power((watts * low).round() as u16, (watts * high).round() as u16));
        }
        // Speeds are known for running only, and in the water the heart beats slower.
        if matches!(sport, Sport::PoolSwim | Sport::OpenSwim) {
            return None;
        }
        if let Some(index) = self.index.filter(|i| on_foot(sport) && (15.0..90.0).contains(i)) {
            let at = |share: f64| race::speed_at(index * share);
            let (low, high) = match load {
                Load::Easy => (at(0.58), at(0.72)),
                Load::Tempo => (at(0.84), at(0.90)),
                Load::Interval => (at(0.95), at(1.01)),
                Load::Event(aim) => {
                    let meters = aim.event().unwrap_or(10_000.0);
                    let speed = meters / race::time_for(index, meters);
                    (speed * 0.975, speed * 1.02)
                }
            };
            return Some(Goal::Speed(low, high));
        }
        // Heart rate follows too slowly for short hard parts, so it only guides the easy ones.
        let (rest, max) = (self.athlete.rest_heart()?, self.athlete.max_heart()?.value);
        let beat = |share: f64| (rest + share * (max - rest)).round() as u8;
        (load == Load::Easy).then(|| Goal::Heart(beat(0.50), beat(0.72)))
    }
}

fn on_foot(sport: Sport) -> bool {
    sport.is_run() || sport.is_walk()
}

fn step(kind: StepKind, seconds: f64, goal: Option<Goal>) -> Step {
    Step { goal, ..Step::new(kind, Length::Seconds(seconds)) }
}

/// Seconds of all steps for which `wanted` holds, in minutes. Metres are taken at 3 m/s.
pub fn minutes_of(workout: &Workout, wanted: impl Fn(StepKind) -> bool) -> f64 {
    let seconds = |s: &Step| match s.length {
        Length::Seconds(s) => s,
        Length::Meters(m) => m / 3.0,
        Length::Open => 0.0,
    };
    workout.steps().iter().filter(|p| wanted(p.step.kind)).map(|p| seconds(&p.step)).sum::<f64>() / 60.0
}

pub fn scale(workout: &Workout, share: f64) -> Workout {
    let mut w = workout.clone();
    for part in &mut w.parts {
        match part {
            Part::Repeat { times, .. } => *times = ((f64::from(*times) * share).round() as u32).max(1),
            Part::Once(step) => {
                if let Length::Seconds(s) = &mut step.length {
                    *s = ((*s * share / 60.0).round() * 60.0).max(if *s >= 300.0 { 300.0 } else { *s });
                }
            }
        }
    }
    w
}

/// To the half minute, from eight minutes on to the whole one.
fn round(minutes: f64) -> f64 {
    if minutes >= 8.0 {
        minutes.round()
    } else {
        (minutes * 2.0).round() / 2.0
    }
}

fn talk(sport: Sport) -> &'static str {
    if sport.is_ride() {
        "Light pressure on the pedals. You can speak in whole sentences."
    } else if !on_foot(sport) {
        "So easy that you could go on for much longer. Your breath stays calm."
    } else {
        "So easy that you can speak in whole sentences. Walking up a hill is fine."
    }
}

/// Sessions of one kind of movement.
pub fn steady(kind: Kind, sport: Sport, minutes: f64, targets: &Targets) -> (Workout, String) {
    let minutes = minutes.round().max(10.0);
    let seconds = minutes * 60.0;
    if kind == Kind::Walk {
        let parts = vec![Part::Once(step(StepKind::Walk, seconds, None))];
        let about = "Brisk enough to breathe deeper, easy enough to talk.".into();
        let purpose = "Adds time on your feet without the impact of running.".into();
        return (Workout { name: format!("{minutes} min brisk walk"), about, parts }, purpose);
    }
    let goal = targets.goal(sport, Load::Easy);
    let long = kind.is_long();
    let name = format!("{minutes} min {}", if long { "long and easy" } else { "easy" });
    let parts = vec![Part::Once(step(StepKind::Work, seconds, goal))];
    let purpose = match (long, sport.is_ride()) {
        _ if !sport.is_ride() && !on_foot(sport) => "Builds endurance and spares your legs the impact of running.",
        (true, true) => "Teaches your body to burn fat and your seat to stay in the saddle.",
        (true, false) => "Makes you last longer, the most important run of the week.",
        (false, true) => "Builds endurance while you recover from the harder rides.",
        (false, false) => "Builds endurance while you recover from the harder runs.",
    };
    let about = if long && minutes >= 90.0 {
        format!("{} Take water, and something to eat every half hour.", talk(sport))
    } else {
        talk(sport).into()
    };
    (Workout { name, about, parts }, purpose.into())
}

/// Easy with six quick parts of 20 seconds.
pub fn strides(sport: Sport, minutes: f64, targets: &Targets) -> (Workout, String) {
    let quick = 6.0 * 80.0;
    let easy = (minutes.round() * 60.0 - quick).max(900.0);
    let parts = vec![
        Part::Once(step(StepKind::WarmUp, easy, targets.goal(sport, Load::Easy))),
        Part::Repeat { times: 6, steps: vec![step(StepKind::Work, 20.0, None), step(StepKind::Recover, 60.0, None)] },
    ];
    let about = "Easy, then six times 20 seconds quick and relaxed, never a sprint.".to_string();
    let name = format!("{} min easy with strides", ((easy + quick) / 60.0).round());
    (Workout { name, about, parts }, "Keeps your legs quick without making you tired.".into())
}

/// A long session with blocks at the pace of the event in its second half.
pub fn long_with_pace(aim: Aim, minutes: f64, work: f64, targets: &Targets) -> (Workout, String) {
    let sport = aim.sport();
    let blocks = (work / 15.0).ceil().clamp(1.0, 4.0);
    let each = round(work / blocks);
    let easy = targets.goal(sport, Load::Easy);
    let rest = (minutes - blocks * (each + 5.0)).max(20.0);
    let parts = vec![
        Part::Once(step(StepKind::WarmUp, (rest * 0.75).round() * 60.0, easy)),
        Part::Repeat {
            times: blocks as u32,
            steps: vec![
                step(StepKind::Work, each * 60.0, targets.goal(sport, Load::Event(aim))),
                step(StepKind::Recover, 300.0, easy),
            ],
        },
        Part::Once(step(StepKind::CoolDown, (rest * 0.25).round().max(5.0) * 60.0, easy)),
    ];
    let name = format!("{} min long, {blocks} × {each} min at event pace", minutes.round());
    let about = "Start easy. The blocks feel controlled, like the first half of the event.".into();
    (Workout { name, about, parts }, "Shows your body the pace of the event when it is already tired.".into())
}

/// A session with `work` minutes of hard work, warm-up and cool-down included.
pub fn hard(aim: Aim, kind: Kind, work: f64, targets: &Targets) -> (Workout, String) {
    let sport = aim.sport();
    let ride = sport.is_ride();
    // Repeats, minutes of work and of rest, what the work aims at.
    let (times, each, rest, load) = match kind {
        Kind::Hills => ((work * 0.5).round().clamp(4.0, 10.0), 1.0, 2.0, None),
        Kind::Intervals if work < 8.0 => ((work / 1.0).round().max(4.0), 1.0, 1.5, Some(Load::Interval)),
        Kind::Intervals if work < 14.0 => ((work / 2.0).round(), 2.0, 2.0, Some(Load::Interval)),
        Kind::Intervals => {
            let each = if ride || work > 20.0 { 4.0 } else { 3.0 };
            ((work / each).round().clamp(3.0, 7.0), each, 3.0, Some(Load::Interval))
        }
        Kind::EventPace => {
            let each = match aim {
                Aim::Five => 3.0,
                Aim::Ten => 6.0,
                _ => 10.0,
            };
            let times = (work / each).round().max(1.0);
            (times, round(work / times), if each > 6.0 { 3.0 } else { 2.0 }, Some(Load::Event(aim)))
        }
        _ => {
            let times = (work / 15.0).ceil().clamp(1.0, 4.0);
            (times, round(work / times), 3.0, Some(Load::Tempo))
        }
    };
    let goal = load.and_then(|l| targets.goal(sport, l));
    let easy = targets.goal(sport, Load::Easy);
    let mut parts = vec![Part::Once(step(StepKind::WarmUp, if work < 16.0 { 600.0 } else { 900.0 }, easy))];
    if times > 1.0 {
        let steps = vec![step(StepKind::Work, each * 60.0, goal), step(StepKind::Recover, rest * 60.0, None)];
        parts.push(Part::Repeat { times: times as u32, steps });
    } else {
        parts.push(Part::Once(step(StepKind::Work, each * 60.0, goal)));
    }
    parts.push(Part::Once(step(StepKind::CoolDown, if work < 16.0 { 300.0 } else { 600.0 }, easy)));
    let what = match kind {
        Kind::Hills if ride => "seated climb",
        Kind::Hills => "uphill",
        Kind::Tempo => "tempo",
        Kind::EventPace => "event pace",
        _ => "hard",
    };
    let name = if times > 1.0 { format!("{times} × {each} min {what}") } else { format!("{each} min {what}") };
    let about = match kind {
        Kind::Hills if ride => "Stay seated in a big gear, about 60 turns a minute. Roll back down to recover.",
        Kind::Hills => "Strong but not sprinting, tall and with short steps. Walk back down.",
        Kind::Tempo => "Comfortably hard: a few words are possible, a talk is not.",
        Kind::EventPace => "The pace of your event, even and calm.",
        _ => "Hard, but the last one is as quick as the first. Move easily in between.",
    };
    let purpose = match kind {
        Kind::Hills => "Builds strength with little impact.",
        Kind::Tempo => "Raises the pace that you can hold for a long time.",
        Kind::EventPace => "Makes the pace of the event feel familiar.",
        _ => "Raises how much oxygen your body can use.",
    };
    (Workout { name, about: about.into(), parts }, purpose.into())
}

/// Jogging pieces with walks between them. `part` goes from 0 in the first week to 1 in the last:
/// the pieces grow from one minute to half an hour, and all jogging together from 8 to 30 minutes.
pub fn walk_run(part: f64) -> (Workout, String) {
    let part = part.clamp(0.0, 1.0);
    let piece = round((30.0f64.ln() * part).exp());
    let all = 8.0 + 22.0 * part;
    let times = (all / piece).round().max(1.0);
    let piece = if times > 1.0 { piece } else { round(all) };
    let walk = (piece * 0.6).clamp(1.0, 2.5);
    let mut parts = vec![Part::Once(step(StepKind::WarmUp, 300.0, None))];
    if times > 1.0 {
        let steps = vec![step(StepKind::Work, piece * 60.0, None), step(StepKind::Walk, round(walk) * 60.0, None)];
        parts.push(Part::Repeat { times: times as u32, steps });
    } else {
        parts.push(Part::Once(step(StepKind::Work, piece * 60.0, None)));
    }
    parts.push(Part::Once(step(StepKind::CoolDown, 300.0, None)));
    let name = if times > 1.0 { format!("{times} × {piece} min jog") } else { format!("{piece} min jog") };
    let about = "Jog so slowly that you could talk. Walk whenever you need to.".into();
    (Workout { name, about, parts }, "Lets bones, tendons and lungs get used to running bit by bit.".into())
}

/// The same session with another sport. Hard parts keep their times. How fast they are is known only
/// for running and riding, elsewhere the words have to do.
pub fn exchanged(s: &Session, sport: Sport, targets: &Targets) -> (Kind, Workout, String) {
    if !s.kind.is_hard() {
        let kind = if s.kind.is_long() { Kind::Long } else { Kind::Easy };
        let (workout, purpose) = steady(kind, sport, s.minutes, targets);
        return (kind, workout, purpose);
    }
    let longest = s
        .workout
        .steps()
        .iter()
        .filter(|p| p.step.kind == StepKind::Work)
        .fold(0.0f64, |a, p| a.max(if let Length::Seconds(s) = p.step.length { s } else { 0.0 }));
    let (kind, load, word) =
        if longest > 300.0 { (Kind::Tempo, Load::Tempo, "tempo") } else { (Kind::Intervals, Load::Interval, "hard") };
    let mut workout = s.workout.clone();
    let aim = |step: &mut Step| {
        step.goal = match step.kind {
            StepKind::Work => targets.goal(sport, load),
            StepKind::WarmUp | StepKind::CoolDown => targets.goal(sport, Load::Easy),
            _ => None,
        }
    };
    for part in &mut workout.parts {
        match part {
            Part::Once(step) => aim(step),
            Part::Repeat { steps, .. } => steps.iter_mut().for_each(aim),
        }
    }
    for old in ["seated climb", "uphill", "event pace", "tempo", "hard"] {
        if let Some(start) = workout.name.strip_suffix(old) {
            workout.name = format!("{start}{word}");
            break;
        }
    }
    let (about, purpose) = if kind == Kind::Tempo {
        (
            "Comfortably hard: a few words are possible, a talk is not.",
            "Raises the effort that you can hold for a long time.",
        )
    } else {
        (
            "Hard, but the last one is as quick as the first. Move easily in between.",
            "Raises how much oxygen your body can use.",
        )
    };
    workout.about = about.into();
    (kind, workout, purpose.into())
}

/// The event itself.
pub fn event(aim: Aim, targets: &Targets) -> (Workout, String) {
    let meters = aim.event().unwrap_or(5000.0);
    let goal = if aim == Aim::FirstFive { None } else { targets.goal(aim.sport(), Load::Event(aim)) };
    let parts = vec![Part::Once(Step { goal, ..Step::new(StepKind::Work, Length::Meters(meters)) })];
    let about = "Start slower than you want to. The second half is where the plan pays off.".into();
    (Workout { name: aim.name().into(), about, parts }, "The day you trained for.".into())
}

/// How long the event may take: from the running index, or at a modest speed.
pub fn event_minutes(aim: Aim, targets: &Targets) -> f64 {
    let meters = aim.event().unwrap_or(5000.0);
    let seconds = match targets.index {
        _ if aim.sport().is_ride() => meters / 6.5,
        Some(index) if aim != Aim::FirstFive => race::time_for(index, meters),
        _ => meters / 2.2,
    };
    (seconds / 60.0).round()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets() -> Targets {
        Targets {
            index: Some(45.0),
            athlete: Athlete {
                threshold_power: Some(200.0),
                rest_heart: Some(50.0),
                max_heart: Some(180.0),
                ..Athlete::default()
            },
        }
    }

    #[test]
    fn walks_turn_into_a_run() {
        let mut last = 0.0;
        for i in 0..=20 {
            let (w, _) = walk_run(f64::from(i) / 20.0);
            let jog = minutes_of(&w, |k| k == StepKind::Work);
            assert!(jog >= last * 0.8 && (7.0..=32.0).contains(&jog), "{i}: {} {jog}", w.name);
            last = last.max(jog);
        }
        assert_eq!(walk_run(0.0).0.name, "8 × 1 min jog");
        assert_eq!(walk_run(1.0).0.name, "30 min jog");
    }

    #[test]
    fn faster_parts_have_faster_goals() {
        let t = targets();
        let speed = |load| match t.goal(Sport::Run, load) {
            Some(Goal::Speed(a, b)) => (a, b),
            other => panic!("{other:?}"),
        };
        let (easy, tempo, quick) = (speed(Load::Easy), speed(Load::Tempo), speed(Load::Interval));
        assert!(easy.1 < tempo.0 && tempo.1 < quick.0, "{easy:?} {tempo:?} {quick:?}");
        assert!(speed(Load::Event(Aim::Marathon)).1 < speed(Load::Event(Aim::Five)).0);
        assert_eq!(t.goal(Sport::Ride, Load::Easy), Some(Goal::Power(112, 150)));
        let heart = Targets { index: None, ..t };
        assert_eq!(heart.goal(Sport::Run, Load::Easy), Some(Goal::Heart(115, 144)));
        assert_eq!(heart.goal(Sport::Run, Load::Interval), None);
        assert_eq!(Targets::default().goal(Sport::Run, Load::Easy), None);
    }

    #[test]
    fn another_sport_keeps_the_time_and_drops_what_it_cannot_aim_at() {
        let t = targets();
        let (workout, purpose) = hard(Aim::Ten, Kind::Hills, 12.0, &t);
        let hills = Session {
            id: 1,
            week: 1,
            day: crate::tests::day("2026-05-05"),
            kind: Kind::Hills,
            sport: Sport::Run,
            minutes: minutes_of(&workout, |_| true),
            workout,
            purpose,
            reason: String::new(),
            state: Default::default(),
            changed: None,
            causes: vec![],
            activity: None,
            by_hand: false,
        };
        assert_eq!(hills.workout.name, "6 × 1 min uphill");
        let goals = |s: &Session| s.workout.steps().iter().filter_map(|p| p.step.goal).collect::<Vec<_>>();
        let ride = hills.with_sport(Sport::IndoorRide, &t);
        assert_eq!(
            (ride.workout.name.as_str(), ride.kind, ride.minutes),
            ("6 × 1 min hard", Kind::Intervals, hills.minutes)
        );
        assert!(goals(&ride).contains(&Goal::Power(212, 236)), "{:?}", goals(&ride));
        assert_eq!(goals(&hills.with_sport(Sport::PoolSwim, &t)), []);
        let glide = hills.with_sport(Sport::Elliptical, &t);
        assert!(goals(&glide).iter().all(|g| matches!(g, Goal::Heart(..))) && !goals(&glide).is_empty());
    }

    #[test]
    fn hard_sessions_hold_the_work_they_should() {
        for aim in [Aim::Five, Aim::Ten, Aim::Half, Aim::RideClimb] {
            for kind in [Kind::Tempo, Kind::Intervals, Kind::EventPace] {
                for work in [6.0, 12.0, 20.0, 28.0, 40.0] {
                    let (w, purpose) = hard(aim, kind, work, &targets());
                    let got = minutes_of(&w, |k| k == StepKind::Work);
                    assert!((got - work).abs() <= work * 0.35, "{aim:?} {kind:?} {work}: {got} in {}", w.name);
                    assert!(!purpose.is_empty() && !w.about.is_empty());
                }
            }
        }
    }

    #[test]
    fn scaling_keeps_the_form() {
        let (w, _) = hard(Aim::Ten, Kind::Intervals, 20.0, &targets());
        let half = scale(&w, 0.5);
        assert_eq!(half.parts.len(), w.parts.len());
        let ratio = minutes_of(&half, |_| true) / minutes_of(&w, |_| true);
        assert!((0.4..0.7).contains(&ratio), "{ratio}");
    }
}
