// SPDX-License-Identifier: Apache-2.0
//! A value beside a published table of other people of the same age.

use paceborne_words::say;

/// Beats a minute under which 5, 25, 50, 75 and 95 of 100 people lay.
pub type Fifths = [f64; 5];

/// From this age, then men, women and everybody.
type Line = (u32, Fifths, Fifths, Fifths);

/// Resting pulse of 63,882 people in the United States, 1999 to 2008, measured while sitting:
/// Ostchega and others 2011, National Health Statistics Reports 41, tables 1 to 3.
const PULSE: [Line; 6] = [
    (12, [57.0, 66.0, 74.0, 83.0, 97.0], [60.0, 70.0, 79.0, 87.0, 99.0], [58.0, 68.0, 76.0, 85.0, 98.0]),
    (16, [52.0, 61.0, 69.0, 78.0, 92.0], [58.0, 69.0, 77.0, 85.0, 99.0], [54.0, 64.0, 73.0, 82.0, 95.0]),
    (20, [52.0, 61.0, 69.0, 76.0, 89.0], [57.0, 66.0, 74.0, 82.0, 95.0], [54.0, 64.0, 71.0, 79.0, 92.0]),
    (40, [52.0, 61.0, 68.0, 77.0, 90.0], [56.0, 64.0, 71.0, 79.0, 92.0], [54.0, 62.0, 70.0, 78.0, 91.0]),
    (60, [50.0, 60.0, 67.0, 75.0, 91.0], [56.0, 64.0, 70.0, 78.0, 92.0], [54.0, 62.0, 69.0, 77.0, 91.0]),
    (80, [51.0, 61.0, 68.0, 78.0, 94.0], [56.0, 64.0, 71.0, 77.0, 93.0], [54.0, 62.0, 70.0, 77.0, 93.0]),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Peers {
    /// `Men aged 40 to 59`
    pub who: String,
    pub values: Fifths,
}

/// The table for the resting pulse. Nothing below twelve years. `male` is nothing when it was not said.
pub fn pulse(age: u32, male: Option<bool>) -> Option<Peers> {
    let at = PULSE.iter().rposition(|l| l.0 <= age)?;
    let (from, men, women, all) = PULSE[at];
    let (values, name) = match male {
        Some(true) => (men, "Men"),
        Some(false) => (women, "Women"),
        None => (all, "People"),
    };
    let who = match PULSE.get(at + 1) {
        Some(next) => say!("{name} aged {from} to {}", next.0 - 1),
        None => say!("{name} aged {from} and over"),
    };
    Some(Peers { who, values })
}

/// Mean and standard deviation.
pub type Spread = (f64, f64);

/// RMSSD in milliseconds of 1,906 healthy people, five minutes of an ECG at rest:
/// Voss and others 2015, PLoS ONE 10:e0118308, tables 5 and 7. From this age, then women and men.
const VARIABILITY: [(u32, &str, Spread, Spread); 5] = [
    (25, "25 to 34", (42.9, 22.8), (39.7, 19.9)),
    (35, "35 to 44", (35.4, 18.5), (32.0, 16.5)),
    (45, "45 to 54", (26.3, 13.6), (23.0, 10.9)),
    (55, "55 to 64", (21.4, 11.9), (19.9, 11.1)),
    (65, "65 to 74", (19.1, 11.8), (19.1, 10.7)),
];

/// The group of an age with women and men. Nothing outside of 25 to 74 years.
pub fn variability(age: u32) -> Option<(&'static str, Spread, Spread)> {
    let (_, ages, women, men) = *VARIABILITY.iter().rfind(|l| l.0 <= age).filter(|_| age < 75)?;
    Some((ages, women, men))
}

/// The middle, the lowest and the highest of a group.
pub type Range = [f64; 3];

/// Per cent of the time from falling asleep to the last waking.
#[derive(Clone, Debug, PartialEq)]
pub struct StageRanges {
    /// `41 to 50`
    pub ages: &'static str,
    pub deep: Range,
    pub rem: Range,
    pub awake: Range,
}

/// One night each of 100 healthy people in a sleep laboratory, from 19 to 77 years:
/// Mitterling and others 2015, Sleep 38:867-875, table 2. From this age, then deep, REM and awake.
const STAGES: [(u32, &str, Range, Range, Range); 5] = [
    (19, "19 to 30", [20.7, 15.2, 37.5], [15.5, 7.5, 23.6], [6.0, 1.9, 22.8]),
    (31, "31 to 40", [19.3, 10.1, 30.8], [14.0, 7.3, 21.4], [8.5, 3.2, 35.0]),
    (41, "41 to 50", [14.1, 5.5, 29.7], [14.8, 1.3, 25.6], [11.2, 4.3, 32.8]),
    (51, "51 to 60", [15.5, 0.0, 21.4], [12.2, 1.0, 18.7], [15.3, 5.6, 63.1]),
    (61, "over 60", [14.9, 2.4, 35.6], [10.3, 1.9, 21.9], [15.2, 6.3, 48.7]),
];

/// Nothing below 19 years, where the study begins.
pub fn stages(age: u32) -> Option<StageRanges> {
    let (_, ages, deep, rem, awake) = *STAGES.iter().rfind(|l| l.0 <= age)?;
    Some(StageRanges { ages, deep, rem, awake })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_right_line() {
        let p = pulse(47, Some(true)).unwrap();
        assert_eq!((p.who.as_str(), p.values[2]), ("Men aged 40 to 59", 68.0));
        assert_eq!(pulse(20, Some(false)).unwrap().values, [57.0, 66.0, 74.0, 82.0, 95.0]);
        assert_eq!(pulse(93, None).unwrap().who, "People aged 80 and over");
        assert_eq!(pulse(11, None), None);
    }

    #[test]
    fn the_table_rises() {
        for l in PULSE {
            for v in [l.1, l.2, l.3] {
                assert!(v.windows(2).all(|w| w[0] < w[1]), "{l:?}");
            }
        }
    }

    #[test]
    fn variability_falls_with_age() {
        assert_eq!((variability(24), variability(75)), (None, None));
        assert_eq!(variability(44).unwrap(), ("35 to 44", (35.4, 18.5), (32.0, 16.5)));
        assert!(VARIABILITY.windows(2).all(|w| w[0].2 .0 > w[1].2 .0 && w[0].3 .0 > w[1].3 .0));
    }

    #[test]
    fn stages_belong_to_an_age() {
        assert_eq!(stages(18), None);
        assert_eq!(stages(50).unwrap().deep, [14.1, 5.5, 29.7]);
        assert_eq!(stages(88).unwrap().ages, "over 60");
        for l in STAGES {
            for [middle, low, high] in [l.2, l.3, l.4] {
                assert!(low < middle && middle < high, "{l:?}");
            }
        }
    }
}
