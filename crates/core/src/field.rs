// SPDX-License-Identifier: Apache-2.0
//! The values that the screen can show during a recording. The runner chooses which and in what
//! order.

use crate::{
    recorder::ENOUGH,
    sport::{Rate, Sport},
    units::{clock, Units},
    Live,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Field {
    Time,
    Elapsed,
    Pace,
    Average,
    LapTime,
    LapDistance,
    LapPace,
    Heart,
    Cadence,
    Power,
    Climb,
    Height,
    Energy,
    Steps,
}

/// Shown until the runner chooses.
pub const USUAL: [Field; 4] = [Field::Time, Field::Pace, Field::Average, Field::Heart];
/// More than this does not fit above the buttons of a phone.
pub const MOST: usize = 6;

const NONE: &str = "\u{2013}";

impl Field {
    pub const ALL: [Field; 14] = [
        Field::Time,
        Field::Pace,
        Field::Average,
        Field::Heart,
        Field::LapTime,
        Field::LapDistance,
        Field::LapPace,
        Field::Cadence,
        Field::Power,
        Field::Climb,
        Field::Height,
        Field::Energy,
        Field::Steps,
        Field::Elapsed,
    ];

    pub fn name(self, sport: Sport) -> &'static str {
        let speed = sport.rate() == Rate::Speed;
        match self {
            Field::Time => "Time",
            Field::Elapsed => "Time with stops",
            Field::Pace if speed => "Speed now",
            Field::Pace => "Pace now",
            Field::Average if speed => "Average speed",
            Field::Average => "Average pace",
            Field::LapTime => "Lap time",
            Field::LapDistance => "Lap distance",
            Field::LapPace if speed => "Lap speed",
            Field::LapPace => "Lap pace",
            Field::Heart => "Heart rate",
            Field::Cadence if sport.has_steps() => "Steps a minute",
            Field::Cadence => "Turns a minute",
            Field::Power => "Watts",
            Field::Climb => "Climb",
            Field::Height => "Height",
            Field::Energy => "Energy, estimate",
            Field::Steps => "Steps",
        }
    }

    /// The unit, where the number alone does not say it.
    pub fn unit(self, sport: Sport, units: Units) -> &'static str {
        match self {
            Field::Pace | Field::Average | Field::LapPace => units.rate_name(sport),
            Field::LapDistance => units.long_name(),
            Field::Energy => "kcal",
            _ => "",
        }
    }

    pub fn has_rate(self) -> bool {
        matches!(self, Field::Pace | Field::Average | Field::LapPace | Field::LapDistance)
    }

    pub fn text(self, live: &Live, kcal: f64, units: Units) -> String {
        let whole = |v: Option<u32>| v.map_or_else(|| NONE.into(), |v| v.to_string());
        match self {
            Field::Time => clock(live.moving_s),
            Field::Elapsed => clock(live.elapsed_s),
            Field::Pace => units.rate(live.sport, live.speed),
            Field::Average => units.rate(live.sport, live.avg_speed),
            Field::LapTime => clock(live.lap_s),
            Field::LapDistance => units.distance(live.lap_meters),
            Field::LapPace => {
                let known = live.lap_s >= 5.0 && live.lap_meters >= ENOUGH;
                units.rate(live.sport, known.then_some(live.lap_meters / live.lap_s))
            }
            Field::Heart => whole(live.heart.map(u32::from)),
            Field::Cadence => whole(live.cadence.map(u32::from)),
            Field::Power => whole(live.power.map(u32::from)),
            Field::Climb => units.height(live.ascent),
            Field::Height => live.alt.map_or_else(|| NONE.into(), |a| units.height(f64::from(a))),
            Field::Energy => format!("{kcal:.0}"),
            Field::Steps => live.steps.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_value_is_a_dash_and_not_a_zero() {
        let live = Live { moving_s: 65.0, lap_s: 60.0, lap_meters: 200.0, ascent: 12.0, ..Live::default() };
        let text = |f: Field| f.text(&live, 41.6, Units::Metric);
        assert_eq!([Field::Heart, Field::Power, Field::Height, Field::Pace].map(text), [NONE; 4].map(String::from));
        assert_eq!(text(Field::Time), "1:05");
        assert_eq!(text(Field::LapPace), "5:00");
        assert_eq!(text(Field::Energy), "42");
        assert!(text(Field::Climb).starts_with("12"));
        let short = Live { lap_meters: 8.0, lap_s: 7.0, ..live };
        assert_eq!(Field::LapPace.text(&short, 0.0, Units::Metric), NONE);
    }

    #[test]
    fn every_value_has_a_name_of_its_own() {
        for sport in [Sport::Run, Sport::Ride] {
            let mut names = Field::ALL.map(|f| f.name(sport)).to_vec();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), Field::ALL.len());
        }
        assert!(USUAL.len() <= MOST);
    }
}
