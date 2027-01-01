// SPDX-License-Identifier: Apache-2.0
//! Training plans made by open rules: gradual growth, mostly easy, one or two hard sessions a
//! week, a lighter week in between and less before a race. docs/TRAINING.md names the sources.

mod adapt;
mod build;
mod calendar;
pub(crate) mod sessions;

pub use adapt::{adapt, Change, Finished, Status, Trip, LOW_READINESS};
pub use build::build;
pub use calendar::calendar;
pub use sessions::Targets;

use crate::totals::Entry;
use chrono::{Datelike, Days, NaiveDate, Weekday};
use paceborne_core::{
    sport::Sport,
    workout::{Part, StepKind, Workout},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Aim {
    FirstFive,
    Five,
    Ten,
    Half,
    Marathon,
    /// After an illness or a long break.
    GetBack,
    /// Regular running without a race.
    Base,
    RideBase,
    RideClimb,
    RideForty,
    RideCentury,
}

impl Aim {
    pub const ALL: [Aim; 11] = [
        Aim::FirstFive,
        Aim::Five,
        Aim::Ten,
        Aim::Half,
        Aim::Marathon,
        Aim::GetBack,
        Aim::Base,
        Aim::RideBase,
        Aim::RideClimb,
        Aim::RideForty,
        Aim::RideCentury,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Aim::FirstFive => "First 5 km",
            Aim::Five => "Faster 5 km",
            Aim::Ten => "10 km",
            Aim::Half => "Half marathon",
            Aim::Marathon => "Marathon",
            Aim::GetBack => "Back after a break",
            Aim::Base => "Running base",
            Aim::RideBase => "Cycling base",
            Aim::RideClimb => "Climbing on the bike",
            Aim::RideForty => "40 km ride",
            Aim::RideCentury => "100 mile ride",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Aim::FirstFive => "From walking to 5 km without a stop, by jogging a little more each week.",
            Aim::Five => "For runners who can run 30 minutes and want to be quicker over 5 km.",
            Aim::Ten => "Longer runs and steady hard work for a good 10 km.",
            Aim::Half => "Builds the long run and the pace that can be held for a half marathon.",
            Aim::Marathon => "Four months for 42 km: patience, long runs and a rested start.",
            Aim::GetBack => "A gentle return. Nothing hard until easy running feels normal again.",
            Aim::Base => "Easy running, short hills and quick strides, without the stress of a race.",
            Aim::RideBase => "Steady riding that everything else is built on.",
            Aim::RideClimb => "Strength and patience for long climbs, also without mountains nearby.",
            Aim::RideForty => "Ride 40 km at an even, brisk speed.",
            Aim::RideCentury => "Four hours and more in the saddle, step by step.",
        }
    }

    pub fn sport(self) -> Sport {
        if matches!(self, Aim::RideBase | Aim::RideClimb | Aim::RideForty | Aim::RideCentury) {
            Sport::Ride
        } else {
            Sport::Run
        }
    }

    /// Metres of the event at the end.
    pub fn event(self) -> Option<f64> {
        match self {
            Aim::FirstFive | Aim::Five => Some(5000.0),
            Aim::Ten => Some(10_000.0),
            Aim::Half => Some(crate::race::HALF),
            Aim::Marathon => Some(crate::race::MARATHON),
            Aim::RideForty => Some(40_000.0),
            Aim::RideCentury => Some(160_934.4),
            Aim::GetBack | Aim::Base | Aim::RideBase | Aim::RideClimb => None,
        }
    }

    /// The least, usual and most weeks.
    pub fn weeks(self) -> (u32, u32, u32) {
        match self {
            Aim::FirstFive => (7, 9, 14),
            Aim::Five => (5, 8, 14),
            Aim::Ten => (6, 10, 16),
            Aim::Half => (8, 12, 20),
            Aim::Marathon => (12, 16, 24),
            Aim::GetBack => (3, 5, 8),
            Aim::Base => (4, 8, 16),
            Aim::RideBase => (4, 8, 16),
            Aim::RideClimb => (5, 8, 14),
            Aim::RideForty => (5, 8, 14),
            Aim::RideCentury => (9, 14, 22),
        }
    }
}

/// Where somebody starts: the mean week and the longest session of the last four weeks, in
/// minutes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Level {
    pub weekly: f64,
    pub longest: f64,
}

impl Level {
    /// For running plans walks count half.
    pub fn from_log(entries: &[Entry], sport: Sport, today: NaiveDate) -> Level {
        let mut level = Level::default();
        for e in entries.iter().filter(|e| (0..28).contains(&(today - e.day).num_days())) {
            let share = match (sport.is_ride(), e.sport) {
                (true, s) if s.is_ride() => 1.0,
                (false, s) if s.is_run() => 1.0,
                (false, s) if s.is_walk() => 0.5,
                _ => 0.0,
            };
            let minutes = e.moving_s / 60.0 * share;
            level.weekly += minutes / 4.0;
            level.longest = level.longest.max(minutes);
        }
        level
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    pub aim: Aim,
    /// The first day on which a session may be.
    pub start: NaiveDate,
    /// The day of the event. Without one the plan has its usual length.
    pub race_day: Option<NaiveDate>,
    /// 3 to 6.
    pub days_per_week: u8,
    pub long_day: Weekday,
    /// The days that are free for training. Empty when all are.
    #[serde(default)]
    pub free_days: Vec<Weekday>,
    #[serde(default)]
    pub level: Level,
    #[serde(default)]
    pub targets: Targets,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    Base,
    Build,
    Peak,
    /// A lighter week, so that the body can catch up.
    StepBack,
    Taper,
    Event,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Base => "Base",
            Phase::Build => "Build",
            Phase::Peak => "Peak",
            Phase::StepBack => "Lighter week",
            Phase::Taper => "Taper",
            Phase::Event => "Event week",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Easy,
    /// Easy with a few short quick parts at the end.
    Strides,
    Long,
    /// Long with parts at the pace of the event.
    LongPace,
    WalkRun,
    Walk,
    Hills,
    Tempo,
    Intervals,
    EventPace,
    Event,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Easy => "Easy",
            Kind::Strides => "Easy with strides",
            Kind::Long => "Long and easy",
            Kind::LongPace => "Long with event pace",
            Kind::WalkRun => "Walk and jog",
            Kind::Walk => "Brisk walk",
            Kind::Hills => "Hills",
            Kind::Tempo => "Tempo",
            Kind::Intervals => "Intervals",
            Kind::EventPace => "Event pace",
            Kind::Event => "Event",
        }
    }

    /// Needs an easy day before and after.
    pub fn is_hard(self) -> bool {
        matches!(self, Kind::Hills | Kind::Tempo | Kind::Intervals | Kind::EventPace)
    }

    pub fn is_long(self) -> bool {
        matches!(self, Kind::Long | Kind::LongPace)
    }

    /// A week without it is a lesser week.
    pub fn is_key(self) -> bool {
        self.is_hard() || self.is_long()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    #[default]
    Planned,
    Done,
    Missed,
    /// Taken out by the plan itself.
    Dropped,
}

/// What can make a session easier or move it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cause {
    Break,
    Trip,
    Tired,
    TooMuch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: u32,
    pub week: u32,
    pub day: NaiveDate,
    pub kind: Kind,
    pub sport: Sport,
    /// Expected minutes, warm-up and cool-down included.
    pub minutes: f64,
    pub workout: Workout,
    /// What it is good for, in one sentence.
    pub purpose: String,
    /// Why it is here and as long as it is.
    pub reason: String,
    #[serde(default)]
    pub state: State,
    /// What was changed after the plan was made, and why.
    #[serde(default)]
    pub changed: Option<String>,
    /// What changed it already. Each cause does so once, however often the plan is looked at.
    #[serde(default)]
    pub causes: Vec<Cause>,
    /// The activity that fulfilled it.
    #[serde(default)]
    pub activity: Option<String>,
    /// The person said which activity it was, or that it was none.
    #[serde(default)]
    pub by_hand: bool,
}

impl Session {
    /// Minutes of work that is not easy.
    pub fn hard_minutes(&self) -> f64 {
        if !self.kind.is_hard() && self.kind != Kind::LongPace {
            return 0.0;
        }
        sessions::minutes_of(&self.workout, |k| k == StepKind::Work)
    }

    /// The effort score to expect, for looking ahead. An easy hour brings about 45, a hard one 100.
    pub fn expected_effort(&self) -> f64 {
        let hard = self.hard_minutes();
        let easy = if self.kind == Kind::Walk { 25.0 } else { 45.0 };
        let rate = if self.kind == Kind::Event { 90.0 } else { easy };
        (hard * 100.0 + (self.minutes - hard).max(0.0) * rate) / 60.0
    }

    pub fn is_open(&self) -> bool {
        self.state == State::Planned
    }

    /// A shorter or longer version. Repeats become fewer or more, other parts change their length.
    pub fn scaled(&self, share: f64) -> Session {
        let mut s = self.clone();
        s.workout = sessions::scale(&self.workout, share);
        s.minutes = sessions::minutes_of(&s.workout, |_| true);
        s.workout.name = self.renamed(&s);
        s
    }

    /// The name of the workout with the new number of repeats or minutes in front.
    fn renamed(&self, new: &Session) -> String {
        let name = &self.workout.name;
        let times = |w: &Workout| {
            w.parts.iter().find_map(|p| if let Part::Repeat { times, .. } = p { Some(*times) } else { None })
        };
        let Some((number, rest)) = name.split_once(' ') else { return name.clone() };
        let numbers = [
            times(&self.workout).zip(times(&new.workout)).filter(|_| rest.starts_with("× ") || rest.starts_with("x ")),
            rest.starts_with("min ").then_some((self.minutes.round() as u32, new.minutes.round() as u32)),
        ];
        match numbers.into_iter().flatten().find(|(old, _)| old.to_string() == number) {
            Some((_, new)) => format!("{new} {rest}"),
            None => name.clone(),
        }
    }

    /// The same time, all of it easy.
    pub fn easier(&self, targets: &Targets) -> Session {
        let kind = if matches!(self.kind, Kind::Walk | Kind::WalkRun) { Kind::Walk } else { Kind::Easy };
        let (workout, purpose) = sessions::steady(kind, self.sport, self.minutes, targets);
        Session { kind, minutes: self.minutes.round(), workout, purpose, ..self.clone() }
    }

    /// What the session could be done with instead. An event stays what it is.
    pub fn others(&self) -> Vec<Sport> {
        const ALL: [Sport; 6] =
            [Sport::Run, Sport::IndoorRide, Sport::Elliptical, Sport::PoolSwim, Sport::IndoorRow, Sport::Stairs];
        let same = |s: &Sport| s.is_ride() && self.sport.is_ride() || *s == self.sport;
        if self.kind == Kind::Event {
            Vec::new()
        } else {
            ALL.into_iter().filter(|s| !same(s)).collect()
        }
    }

    /// The same time and the same effort with another sport.
    pub fn with_sport(&self, sport: Sport, targets: &Targets) -> Session {
        let (kind, workout, purpose) = sessions::exchanged(self, sport, targets);
        let minutes = sessions::minutes_of(&workout, |_| true);
        Session { kind, sport, minutes, workout, purpose, ..self.clone() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanWeek {
    pub number: u32,
    /// A Monday.
    pub start: NaiveDate,
    pub phase: Phase,
    pub minutes: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub setup: Setup,
    pub weeks: Vec<PlanWeek>,
    /// In the order of their days.
    pub sessions: Vec<Session>,
    /// What the person should know, such as that the time is short.
    pub advice: Vec<String>,
}

impl Plan {
    /// Says by hand which activity a session was, or that it was none of them.
    pub fn link(&mut self, session: u32, activity: Option<&str>, today: NaiveDate) {
        let missing = |s: &Session| if s.day < today { State::Missed } else { State::Planned };
        for s in &mut self.sessions {
            if s.id == session {
                s.state = if activity.is_some() { State::Done } else { missing(s) };
                s.activity = activity.map(str::to_string);
                s.by_hand = true;
            } else if activity.is_some() && s.activity.as_deref() == activity {
                // One activity cannot be two sessions.
                (s.state, s.activity) = (missing(s), None);
            }
        }
    }

    pub fn on(&self, day: NaiveDate) -> impl Iterator<Item = &Session> {
        self.sessions.iter().filter(move |s| s.day == day && s.state != State::Dropped)
    }

    pub fn next(&self, today: NaiveDate) -> Option<&Session> {
        self.sessions.iter().find(|s| s.day >= today && s.is_open())
    }

    pub fn week_of(&self, day: NaiveDate) -> Option<&PlanWeek> {
        self.weeks.iter().rev().find(|w| w.start <= day && day < w.start + Days::new(7))
    }

    pub fn end(&self) -> NaiveDate {
        self.sessions.last().map_or(self.setup.start, |s| s.day)
    }

    /// The planned loads by day, for looking ahead with `fitness::curve`.
    pub fn loads(&self) -> crate::fitness::Loads {
        let mut out = crate::fitness::Loads::new();
        for s in self.sessions.iter().filter(|s| s.is_open()) {
            *out.entry(s.day).or_default() += s.expected_effort();
        }
        out
    }

    /// Sessions done, and sessions whose day has passed.
    pub fn kept(&self, today: NaiveDate) -> (usize, usize) {
        let done = self.sessions.iter().filter(|s| s.state == State::Done).count();
        let missed = self.sessions.iter().filter(|s| s.day < today && s.state != State::Dropped).count();
        (done, missed.max(done))
    }
}

pub(crate) fn monday(day: NaiveDate) -> NaiveDate {
    day - Days::new(u64::from(day.weekday().num_days_from_monday()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_made_longer_says_so_in_its_name() {
        let targets = Targets::default();
        let (workout, purpose) = sessions::steady(Kind::Easy, Sport::Run, 46.0, &targets);
        let easy = Session {
            by_hand: false,
            id: 1,
            week: 1,
            day: crate::tests::day("2026-05-05"),
            kind: Kind::Easy,
            sport: Sport::Run,
            minutes: 46.0,
            workout,
            purpose,
            reason: String::new(),
            state: State::Planned,
            changed: None,
            causes: vec![],
            activity: None,
        };
        assert_eq!(easy.workout.name, "46 min easy");
        assert!(!easy.others().contains(&Sport::Run) && easy.others().contains(&Sport::PoolSwim));
        let swim = easy.with_sport(Sport::PoolSwim, &targets);
        assert_eq!((swim.sport, swim.kind, swim.minutes), (Sport::PoolSwim, Kind::Easy, 46.0));
        let long = easy.scaled(1.2);
        assert_eq!((long.minutes, long.workout.name.as_str()), (55.0, "55 min easy"));
        let name = |name: &str, part| {
            let workout = Workout { name: name.into(), parts: vec![part], ..Workout::default() };
            Session { workout, ..easy.clone() }.scaled(0.8).workout.name
        };
        assert_eq!(name("10 × 1 min uphill", Part::Repeat { times: 10, steps: Vec::new() }), "8 × 1 min uphill");
        assert_eq!(name("Race", Part::Repeat { times: 10, steps: Vec::new() }), "Race");
    }
}
