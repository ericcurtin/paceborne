// SPDX-License-Identifier: Apache-2.0
//! Everything that is heard: recorded voices from packs, effects and music that are made by code,
//! and the player that mixes them. It produces plain samples and knows no sound device.

pub mod effects;
pub mod music;
pub mod ogg;
pub mod pack;
pub mod player;
pub mod shelf;
mod synth;
mod wav;

pub use pack::{Pack, Voices};
pub use player::{record, Player};

/// Samples a second, left and right in turn.
pub const RATE: u32 = 48_000;
