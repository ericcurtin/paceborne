// SPDX-License-Identifier: Apache-2.0
//! What somebody chose about the daily health. It stays on this device.

use chrono::{NaiveDate, Weekday};
use paceborne_diary::{body, cycle, glucose};
use paceborne_drive::{
    challenges,
    goals::{Goal, Target},
    reminders,
};
use paceborne_gym::Gear;
use paceborne_health::found::Least;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The slow story: the day on which somebody began it, and how many parts they have read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tale {
    pub from: NaiveDate,
    pub read: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The own need for sleep in hours. Without it the usual advice for the age counts.
    pub sleep_hours: Option<f64>,
    /// Times of which somebody said that they did not sleep, whatever a tracker sent.
    pub no_sleep: Vec<(i64, i64)>,
    pub work: Vec<Weekday>,
    /// Minutes since midnight. Without it the usual time counts.
    pub wake: Option<u32>,
    /// When somebody wants to be in bed, in minutes since midnight.
    pub bed: Option<u32>,
    pub bedside: Bedside,
    pub water_ml: Option<f64>,
    pub kcal: Option<f64>,
    /// More food on days with much training and less on the others. The week stays the same.
    pub food_by_training: bool,
    pub weight: Option<body::Goal>,
    pub cycle: cycle::Mode,
    /// Show the days on which a pregnancy is more likely.
    pub fertile: bool,
    pub glucose: glucose::Range,
    /// Blood glucose in mg/dL.
    pub mg: bool,
    pub lookup: paceborne_food::lookup::Settings,
    /// What the meal ideas are without.
    pub leave_out: Vec<paceborne_food::ideas::Holds>,
    pub goals: Vec<Goal>,
    /// What to reach once, by a day, and own bests to beat.
    pub targets: Vec<Target>,
    pub challenges: Vec<challenges::Taken>,
    /// Finished challenges that were taken off the list, each with the day on which it was done.
    pub won: Vec<challenges::Taken>,
    pub journey: Option<challenges::Taken>,
    pub tale: Option<Tale>,
    pub muted: paceborne_coach::advice::Muted,
    pub chat: paceborne_coach::chat::Settings,
    /// What an assistant on this device may ask for.
    pub open: paceborne_coach::open::Settings,
    pub reminders: reminders::Settings,
    pub gear: BTreeSet<Gear>,
    /// The order of the sources for one kind of value, where it is not the general one.
    pub order: BTreeMap<String, Vec<String>>,
    /// Seconds of the own breathing rhythm: in, hold, out, rest.
    pub breath: [f64; 4],
    /// What is drawn during a quiet time. Without it the scene that suits the session.
    pub scene: Option<super::scene::View>,
    pub voice: bool,
    pub bells: bool,
    /// Repetitions are counted from the movement of the phone.
    pub repeats: bool,
    /// Vibration at every change of a breathing exercise.
    pub buzz: bool,
    /// A sound when a goal is reached.
    pub cheer: bool,
    pub tools: super::tools::Tools,
    pub tiles: super::tiles::Tiles,
    pub memory: super::talk::Memory,
    /// The emergency card can be read on the locked phone.
    pub card_outside: bool,
    pub notes: Notes,
    /// The fewest minutes of a walk or a run that is suggested when nobody recorded it.
    pub least: Least,
    /// Walks and runs that somebody did not want to keep.
    pub refused: Vec<(i64, i64)>,
}

/// What somebody asks of the phone beside the bed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bedside {
    /// Minutes since midnight.
    pub alarm: Option<u32>,
    /// It may ring this many minutes earlier.
    pub window_min: u32,
    pub sound: bool,
}

impl Default for Bedside {
    fn default() -> Bedside {
        Bedside { alarm: None, window_min: 15, sound: false }
    }
}

/// Which short notes the coach writes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    pub morning: bool,
    pub after: bool,
    pub evening: bool,
}

impl Default for Notes {
    fn default() -> Notes {
        Notes { morning: true, after: true, evening: true }
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            sleep_hours: None,
            no_sleep: Vec::new(),
            work: vec![Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri],
            wake: None,
            bed: None,
            bedside: Bedside::default(),
            water_ml: None,
            kcal: None,
            food_by_training: true,
            weight: None,
            cycle: cycle::Mode::Off,
            fertile: false,
            glucose: glucose::Range::default(),
            cheer: false,
            mg: false,
            lookup: paceborne_food::lookup::Settings::default(),
            leave_out: Vec::new(),
            goals: Vec::new(),
            targets: Vec::new(),
            challenges: Vec::new(),
            won: Vec::new(),
            journey: None,
            tale: None,
            muted: paceborne_coach::advice::Muted::new(),
            chat: paceborne_coach::chat::Settings::default(),
            open: paceborne_coach::open::Settings::default(),
            reminders: reminders::Settings { on: Vec::new(), ..reminders::Settings::default() },
            gear: BTreeSet::new(),
            order: BTreeMap::new(),
            breath: [4.0, 0.0, 6.0, 0.0],
            scene: None,
            voice: true,
            bells: true,
            repeats: false,
            buzz: true,
            tools: super::tools::Tools::default(),
            tiles: super::tiles::Tiles::default(),
            memory: super::talk::Memory::default(),
            card_outside: false,
            notes: Notes::default(),
            least: Least::default(),
            refused: Vec::new(),
        }
    }
}
