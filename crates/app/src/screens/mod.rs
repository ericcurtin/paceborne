// SPDX-License-Identifier: Apache-2.0
pub mod activity;
pub mod allowed;
pub mod builder;
pub mod certificate;
pub mod compare;
pub mod connect;
pub mod crossings;
pub mod daily;
pub mod data;
pub mod edit;
pub mod film;
pub mod fly;
pub mod fresh;
pub mod friends;
pub mod health;
pub mod heat;
mod hills;
pub mod listen;
pub mod live;
pub mod live_map;
pub mod maps;
pub mod meters;
pub mod music;
pub mod offline;
pub mod pacing;
pub mod paper;
pub mod people;
pub mod photos;
pub mod picture;
pub mod private;
pub mod quick;
pub mod ready;
pub mod recording;
pub mod routes;
pub mod segments;
pub mod sensors;
pub mod settings;
pub mod start;
pub mod story;
pub mod symbol;
pub mod tags;
pub mod today;
mod trails;
pub mod train;
pub mod training;
pub mod values;
pub mod voices;
pub mod weather;
pub mod welcome;
pub mod workouts;
pub mod wrist;

/// Lets go of what the pages keep between two visits, for the next person on this device.
pub fn forget() {
    friends::forget();
    trails::forget();
    daily::diary::clinic::forget();
}
