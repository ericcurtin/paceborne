// SPDX-License-Identifier: Apache-2.0
use paceborne_core::{field, splits::Body, Field, Sport, Units};
use paceborne_session::CueSettings;
use paceborne_story::ChaseSettings;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    pub units: Units,
    pub theme: Theme,
    pub auto_pause: bool,
    pub auto_lap: bool,
    pub cues: CueSettings,
    pub chase: ChaseSettings,
    pub other_sound: OtherSound,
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
    /// Read Health Connect about once an hour.
    pub health_daily: bool,
    /// Write own recordings to Health Connect.
    pub health_write: bool,
    /// Ask who it is before anything is shown.
    pub lock: bool,
    /// Notifications say nothing about what they are for.
    pub plain_notices: bool,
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
            units: Units::Metric,
            theme: Theme::System,
            auto_pause: true,
            auto_lap: true,
            cues: CueSettings::default(),
            chase: ChaseSettings::default(),
            other_sound: OtherSound::Lower,
            captions: true,
            last_sport: Sport::Run,
            stride: BTreeMap::new(),
            battery_seen: false,
            goals: Goals::default(),
            sensors: Vec::new(),
            meters: Vec::new(),
            origins: Vec::new(),
            health_daily: false,
            health_write: false,
            lock: false,
            plain_notices: false,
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
        // A treadmill learns from the road.
        let road = match sport {
            Sport::Treadmill => Sport::Run,
            Sport::TreadmillWalk => Sport::Walk,
            other => other,
        };
        self.stride.get(&road).copied().unwrap_or(1.0)
    }

    pub fn learn_stride(&mut self, sport: Sport, seen: f32) {
        let old = self.stride_for(sport);
        let known = self.stride.contains_key(&sport);
        self.stride.insert(sport, if known { old + (seen - old) * 0.3 } else { seen });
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
}
