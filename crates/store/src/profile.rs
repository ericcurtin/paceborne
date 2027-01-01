// SPDX-License-Identifier: Apache-2.0
use paceborne_core::{field, recorder::step_length, splits::Body, track::Activity, units::Scales, Field, Sport, Units};
use paceborne_session::{CueSettings, Every};
use paceborne_story::ChaseSettings;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sex {
    Woman,
    Man,
    #[default]
    Unsaid,
}

/// What happens to other sound while a mission or the coach speaks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OtherSound {
    #[default]
    Lower,
    Pause,
    Mix,
}

/// What the button of a headset does during a recording.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Headset {
    /// It belongs to the music player.
    #[default]
    Music,
    Lap,
    Pause,
}

/// What a person tells about themselves, and how the app should behave.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// The first questions were answered or left out.
    pub welcomed: bool,
    pub name: String,
    pub birth_year: Option<i32>,
    pub sex: Sex,
    pub height_cm: Option<f32>,
    /// The length of a walking step, when it was measured.
    pub step_cm: Option<f32>,
    pub weight_kg: Option<f32>,
    pub max_heart: Option<u8>,
    /// Entered by hand. Without it the measured values of the last weeks count.
    pub rest_heart: Option<u8>,
    pub threshold_heart: Option<u8>,
    /// Metres per second.
    pub threshold_speed: Option<f32>,
    /// Watts.
    pub threshold_power: Option<u16>,
    /// The lower ends of five heart-rate zones.
    pub own_heart: Option<[u8; 5]>,
    /// The same for rides, when they differ.
    pub ride_max_heart: Option<u8>,
    pub ride_threshold_heart: Option<u8>,
    pub ride_own_heart: Option<[u8; 5]>,
    pub units: Units,
    /// Without a choice of their own, weight and temperature go with the distance.
    pub weight_units: Option<Units>,
    pub warmth_units: Option<Units>,
    pub theme: Theme,
    /// `de` and so on. Empty: as the phone.
    pub language: String,
    pub auto_pause: bool,
    /// Sports that never pause by themselves, although others do.
    pub no_auto_pause: BTreeSet<Sport>,
    pub auto_lap: bool,
    /// When a lap ends by itself, while `auto_lap` is on.
    pub lap_every: Every,
    /// Sports outdoors whose distance comes from steps or a set pace instead of positions.
    pub no_gps: BTreeSet<Sport>,
    /// The screen stays on while the values of a recording are shown.
    pub keep_screen: bool,
    /// Gym machines nearby can read the measured heart rate during a recording.
    pub share_heart: bool,
    pub cues: CueSettings,
    pub chase: ChaseSettings,
    pub other_sound: OtherSound,
    pub headset: Headset,
    pub captions: bool,
    pub last_sport: Sport,
    /// Learned from runs with good positions, for each sport.
    pub stride: BTreeMap<Sport, f32>,
    /// The maker's battery settings were shown.
    pub battery_seen: bool,
    pub goals: Goals,
    /// Sensors that connect by themselves when a recording starts.
    pub sensors: Vec<Sensor>,
    /// Scales, cuffs and meters. They are not part of a run.
    pub meters: Vec<Sensor>,
    /// Where daily values come from, the most trusted first.
    pub origins: Vec<String>,
    /// Read Health Connect every quarter of an hour, also while the app is closed.
    pub health_daily: bool,
    /// Keep what the step counter of the phone shows, all day.
    pub count_steps: bool,
    /// Write own recordings to Health Connect.
    pub health_write: bool,
    /// Ask who it is before anything is shown.
    pub lock: bool,
    /// Notifications say nothing about what they are for.
    pub plain_notices: bool,
    /// The radio show plays on after the last mission of a run.
    pub radio_after: bool,
    /// The word about traffic was read, before the first run with a story.
    pub minds_traffic: bool,
    /// The values on the screen during a recording.
    pub fields: Vec<Field>,
    /// Indoor sports whose speed is set by hand, with the last one in metres per second.
    pub by_hand: BTreeMap<Sport, f32>,
    /// The length of the pool in metres. 0: do not count lengths.
    pub pool_m: f64,
    /// Ask a weather service about outdoor activities.
    pub weather: bool,
    /// Ask it about today and tomorrow, for the area of the last start.
    pub forecast: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sensor {
    pub address: String,
    pub name: String,
    pub services: Vec<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Goals {
    pub steps: u32,
    pub active_minutes_week: u32,
    pub runs_week: u32,
    pub meters_week: f64,
}

impl Default for Goals {
    fn default() -> Self {
        // 150 minutes a week: World Health Organization, 2020.
        Goals { steps: 8000, active_minutes_week: 150, runs_week: 3, meters_week: 15_000.0 }
    }
}

impl Profile {
    /// Meeting other people over a server starts in the year of this birthday.
    pub const SOCIAL_AGE: i32 = 16;

    pub fn scales(&self, mg: bool) -> Scales {
        Scales {
            distance: self.units,
            weight: self.weight_units.unwrap_or(self.units),
            warmth: self.warmth_units.unwrap_or(self.units),
            mg,
        }
    }

    /// Too young for the social parts. Without a year of birth nobody is.
    pub fn is_young(&self, year: i32) -> bool {
        self.birth_year.is_some_and(|b| year - b < Profile::SOCIAL_AGE)
    }
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            welcomed: false,
            name: String::new(),
            birth_year: None,
            sex: Sex::Unsaid,
            height_cm: None,
            step_cm: None,
            weight_kg: None,
            max_heart: None,
            rest_heart: None,
            threshold_heart: None,
            threshold_speed: None,
            threshold_power: None,
            own_heart: None,
            ride_max_heart: None,
            ride_threshold_heart: None,
            ride_own_heart: None,
            units: Units::Metric,
            weight_units: None,
            warmth_units: None,
            language: String::new(),
            theme: Theme::System,
            auto_pause: true,
            no_auto_pause: BTreeSet::new(),
            auto_lap: true,
            lap_every: Every::Long(1.0),
            no_gps: BTreeSet::new(),
            keep_screen: false,
            share_heart: false,
            cues: CueSettings::default(),
            chase: ChaseSettings::default(),
            other_sound: OtherSound::Lower,
            headset: Headset::Music,
            captions: true,
            last_sport: Sport::Run,
            stride: BTreeMap::new(),
            battery_seen: false,
            goals: Goals::default(),
            sensors: Vec::new(),
            meters: Vec::new(),
            origins: Vec::new(),
            health_daily: false,
            count_steps: true,
            health_write: false,
            lock: false,
            plain_notices: false,
            radio_after: false,
            minds_traffic: false,
            fields: field::USUAL.to_vec(),
            by_hand: BTreeMap::new(),
            pool_m: 25.0,
            weather: false,
            forecast: false,
        }
    }
}

impl Profile {
    pub fn body(&self, year: i32) -> Body {
        Body {
            weight_kg: f64::from(self.weight_kg.unwrap_or(70.0)),
            age: self.birth_year.map(|b| f64::from(year - b)).filter(|a| (5.0..115.0).contains(a)),
            male: match self.sex {
                Sex::Man => 1.0,
                Sex::Woman => 0.0,
                Sex::Unsaid => 0.5,
            },
        }
    }

    pub fn stride_for(&self, sport: Sport) -> f32 {
        // A treadmill learns from the road, until its own distance was put right once.
        let road = match sport {
            Sport::Treadmill => Sport::Run,
            Sport::TreadmillWalk => Sport::Walk,
            other => other,
        };
        self.stride.get(&sport).or_else(|| self.stride.get(&road)).copied().unwrap_or(1.0)
    }

    pub fn learn_stride(&mut self, sport: Sport, seen: f32) {
        let old = self.stride_for(sport);
        let known = self.stride.contains_key(&sport);
        self.stride.insert(sport, if known { old + (seen - old) * 0.3 } else { seen });
    }

    /// Learns from a distance indoors that was put right by hand. Outdoors positions teach it.
    pub fn learn_from_corrected(&mut self, activity: &Activity, meters: f64) -> bool {
        let sum = &activity.summary;
        let minutes = sum.moving_s / 60.0;
        let steps = sum.steps.map(f64::from).or_else(|| Some(sum.avg_cadence? * minutes)).unwrap_or(0.0);
        if activity.sport.is_outdoor() || !activity.sport.has_steps() || steps < 300.0 || minutes < 1.0 {
            return false;
        }
        let usual = step_length(self.height_cm.unwrap_or(170.0), (steps / minutes) as f32) * steps;
        let seen = Some((meters / usual) as f32).filter(|s| (0.6..1.6).contains(s));
        if let Some(seen) = seen {
            self.learn_stride(activity.sport, seen);
        }
        seen.is_some()
    }

    /// The walking step in centimetres: as entered, or as learned on walks with positions.
    pub fn walking_step_cm(&self) -> Option<f64> {
        let learned = || {
            let share = self.stride.get(&Sport::Walk)?;
            Some(step_length(self.height_cm.unwrap_or(170.0), 110.0) * 100.0 * f64::from(*share))
        };
        self.step_cm.map(f64::from).or_else(learned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn young_people_are_known_by_their_year() {
        let born = |y| Profile { birth_year: y, ..Profile::default() };
        assert!(born(Some(2012)).is_young(2026));
        assert!(!born(Some(2010)).is_young(2026));
        assert!(!born(None).is_young(2026));
    }

    #[test]
    fn a_corrected_treadmill_run_teaches_the_step_length() {
        let mut p = Profile { height_cm: Some(180.0), ..Profile::default() };
        let mut a = Activity { sport: Sport::Treadmill, ..Activity::default() };
        a.summary.moving_s = 1800.0;
        a.summary.steps = Some(4950);
        let usual = step_length(180.0, 165.0) * 4950.0;
        assert!(p.learn_from_corrected(&a, usual * 1.1));
        assert!((p.stride_for(Sport::Treadmill) - 1.1).abs() < 0.001 && p.stride_for(Sport::Run) == 1.0);
        assert!(!p.learn_from_corrected(&a, usual * 3.0), "a wrong entry");
        assert!(!p.learn_from_corrected(&Activity { sport: Sport::Run, ..a.clone() }, usual));
        assert_eq!(p.walking_step_cm(), None);
        p.learn_stride(Sport::Walk, 1.05);
        assert!((p.walking_step_cm().unwrap() - 180.0 * 0.414 * 1.05).abs() < 0.01);
        p.step_cm = Some(80.0);
        assert_eq!(p.walking_step_cm(), Some(80.0));
    }
}
