// SPDX-License-Identifier: Apache-2.0
//! Guided workouts: exercises with a moving figure, timers, a builder, programmes and logs.

pub mod figure;
pub mod log;
pub mod moves;
pub mod open;
pub mod programme;
pub mod ready;
pub mod repeats;
pub mod timer;
pub mod wish;
pub mod workout;

pub use moves::{all, find, Count, Exercise, Filter, Gear, Group, Level};
pub use workout::{Amount, Block, Step, Workout};

/// Said before the first workout.
pub const CARE: &str =
    "Warm up first, and stop when something hurts, when you get dizzy or when your chest feels tight. \
With an illness, an injury, in pregnancy, or after a long time without sport, ask a doctor first.";
