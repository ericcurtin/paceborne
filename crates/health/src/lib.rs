// SPDX-License-Identifier: Apache-2.0
//! Daily health. Every value keeps the name of where it came from, and several sources of the same
//! thing are joined without counting twice. Every method is public and named in `explain` and in
//! docs/HEALTH.md. Dates and the length of days come in as arguments.

pub mod active;
pub mod apple;
pub mod around;
pub mod camera;
pub mod change;
pub mod connect;
pub mod counter;
pub mod day;
pub mod energy;
pub mod explain;
pub mod figure;
pub mod found;
pub mod history;
pub mod limits;
pub mod line;
pub mod merge;
pub mod pairs;
pub mod peers;
pub mod readiness;
pub mod sharing;
pub mod sleep;
pub mod stats;
pub mod stress;
pub mod usual;

pub use day::Day;
pub use figure::{Figure, Missing, Part, Score};
pub use history::{History, Numbers, Span};

use serde::{Deserialize, Serialize};

macro_rules! kinds {
    ($($id:ident $key:literal $name:literal $unit:literal $sum:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum Kind {
            $(#[serde(rename = $key)] $id,)*
        }

        impl Kind {
            pub const ALL: &'static [Kind] = &[$(Kind::$id,)*];

            pub fn key(self) -> &'static str {
                match self { $(Kind::$id => $key,)* }
            }

            pub fn name(self) -> &'static str {
                match self { $(Kind::$id => $name,)* }
            }

            pub fn unit(self) -> &'static str {
                match self { $(Kind::$id => $unit,)* }
            }

            /// Added up over a day; the others are looked at one by one.
            pub fn is_sum(self) -> bool {
                match self { $(Kind::$id => $sum,)* }
            }
        }
    };
}

kinds! {
    Steps "steps" "Steps" "" true;
    Distance "distance" "Distance" "m" true;
    Floors "floors" "Floors" "" true;
    Ascent "ascent" "Climbed" "m" true;
    Energy "energy" "Energy" "kcal" true;
    ActiveEnergy "active-energy" "Active energy" "kcal" true;
    Heart "heart" "Heart rate" "bpm" false;
    RestingHeart "resting-heart" "Resting heart rate" "bpm" false;
    Hrv "hrv" "Heart-rate variability" "ms" false;
    Breathing "breathing" "Breathing rate" "a minute" false;
    Oxygen "oxygen" "Blood oxygen" "%" false;
    SkinTemperature "skin-temperature" "Skin temperature" "\u{b0}C" false;
    BodyTemperature "body-temperature" "Body temperature" "\u{b0}C" false;
    Vo2Max "vo2max" "VO\u{2082} max" "ml/kg/min" false;
    Weight "weight" "Weight" "kg" false;
    BodyFat "body-fat" "Body fat" "%" false;
    Glucose "glucose" "Blood glucose" "mmol/l" false;
    BloodPressure "blood-pressure" "Blood pressure" "mmHg" false;
    Water "water" "Water" "l" true;
    Food "food" "Food" "kcal" true;
}

impl Kind {
    pub fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.iter().copied().find(|k| k.key() == key)
    }

    /// Values outside of this cannot be true for one reading of a living person, and are left out.
    pub fn possible(self) -> (f64, f64) {
        match self {
            Kind::Steps => (0.0, 100_000.0),
            Kind::Distance => (0.0, 1_000_000.0),
            Kind::Floors => (0.0, 2_000.0),
            Kind::Ascent => (0.0, 20_000.0),
            Kind::Energy | Kind::ActiveEnergy | Kind::Food => (0.0, 20_000.0),
            Kind::Heart => (25.0, 240.0),
            Kind::RestingHeart => (25.0, 130.0),
            Kind::Hrv => (1.0, 350.0),
            Kind::Breathing => (4.0, 60.0),
            Kind::Oxygen => (50.0, 100.0),
            // A few sources send the change against the usual night and not the temperature.
            Kind::SkinTemperature => (-15.0, 45.0),
            Kind::BodyTemperature => (30.0, 44.0),
            Kind::Vo2Max => (8.0, 100.0),
            Kind::Weight => (2.0, 500.0),
            Kind::BodyFat => (2.0, 75.0),
            Kind::Glucose => (0.5, 56.0),
            Kind::BloodPressure => (40.0, 300.0),
            Kind::Water => (0.0, 20.0),
        }
    }

    pub fn is_possible(self, value: f64) -> bool {
        let (low, high) = self.possible();
        value.is_finite() && (low..=high).contains(&value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub kind: Kind,
    pub start_ms: i64,
    pub end_ms: i64,
    pub value: f64,
    /// The lower blood pressure, or the highest heart rate of the minute.
    pub value2: Option<f64>,
    /// The way it came: `health-connect`, `manual`, `phone`, `file`.
    pub source: String,
    /// The app that wrote it, such as `com.example.tracker`.
    pub origin: String,
    pub device: String,
    /// The name of the record at the source, to change or delete it.
    pub record: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StageKind {
    Awake,
    Light,
    Deep,
    Rem,
    /// Asleep, but the source does not say how.
    Asleep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    pub from_ms: i64,
    pub to_ms: i64,
    pub kind: StageKind,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sleep {
    pub record: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub offset_min: i32,
    pub stages: Vec<Stage>,
    pub source: String,
    pub origin: String,
    pub device: String,
}

impl Sleep {
    pub fn minutes(&self, kind: StageKind) -> f64 {
        self.stages.iter().filter(|s| s.kind == kind).map(|s| (s.to_ms - s.from_ms) as f64 / 60_000.0).sum()
    }

    /// Minutes asleep. Without stages, the whole time in bed.
    pub fn asleep(&self) -> f64 {
        let all = (self.end_ms - self.start_ms) as f64 / 60_000.0;
        if self.stages.is_empty() {
            all
        } else {
            [StageKind::Light, StageKind::Deep, StageKind::Rem, StageKind::Asleep].map(|k| self.minutes(k)).iter().sum()
        }
    }

    pub fn has_stages(&self) -> bool {
        self.stages.iter().any(|s| matches!(s.kind, StageKind::Light | StageKind::Deep | StageKind::Rem))
    }
}

/// The name of an origin that Paceborne knows by itself: the phone and its own recordings. For any
/// other one the platform is asked for the name of that app.
pub fn known_origin(origin: &str) -> Option<&'static str> {
    Some(match origin {
        _ if merge::is_phone(origin) => "This phone",
        "paceborne" => "Paceborne",
        sleep::phone::ORIGIN => "This phone beside the bed",
        "sample" => "Sample data",
        // Followed by a number for each phone and watch.
        _ if origin.starts_with("com.apple.health") => "Health on the iPhone",
        _ => return None,
    })
}

/// A name for an origin. One that nobody knows is cut to a length that fits on a line.
pub fn origin_name(origin: &str) -> String {
    const LONGEST: usize = 28;
    if let Some(name) = known_origin(origin) {
        return name.into();
    }
    if origin.chars().count() <= LONGEST {
        return origin.into();
    }
    let start: String = origin.chars().take(LONGEST - 1).collect();
    format!("{}…", start.trim_end_matches(['.', '-', '_', ' ']))
}

/// The names of several origins, each of them once: the phone alone can have more than one.
pub fn origin_names<'a>(origins: impl IntoIterator<Item = &'a String>, name: impl Fn(&str) -> String) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in origins.into_iter().map(|o| name(o)) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}
