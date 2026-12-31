// SPDX-License-Identifier: Apache-2.0
//! Files of other programs. Reads and writes GPX, TCX and FIT, and reads the account exports of
//! other products. A damaged file gives an error and never a panic.

pub mod course;
pub mod exif;
pub mod export;
pub mod film;
pub mod fit;
pub mod gpx;
pub mod names;
pub mod noted;
pub mod planned;
pub mod raw;
pub mod reading;
pub mod tcx;
pub mod time;
pub mod twin;
mod xml;
pub mod zip;

pub use course::{Course, Cue, Place, Turn};
pub use reading::{Reading, Sleep};

use paceborne_core::track::{Activity, Point};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("this is not a {0} file")]
    NotA(&'static str),
    #[error("the file is damaged: {0}")]
    Damaged(String),
    #[error("there is nothing in this file that can be imported")]
    Empty,
    #[error("this kind of file is not known")]
    Unknown,
    #[error("this activity has no positions, and a GPX file needs them")]
    NoPositions,
    #[error("the file could not be read: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn damaged(why: impl ToString) -> Error {
    Error::Damaged(why.to_string())
}

/// An activity with its points.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recording {
    pub activity: Activity,
    pub points: Vec<Point>,
}

/// What a file held.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Found {
    pub recordings: Vec<Recording>,
    pub courses: Vec<Course>,
    pub readings: Vec<Reading>,
    pub sleeps: Vec<Sleep>,
    pub meals: Vec<noted::Meal>,
    pub signs: Vec<noted::Sign>,
    pub notices: Vec<noted::Notice>,
    pub traces: Vec<noted::Trace>,
    /// What could not be read, in plain words. The rest is still good.
    pub problems: Vec<String>,
}

impl Found {
    pub fn is_empty(&self) -> bool {
        self.recordings.is_empty()
            && self.courses.is_empty()
            && self.readings.is_empty()
            && self.sleeps.is_empty()
            && self.meals.is_empty()
            && self.signs.is_empty()
            && self.notices.is_empty()
            && self.traces.is_empty()
    }

    pub fn add(&mut self, other: Found) {
        self.recordings.extend(other.recordings);
        self.courses.extend(other.courses);
        self.readings.extend(other.readings);
        self.sleeps.extend(other.sleeps);
        self.meals.extend(other.meals);
        self.signs.extend(other.signs);
        self.notices.extend(other.notices);
        self.traces.extend(other.traces);
        self.problems.extend(other.problems);
    }

    pub(crate) fn or_empty(self) -> Result<Found> {
        if self.is_empty() {
            return Err(Error::Empty);
        }
        Ok(self)
    }
}
