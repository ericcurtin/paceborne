// SPDX-License-Identifier: Apache-2.0
//! Workouts to do, from the files of other programs: FIT workouts, the XML files of indoor cycling
//! programs, and the text files of trainers with minutes and watts.

use crate::{
    damaged,
    fit::{self, Message},
    xml::{self, Attrs, Visit},
    Error, Result,
};
use paceborne_core::{
    workout::{Goal, Length, Part, Station, Step, StepKind, Workout},
    Sport,
};

/// More steps than this are no workout.
const MOST: usize = 400;

/// What a share of the threshold stands for. Without it such aims are left out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Threshold {
    pub watts: Option<f64>,
    /// Metres per second.
    pub speed: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub sport: Sport,
    pub workout: Workout,
    /// An aim was left out, because the threshold is not known.
    pub left_out: bool,
}

/// Nothing when the file is something else, such as an activity.
pub fn read(data: &[u8], own: Threshold) -> Option<Result<Planned>> {
    if fit::is_fit(data) {
        let (list, _) = fit::messages(data).ok()?;
        return list.iter().any(|m| m.number == 27).then(|| from_fit(&list, own));
    }
    let start = String::from_utf8_lossy(&data[..data.len().min(2_000)]).to_lowercase();
    if start.contains("<workout_file") {
        return Some(from_xml(data, own));
    }
    start.contains("[course header]").then(|| from_text(&String::from_utf8_lossy(data), own))
}

/// A share of the threshold, or a value of its own, as a range.
struct Aims {
    sport: Sport,
    own: Threshold,
    left_out: bool,
}

impl Aims {
    /// `low` and `high` are shares, with 1 for the threshold.
    fn share(&mut self, low: f64, high: f64) -> Option<Goal> {
        let (low, high) = (low.min(high), low.max(high));
        if !(low > 0.0 && high < 10.0) {
            return None;
        }
        let goal = if self.sport.is_ride() {
            self.own.watts.map(|w| watts(low * w, high * w))
        } else {
            self.own
                .speed
                .map(|v| if high - low < 0.02 { (low * v * 0.98, high * v * 1.02) } else { (low * v, high * v) })
                .map(|(a, b)| Goal::Speed(a, b))
        };
        self.left_out |= goal.is_none();
        goal
    }
}

/// One value gets room to both sides.
fn watts(low: f64, high: f64) -> Goal {
    let room = if high - low < 10.0 { 10.0 } else { 0.0 };
    let whole = |w: f64| w.round().clamp(0.0, 3_000.0) as u16;
    Goal::Power(whole(low - room), whole(high + room))
}

fn from_fit(list: &[Message], own: Threshold) -> Result<Planned> {
    let head = list.iter().find(|m| m.number == 26);
    let sport = head.map_or(Sport::Run, |m| fit::sport_of(m.whole(4), m.whole(11)));
    let mut aims = Aims { sport, own, left_out: false };
    let mut parts: Vec<Part> = Vec::new();
    // At which part every step of the file begins.
    let mut begins: Vec<usize> = Vec::new();
    for m in list.iter().filter(|m| m.number == 27).take(MOST) {
        begins.push(parts.len());
        let value = m.whole(2).filter(|v| *v > 0);
        // From 6 on: go back to a step until something is reached. Only a number of times is known here.
        if m.whole(1) == Some(6) {
            let first = value.unwrap_or(0) as usize;
            let from = begins.get(first).copied().unwrap_or(0).min(parts.len());
            let times = m.whole(4).unwrap_or(1).clamp(1, 99) as u32;
            repeat(&mut parts, from, times);
            continue;
        }
        let length = match (m.whole(1), value) {
            (Some(0), Some(ms)) => Length::Seconds(ms as f64 / 1000.0),
            (Some(1), Some(cm)) => Length::Meters(cm as f64 / 100.0),
            _ => Length::Open,
        };
        let name = m.text(0).unwrap_or_default().trim();
        let kind = match m.whole(7) {
            Some(1 | 4) if name == StepKind::Walk.name() => StepKind::Walk,
            Some(1 | 4) => StepKind::Recover,
            Some(2) => StepKind::WarmUp,
            Some(3) => StepKind::CoolDown,
            _ => StepKind::Work,
        };
        let goal = match (m.whole(3), m.whole(5), m.whole(6)) {
            (Some(0), Some(a), Some(b)) if b > 0 => Some(Goal::Speed(a as f64 / 1000.0, b as f64 / 1000.0)),
            (Some(1), Some(a), Some(b)) if a > 100 && b > a => {
                Some(Goal::Heart((a - 100).min(250) as u8, (b - 100).min(250) as u8))
            }
            (Some(4), Some(a), Some(b)) if a >= 1000 && b > a => Some(watts((a - 1000) as f64, (b - 1000) as f64)),
            (Some(4), Some(a), Some(b)) if a > 0 && b >= a && b < 1000 => {
                aims.share(a as f64 / 100.0, b as f64 / 100.0)
            }
            _ => None,
        };
        let is_station = sport == Sport::Hybrid && length == Length::Open && !name.is_empty();
        let station = is_station.then(|| Station { name: name.into(), ..Station::default() });
        parts.push(Part::Once(Step { kind, length, goal, station }));
    }
    done(sport, head.and_then(|m| m.text(8)).unwrap_or_default(), "", parts, aims.left_out)
}

/// Puts the parts from `from` on into a repeat. A repeat in a repeat is written out.
fn repeat(parts: &mut Vec<Part>, from: usize, times: u32) {
    let inner = parts.split_off(from);
    let steps: Option<Vec<Step>> =
        inner.iter().map(|p| if let Part::Once(s) = p { Some(s.clone()) } else { None }).collect();
    match steps {
        Some(steps) if steps.is_empty() => {}
        Some(steps) => parts.push(Part::Repeat { times, steps }),
        None => {
            for _ in 0..times {
                if parts.len() < MOST {
                    parts.extend(inner.iter().cloned());
                }
            }
        }
    }
}

struct Program {
    aims: Aims,
    name: String,
    about: String,
    parts: Vec<Part>,
    by_distance: bool,
}

impl Program {
    fn length(&self, v: Option<f64>) -> Length {
        match v.filter(|v| *v > 0.0) {
            Some(v) if self.by_distance => Length::Meters(v),
            Some(v) => Length::Seconds(v),
            None => Length::Open,
        }
    }

    fn step(&mut self, kind: StepKind, long: Option<f64>, aim: Option<(f64, f64)>) -> Step {
        let goal = aim.and_then(|(a, b)| self.aims.share(a, b));
        Step { goal, ..Step::new(kind, self.length(long)) }
    }
}

/// `names` are the ones for a range and `one` is the one for a single value.
fn aim(attrs: &Attrs, one: &str, names: [&str; 2]) -> Option<(f64, f64)> {
    let range = attrs.number(names[0]).zip(attrs.number(names[1]));
    range.or_else(|| attrs.number(one).map(|v| (v, v)))
}

impl Visit for Program {
    fn open(&mut self, path: &[String], attrs: &Attrs) -> Result<()> {
        let [.., parent, name] = path else { return Ok(()) };
        if parent != "workout" || self.parts.len() >= MOST {
            return Ok(());
        }
        let long = attrs.number("Duration");
        let main = aim(attrs, "Power", ["PowerLow", "PowerHigh"]);
        let kind = match name.to_lowercase().as_str() {
            "warmup" => StepKind::WarmUp,
            "cooldown" => StepKind::CoolDown,
            "steadystate" | "ramp" if main.is_some_and(|(_, high)| high <= 0.6) => StepKind::Recover,
            "steadystate" | "ramp" | "freeride" | "maxeffort" => StepKind::Work,
            "intervalst" => {
                let on = aim(attrs, "OnPower", ["PowerOnLow", "PowerOnHigh"]);
                let off = aim(attrs, "OffPower", ["PowerOffLow", "PowerOffHigh"]);
                let steps = vec![
                    self.step(StepKind::Work, attrs.number("OnDuration"), on),
                    self.step(StepKind::Recover, attrs.number("OffDuration"), off),
                ];
                let times = attrs.number("Repeat").unwrap_or(1.0).clamp(1.0, 99.0) as u32;
                self.parts.push(Part::Repeat { times, steps });
                return Ok(());
            }
            _ => return Ok(()),
        };
        let step = self.step(kind, long, main);
        self.parts.push(Part::Once(step));
        Ok(())
    }

    fn close(&mut self, path: &[String], text: &str) -> Result<()> {
        let [_, name] = path else { return Ok(()) };
        match name.as_str() {
            "name" => self.name = text.into(),
            "description" => self.about = text.into(),
            "sportType" if text.eq_ignore_ascii_case("run") => self.aims.sport = Sport::Run,
            "durationType" => self.by_distance = text.eq_ignore_ascii_case("distance"),
            _ => {}
        }
        Ok(())
    }
}

fn from_xml(data: &[u8], own: Threshold) -> Result<Planned> {
    let mut program = Program {
        aims: Aims { sport: Sport::IndoorRide, own, left_out: false },
        name: String::new(),
        about: String::new(),
        parts: Vec::new(),
        by_distance: false,
    };
    xml::walk(data, &mut program)?;
    let Program { aims, name, about, parts, .. } = program;
    done(aims.sport, &name, &about, fold(parts), aims.left_out)
}

/// Lines of minutes and watts, or minutes and per cent of the threshold. Two lines make a step.
fn from_text(text: &str, own: Threshold) -> Result<Planned> {
    let mut aims = Aims { sport: Sport::IndoorRide, own, left_out: false };
    let (mut name, mut about) = (String::new(), String::new());
    let (mut in_data, mut in_share) = (false, false);
    let mut points: Vec<(f64, f64)> = Vec::new();
    for line in text.lines().map(str::trim) {
        let upper = line.to_uppercase();
        if upper.starts_with('[') {
            in_data = upper.starts_with("[COURSE DATA]");
        } else if in_data {
            let mut values = line.split_whitespace().map_while(xml::number);
            if let (Some(minutes), Some(value)) = (values.next(), values.next()) {
                points.push((minutes * 60.0, value));
            }
        } else if let Some((key, value)) = line.split_once('=') {
            match key.trim().to_uppercase().as_str() {
                "DESCRIPTION" => about = value.trim().into(),
                "FILE NAME" => name = value.trim().rsplit_once('.').map_or(value.trim(), |(n, _)| n).into(),
                _ => {}
            }
        } else if upper.starts_with("MINUTES") {
            in_share = !upper.contains("WATT");
        }
        if points.len() > 2 * MOST {
            return Err(damaged("it has too many steps"));
        }
    }
    let top = points.iter().map(|p| p.1).fold(0.0, f64::max);
    let mut steps: Vec<(f64, f64, f64)> = Vec::new();
    for pair in points.windows(2) {
        let [(from, a), (to, b)] = [pair[0], pair[1]];
        if to - from >= 1.0 {
            steps.push((to - from, a, b));
        }
    }
    let last = steps.len().saturating_sub(1);
    let mut parts = Vec::new();
    for (i, (seconds, a, b)) in steps.into_iter().enumerate() {
        let kind = match i {
            0 if last > 0 && a.max(b) < top => StepKind::WarmUp,
            i if i == last && i > 0 && a.max(b) < top => StepKind::CoolDown,
            _ if a.max(b) <= top * 0.6 => StepKind::Recover,
            _ => StepKind::Work,
        };
        let goal = match (in_share, a.max(b) > 0.0) {
            (_, false) => None,
            (true, _) => aims.share(a / 100.0, b / 100.0),
            (false, _) => Some(watts(a.min(b), a.max(b))),
        };
        parts.push(Part::Once(Step { goal, ..Step::new(kind, Length::Seconds(seconds.round())) }));
    }
    done(aims.sport, &name, &about, fold(parts), aims.left_out)
}

/// Finds the same steps one after the other and makes a repeat of them.
fn fold(parts: Vec<Part>) -> Vec<Part> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < parts.len() {
        let rest = &parts[i..];
        let found = (2..=4).find_map(|n| {
            let block = rest.get(..n).filter(|b| b.iter().all(|p| matches!(p, Part::Once(_))))?;
            let times = rest.chunks_exact(n).take_while(|c| *c == block).count();
            (times > 1).then_some((n, times.min(99)))
        });
        let (n, times) = found.unwrap_or((1, 1));
        out.extend_from_slice(&rest[..n]);
        if times > 1 {
            let from = out.len() - n;
            repeat(&mut out, from, times as u32);
        }
        i += n * times;
    }
    out
}

fn done(sport: Sport, name: &str, about: &str, parts: Vec<Part>, left_out: bool) -> Result<Planned> {
    if parts.is_empty() {
        return Err(Error::Empty);
    }
    let short = |text: &str, most: usize| text.trim().chars().take(most).collect::<String>();
    let name = if name.trim().is_empty() { "Workout".into() } else { short(name, 60) };
    Ok(Planned { sport, workout: Workout { name, about: short(about, 600), parts }, left_out })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: Threshold = Threshold { watts: Some(200.0), speed: Some(4.0) };

    fn step(kind: StepKind, length: Length, goal: Option<Goal>) -> Step {
        Step { goal, ..Step::new(kind, length) }
    }

    #[test]
    fn a_workout_comes_back_from_its_own_file() {
        let steps = vec![
            step(StepKind::Work, Length::Meters(400.0), Some(Goal::Speed(4.0, 4.5))),
            step(StepKind::Walk, Length::Seconds(90.0), Some(Goal::Heart(110, 130))),
        ];
        let workout = Workout {
            name: "Ten quick ones".into(),
            about: String::new(),
            parts: vec![
                Part::Once(step(StepKind::WarmUp, Length::Seconds(600.0), None)),
                Part::Repeat { times: 10, steps },
                Part::Once(step(StepKind::CoolDown, Length::Open, Some(Goal::Power(100, 150)))),
            ],
        };
        let data = fit::write_workout(&workout, Sport::TrackRun, 1_780_000_000_000);
        let found = read(&data, OWN).unwrap().unwrap();
        assert_eq!(found, Planned { sport: Sport::TrackRun, workout, left_out: false });
        assert!(read(&fit::write(&crate::raw::tests::sample()), OWN).is_none());
    }

    #[test]
    fn a_program_of_shares_needs_the_threshold() {
        let text = br#"<workout_file><name>Hill &amp; dale</name><description>Two sets</description><sportType>bike</sportType>
            <workout><Warmup Duration="600" PowerLow="0.4" PowerHigh="0.7"/>
            <IntervalsT Repeat="5" OnDuration="60" OffDuration="30" OnPower="1.2" OffPower="0.5"/>
            <SteadyState Duration="300" Power="0.9"><textevent timeoffset="5" message="Go"/></SteadyState>
            <FreeRide Duration="120"/><Cooldown Duration="300" PowerLow="0.6" PowerHigh="0.3"/></workout></workout_file>"#;
        let found = read(text, OWN).unwrap().unwrap();
        assert_eq!(
            (found.sport, found.workout.name.as_str(), found.left_out),
            (Sport::IndoorRide, "Hill & dale", false)
        );
        let parts = &found.workout.parts;
        assert_eq!(parts.len(), 5);
        let Part::Repeat { times: 5, steps } = &parts[1] else { panic!("{parts:?}") };
        assert_eq!(steps[0], step(StepKind::Work, Length::Seconds(60.0), Some(Goal::Power(230, 250))));
        assert_eq!(parts[4], Part::Once(step(StepKind::CoolDown, Length::Seconds(300.0), Some(Goal::Power(60, 120)))));
        let bare = read(text, Threshold::default()).unwrap().unwrap();
        assert!(bare.left_out && bare.workout.steps().iter().all(|p| p.step.goal.is_none()));
    }

    #[test]
    fn minutes_and_watts_make_steps_and_repeats() {
        let text = b"[COURSE HEADER]\r\nFILE NAME = Three hard.erg\r\nMINUTES WATTS\r\n[END COURSE HEADER]\r\n[COURSE DATA]\r\n\
            0.00\t100\r\n10.00\t150\r\n10.00\t250\r\n13.00\t250\r\n13.00\t120\r\n15.00\t120\r\n15.00\t250\r\n18.00\t250\r\n\
            18.00\t120\r\n20.00\t120\r\n20.00\t100\r\n25.00\t80\r\n[END COURSE DATA]";
        let found = read(text, Threshold::default()).unwrap().unwrap();
        assert_eq!((found.workout.name.as_str(), found.left_out), ("Three hard", false));
        let warm = step(StepKind::WarmUp, Length::Seconds(600.0), Some(Goal::Power(100, 150)));
        let hard = step(StepKind::Work, Length::Seconds(180.0), Some(Goal::Power(240, 260)));
        let easy = step(StepKind::Recover, Length::Seconds(120.0), Some(Goal::Power(110, 130)));
        let cool = step(StepKind::CoolDown, Length::Seconds(300.0), Some(Goal::Power(80, 100)));
        let repeat = Part::Repeat { times: 2, steps: vec![hard, easy] };
        assert_eq!(found.workout.parts, [Part::Once(warm), repeat, Part::Once(cool)]);
    }

    #[test]
    fn other_files_and_empty_ones_are_told_apart() {
        assert!(read(b"<gpx></gpx>", OWN).is_none());
        assert!(matches!(read(b"[COURSE HEADER]\n[COURSE DATA]\n", OWN), Some(Err(Error::Empty))));
        assert!(matches!(read(b"<workout_file><workout>", OWN), Some(Err(Error::Damaged(_)))));
    }

    #[test]
    fn a_repeat_in_a_repeat_is_written_out() {
        let one = Part::Once(step(StepKind::Work, Length::Open, None));
        let mut parts = vec![one.clone(), one.clone()];
        repeat(&mut parts, 1, 3);
        repeat(&mut parts, 0, 2);
        assert_eq!(parts.len(), 4);
    }
}
