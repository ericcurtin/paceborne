// SPDX-License-Identifier: Apache-2.0
//! Routes on the device, without a server: the network of ways from the map tiles, the best way
//! between places, round trips, turn cues, following a route, segments and privacy zones.

pub mod cues;
pub mod follow;
pub mod graph;
pub mod loops;
pub mod plan;
pub mod possible;
pub mod privacy;
pub mod profile;
pub mod search;
pub mod segment;
pub mod time;
pub mod toil;

pub use follow::{Follower, News};
pub use graph::Graph;
pub use loops::{loops, Loop};
pub use plan::{Land, Plan, PlanError};
pub use privacy::Zone;
pub use profile::{Mode, Profile};
pub use search::{Mix, NoWay, Route, Router};
pub use segment::{Effort, Racer, Segment};
pub use time::Pace;
pub use toil::Toil;
