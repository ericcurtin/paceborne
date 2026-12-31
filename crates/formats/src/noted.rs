// SPDX-License-Identifier: Apache-2.0
//! What people and their watches note in other programs: meals, the signs of the cycle, and the
//! rhythm of the heart.

use serde::{Deserialize, Serialize};

/// What was eaten at one time. Energy in kcal, the rest in grams, `None` where nobody said.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Meal {
    pub start_ms: i64,
    pub offset_min: Option<i32>,
    /// The foods, with a comma between them. Often empty.
    pub name: String,
    /// Which one it was. Files do not say.
    pub time: Option<Time>,
    pub kcal: Option<f64>,
    pub protein: Option<f64>,
    pub fat: Option<f64>,
    pub saturated: Option<f64>,
    pub carbs: Option<f64>,
    pub sugar: Option<f64>,
    pub fibre: Option<f64>,
    pub salt: Option<f64>,
    /// The app that wrote it.
    pub origin: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Time {
    Breakfast,
    Lunch,
    Dinner,
    Snack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Bleeding {
    None,
    /// Between two periods.
    Spotting,
    Light,
    Medium,
    Heavy,
    /// There was some, and nobody said how much.
    Some,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mucus {
    Dry,
    Sticky,
    Creamy,
    Watery,
    EggWhite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum What {
    Bleeding(Bleeding),
    Mucus(Mucus),
    /// Whether an ovulation test was positive.
    Ovulation(bool),
}

/// What a watch says about the beat of the heart on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rhythm {
    Irregular,
    /// Above the limit in the watch, without exercise.
    High,
    Low,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub start_ms: i64,
    pub offset_min: Option<i32>,
    pub what: Rhythm,
    pub origin: String,
}

/// A heart trace of one lead. `uv` has `hertz` values a second, in microvolts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    pub start_ms: i64,
    pub offset_min: Option<i32>,
    /// What the maker found, in its own words.
    pub class: String,
    pub hertz: f64,
    pub uv: Vec<i16>,
    pub device: String,
}

/// One sign of the cycle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sign {
    pub start_ms: i64,
    pub offset_min: Option<i32>,
    pub what: What,
    pub origin: String,
}
