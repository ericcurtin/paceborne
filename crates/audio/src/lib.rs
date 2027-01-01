// SPDX-License-Identifier: Apache-2.0
//! Everything that is heard: the recorded voice of the coach, music that is made by code or
//! brought by the runner, and the player that mixes them. It produces plain samples and knows no sound device.

pub mod beat;
pub mod ogg;
pub mod pack;
pub mod pitch;
pub mod player;
pub mod songs;
mod synth;
pub mod wav;

pub use beat::{Beat, RATES, USUAL};
pub use pack::{Pack, Voices};
pub use player::{record_coach, Own, Player, Playing};
pub use songs::Songs;

/// Samples a second, left and right in turn.
pub const RATE: u32 = 48_000;
