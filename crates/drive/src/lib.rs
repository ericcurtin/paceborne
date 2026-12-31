// SPDX-License-Identifier: Apache-2.0
//! What keeps a person going: goals, streaks, badges, levels, challenges, look-backs and reminders.
//! All of it is worked out again from the days and activities that are there, so that nothing is lost
//! when an activity is changed, and nothing stays when one is deleted.

pub mod art;
pub mod badges;
pub mod challenges;
pub mod facts;
pub mod goals;
pub mod journeys;
pub mod levels;
pub mod recap;
pub mod reminders;
pub mod targets;
pub mod thirty;

pub use facts::{Facts, What};
