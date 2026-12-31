// SPDX-License-Identifier: Apache-2.0
use serde::{Deserialize, Serialize};

/// How a sport shows how fast somebody goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rate {
    /// Minutes per kilometre or mile.
    Pace,
    /// Kilometres or miles per hour.
    Speed,
    /// Minutes per 100 m.
    SwimPace,
    /// Distance says nothing here.
    None,
}

macro_rules! sports {
    ($($id:ident $key:literal $name:literal $rate:ident $outdoor:literal $steps:literal $met:literal $max:literal;)*) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum Sport {
            #[default]
            $(#[serde(rename = $key)] $id,)*
        }

        impl Sport {
            pub const ALL: &'static [Sport] = &[$(Sport::$id,)*];

            pub fn key(self) -> &'static str {
                match self { $(Sport::$id => $key,)* }
            }

            pub fn name(self) -> &'static str {
                match self { $(Sport::$id => $name,)* }
            }

            pub fn rate(self) -> Rate {
                match self { $(Sport::$id => Rate::$rate,)* }
            }

            /// Satellite positions are used.
            pub fn is_outdoor(self) -> bool {
                match self { $(Sport::$id => $outdoor,)* }
            }

            /// Steps say how far it was when there are no positions.
            pub fn has_steps(self) -> bool {
                match self { $(Sport::$id => $steps,)* }
            }

            /// Energy use at a usual effort as a multiple of rest, after the 2011 Compendium of
            /// Physical Activities.
            pub fn met(self) -> f32 {
                match self { $(Sport::$id => $met,)* }
            }

            /// Faster than this, in m/s, is a wrong position.
            pub fn top_speed(self) -> f32 {
                match self { $(Sport::$id => $max,)* }
            }
        }
    };
}

sports! {
    // key, name, rate, outdoor, steps, MET, top speed
    Run "run" "Run" Pace true true 9.8 9.0;
    Walk "walk" "Walk" Pace true true 3.5 4.0;
    Hike "hike" "Hike" Pace true true 5.3 4.5;
    Ride "ride" "Ride" Speed true false 7.5 30.0;
    Treadmill "treadmill" "Treadmill run" Pace false true 9.0 8.0;
    TreadmillWalk "treadmill-walk" "Treadmill walk" Pace false true 3.5 3.5;
    TrailRun "trail-run" "Trail run" Pace true true 9.0 9.0;
    TrackRun "track-run" "Track run" Pace true true 10.0 11.0;
    IndoorRide "indoor-ride" "Indoor ride" Speed false false 7.0 25.0;
    GravelRide "gravel-ride" "Gravel ride" Speed true false 8.0 28.0;
    MountainBike "mountain-bike" "Mountain bike ride" Speed true false 8.5 25.0;
    EBike "e-bike" "E-bike ride" Speed true false 5.0 20.0;
    Handcycle "handcycle" "Handcycle" Speed true false 7.0 20.0;
    Velomobile "velomobile" "Velomobile" Speed true false 6.8 32.0;
    Wheelchair "wheelchair" "Wheelchair" Pace true false 6.5 10.0;
    PoolSwim "pool-swim" "Pool swim" SwimPace false false 6.0 3.0;
    OpenSwim "open-swim" "Open water swim" SwimPace true false 7.0 3.5;
    Row "row" "Rowing" Speed true false 7.0 8.0;
    IndoorRow "indoor-row" "Indoor rowing" Speed false false 7.0 8.0;
    Kayak "kayak" "Kayaking" Speed true false 5.0 8.0;
    Paddleboard "paddleboard" "Paddle boarding" Speed true false 6.0 6.0;
    Surf "surf" "Surfing" Speed true false 3.0 16.0;
    Windsurf "windsurf" "Windsurfing" Speed true false 5.0 25.0;
    Kitesurf "kitesurf" "Kitesurfing" Speed true false 6.0 28.0;
    Sail "sail" "Sailing" Speed true false 3.0 25.0;
    AlpineSki "alpine-ski" "Alpine skiing" Speed true false 5.3 40.0;
    TourSki "tour-ski" "Ski touring" Speed true false 9.0 35.0;
    NordicSki "nordic-ski" "Cross-country skiing" Speed true false 9.0 20.0;
    Snowboard "snowboard" "Snowboarding" Speed true false 5.3 35.0;
    Snowshoe "snowshoe" "Snowshoeing" Pace true true 5.3 4.0;
    IceSkate "ice-skate" "Ice skating" Speed true false 7.0 16.0;
    InlineSkate "inline-skate" "Inline skating" Speed true false 7.5 16.0;
    Skateboard "skateboard" "Skateboarding" Speed true false 5.0 16.0;
    Elliptical "elliptical" "Elliptical" Speed false false 5.0 6.0;
    Stairs "stairs" "Stair climber" None false true 9.0 2.0;
    Strength "strength" "Strength training" None false false 5.0 3.0;
    Hiit "hiit" "High intensity" None false false 8.0 6.0;
    Hybrid "hybrid" "Hybrid race" Pace false true 8.0 8.0;
    Core "core" "Core training" None false false 3.8 2.0;
    Yoga "yoga" "Yoga" None false false 2.5 2.0;
    Pilates "pilates" "Pilates" None false false 3.0 2.0;
    Stretch "stretch" "Stretching" None false false 2.3 2.0;
    Dance "dance" "Dance" None false false 6.0 5.0;
    Martial "martial" "Martial arts" None false false 7.5 6.0;
    Boxing "boxing" "Boxing" None false false 7.8 5.0;
    Climb "climb" "Climbing" None true false 7.5 3.0;
    Football "football" "Football" None true true 7.0 10.0;
    Rugby "rugby" "Rugby" None true true 8.3 10.0;
    Hockey "hockey" "Hockey" None true true 7.8 10.0;
    Basketball "basketball" "Basketball" None false true 6.5 9.0;
    Volleyball "volleyball" "Volleyball" None false true 4.0 7.0;
    Tennis "tennis" "Tennis" None true true 7.3 8.0;
    Padel "padel" "Padel" None false true 6.0 7.0;
    Pickleball "pickleball" "Pickleball" None false true 5.0 7.0;
    Badminton "badminton" "Badminton" None false true 5.5 7.0;
    Squash "squash" "Squash" None false true 7.3 7.0;
    TableTennis "table-tennis" "Table tennis" None false true 4.0 4.0;
    Golf "golf" "Golf" Pace true true 4.8 4.0;
    Garden "garden" "Gardening" None false true 3.8 3.0;
    Other "other" "Workout" None false false 4.5 15.0;
}

impl Sport {
    pub fn from_key(key: &str) -> Option<Sport> {
        Sport::ALL.iter().copied().find(|s| s.key() == key)
    }

    /// Runs count for running records and plans.
    pub fn is_run(self) -> bool {
        matches!(self, Sport::Run | Sport::TrailRun | Sport::TrackRun | Sport::Treadmill)
    }

    pub fn is_walk(self) -> bool {
        matches!(self, Sport::Walk | Sport::Hike | Sport::TreadmillWalk | Sport::Snowshoe)
    }

    pub fn is_ride(self) -> bool {
        matches!(
            self,
            Sport::Ride
                | Sport::IndoorRide
                | Sport::GravelRide
                | Sport::MountainBike
                | Sport::EBike
                | Sport::Handcycle
                | Sport::Velomobile
        )
    }

    /// Its times and lengths are compared with no other sport.
    pub fn has_own_records(self) -> bool {
        matches!(self, Sport::Wheelchair | Sport::Handcycle | Sport::Velomobile)
    }

    /// Below this, in m/s, somebody stands still.
    pub fn still_speed(self) -> f32 {
        match self.rate() {
            Rate::SwimPace => 0.15,
            Rate::Pace => 0.45,
            _ => 0.8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn keys_are_unique_and_read_back() {
        let keys: BTreeSet<_> = Sport::ALL.iter().map(|s| s.key()).collect();
        assert_eq!(keys.len(), Sport::ALL.len());
        for &sport in Sport::ALL {
            assert_eq!(Sport::from_key(sport.key()), Some(sport));
            assert_eq!(serde_json::to_string(&sport).unwrap(), format!("\"{}\"", sport.key()));
        }
    }
}
