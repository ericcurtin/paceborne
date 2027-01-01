// SPDX-License-Identifier: Apache-2.0
//! Runs a session. The host process gives it sensor values and a clock and takes sound and
//! orders; the screen asks it for the state, directly or over a socket from another process.

mod host;
pub mod link;
pub mod speak;
pub mod steps;
pub mod wrist;

pub use host::{packs, voices, Device, DeviceState, Host, Launch, Note, Order, Status, Way, SPOKEN};
