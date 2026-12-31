// SPDX-License-Identifier: Apache-2.0
//! One run from start to end. The host gives it what the sensors say and does what it asks for:
//! play sounds, vibrate, show the state. The same code runs in the Android service, on the
//! computers and in the tests.

pub mod cues;
pub mod journal;
mod session;

pub use cues::{Coach, CueSettings, Every, Loud, Music};
pub use journal::Journal;
pub use session::{
    in_words, Buzz, ChaseState, ChoiceState, Effect, MissionPlan, MissionState, Notice, Plan, Race, RaceState,
    Recording, Session, SessionInput, State, Target, WayState,
};
