// SPDX-License-Identifier: Apache-2.0
//! What a watch with our app shows: the phase, the seconds of motion, a title and a few values,
//! one to a line. The watch has its own heart rate. A line that begins with `!` is an alert, one
//! that begins with `>` is what matters most now, and one with `@` says whether others see where I am.

use paceborne_core::{
    units::clock,
    workout::{Goal, Length, Position},
    Phase,
};
use paceborne_device::wrist::message;
use paceborne_formats::course::Turn;
use paceborne_session::{Buzz, RaceState, State, WayState};
use paceborne_words::{say, t};

/// A turn further away than this is no news.
const NEAR_M: f64 = 400.0;

/// Whether others see where I am: `None` when it cannot be begun from the watch.
pub type Shown = Option<bool>;

pub fn words(state: &State, title: &str, shown: Shown) -> Vec<u8> {
    let live = &state.live;
    let phase = match live.phase {
        Phase::Ready => "ready",
        Phase::Running => "running",
        Phase::Paused => "paused",
        Phase::Resting => "resting",
        Phase::Finished => "finished",
    };
    let on = !matches!(live.phase, Phase::Ready | Phase::Finished);
    let speed = live.speed.filter(|_| live.phase == Phase::Running).or(live.avg_speed);
    let chase = state.mission.as_ref().and_then(|m| m.chase.as_ref());
    let mut title = title.to_string();
    let mut lines = Vec::new();
    if !on {
    } else if let Some(c) = chase {
        lines.push(say!(">Go faster: {} s", c.left.ceil()));
    } else if let Some((name, line)) = state.way.as_ref().and_then(|w| way(w, state)) {
        title = name;
        lines.push(line);
    } else if let Some(r) = &state.race {
        title = r.name.clone();
        lines.push(race(r, state));
    } else if let Some(w) = &state.workout {
        title = say!("{} \u{b7} {} of {}", short(&w.label, 20), w.index, w.of);
        lines.extend(step(w));
    }
    if let (true, Some((goal, side)), None) = (on, state.hold, chase) {
        lines.push(hold(goal, side, state));
    }
    if live.meters > 0.0 || speed.is_some() {
        lines.push(state.units.distance_named(live.meters));
        lines.extend(
            speed.map(|v| format!("{} {}", state.units.rate(live.sport, Some(v)), state.units.rate_name(live.sport))),
        );
    }
    // A long title must not push out the values.
    let title = short(&title, 30);
    let seconds = (live.moving_s as u64).to_string();
    let mut all = vec![phase, &seconds, &title];
    all.extend(shown.filter(|_| on).map(|on| if on { "@on" } else { "@off" }));
    all.extend(lines.iter().map(String::as_str));
    message(&all)
}

fn short(text: &str, most: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(most).collect::<String>().trim_end().to_string()
}

/// What is left of a step of the workout. A step without an end has only its name.
fn step(w: &Position) -> Option<String> {
    Some(match w.left? {
        Length::Seconds(s) => say!(">{} left", clock(s.ceil())),
        Length::Meters(m) => say!(">{} m left", m.ceil()),
        Length::Open => return None,
    })
}

fn hold(goal: Goal, side: i8, state: &State) -> String {
    match (goal, side) {
        (Goal::Speed(..), -1) => t(">Faster").into(),
        (Goal::Speed(..), 1) => t(">Slower").into(),
        (_, -1) => t(">A little harder").into(),
        (_, 1) => t(">Easier").into(),
        (Goal::Speed(low, high), _) => {
            let sport = state.live.sport;
            format!(
                "{}\u{2013}{} {}",
                state.units.rate(sport, Some(low)),
                state.units.rate(sport, Some(high)),
                state.units.rate_name(sport)
            )
        }
        (Goal::Heart(low, high), _) => format!("{low}\u{2013}{high} bpm"),
        (Goal::Power(low, high), _) => format!("{low}\u{2013}{high} W"),
    }
}

fn race(r: &RaceState, state: &State) -> String {
    let gap = r.ahead.map(|a| {
        let s = a.abs().round();
        let size = if s < 60.0 { format!("{s} s") } else { clock(s) };
        match a.round() {
            0.0 => t("even").into(),
            a if a > 0.0 => say!("{size} ahead"),
            _ => say!("{size} behind"),
        }
    });
    match (r.finished, gap) {
        (true, None) => say!(">{}, first time", clock(r.seconds)),
        (true, Some(gap)) => format!(">{}, {gap}", clock(r.seconds)),
        (false, Some(gap)) => say!(">{gap}, {} left", state.units.height(r.left)),
        (false, None) => say!(">{} left", state.units.height(r.left)),
    }
}

/// A turn that is near, or the way back to the route.
fn way(w: &WayState, state: &State) -> Option<(String, String)> {
    let near = |m: f64| state.units.height((m / 10.0).round() * 10.0);
    if w.finished {
        return None;
    }
    if w.is_off {
        return Some((t("Off the route").into(), say!(">It is {} away", near(w.back.0))));
    }
    let (cue, meters) = w.next.as_ref().filter(|(_, m)| *m <= NEAR_M)?;
    let turn = match cue.turn {
        Turn::Left => t("Left"),
        Turn::SlightLeft => t("Keep left"),
        Turn::SharpLeft => t("Sharp left"),
        Turn::Right => t("Right"),
        Turn::SlightRight => t("Keep right"),
        Turn::SharpRight => t("Sharp right"),
        Turn::Straight => t("Straight on"),
        Turn::UTurn => t("Turn round"),
        _ => return None,
    };
    Some((w.name.clone(), say!(">{turn} in {}", near(*meters))))
}

pub fn alert(buzz: Buzz) -> &'static [u8] {
    match buzz {
        Buzz::Short => b"!short",
        Buzz::Long => b"!long",
        Buzz::Alarm => b"!alarm",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::{workout::StepKind, Live};
    use paceborne_formats::course::Cue;

    fn running() -> State {
        let live = Live { phase: Phase::Running, moving_s: 95.4, meters: 412.0, ..Live::default() };
        State { live, ..State::default() }
    }

    fn told(state: &State) -> Vec<String> {
        let text = String::from_utf8(words(state, "Morning run", None)).unwrap();
        text.lines().map(String::from).collect()
    }

    #[test]
    fn a_plain_run_has_its_distance() {
        assert_eq!(told(&running()), ["running", "95", "Morning run", "0.41 km"]);
        assert_eq!(words(&running(), "Run", Some(false)), b"running\n95\nRun\n@off\n0.41 km");
        assert_eq!(words(&State::default(), "Run", Some(true)), b"ready\n0\nRun");
    }

    #[test]
    fn a_workout_shows_its_step_and_what_to_change() {
        let mut state = running();
        state.workout = Some(Position {
            label: "Hard".into(),
            kind: StepKind::Work,
            index: 3,
            of: 8,
            left: Some(Length::Seconds(79.6)),
            done: 0.5,
            seconds: 80.0,
            goal: None,
            station: None,
            next: None,
        });
        state.hold = Some((Goal::Heart(150, 165), 0));
        assert_eq!(told(&state)[2..5], ["Hard \u{b7} 3 of 8", ">1:20 left", "150\u{2013}165 bpm"]);
        state.hold = Some((Goal::Speed(3.0, 3.5), -1));
        assert_eq!(told(&state)[4], ">Faster");
    }

    #[test]
    fn a_race_shows_who_leads() {
        let mut state = running();
        state.race = Some(RaceState { name: "Bridge".into(), left: 320.0, ahead: Some(-4.2), ..RaceState::default() });
        assert_eq!(told(&state)[2..4], ["Bridge", ">4 s behind, 320 m left"]);
    }

    #[test]
    fn a_turn_is_shown_when_it_is_near() {
        let mut state = running();
        let turn = |m| Some((Cue { turn: Turn::SlightLeft, ..Cue::default() }, m));
        state.way = Some(WayState { name: "Harbour".into(), next: turn(118.0), ..WayState::default() });
        assert_eq!(told(&state)[2..4], ["Harbour", ">Keep left in 120 m"]);
        state.way.as_mut().unwrap().next = turn(900.0);
        assert_eq!(told(&state)[2], "Morning run");
    }
}
