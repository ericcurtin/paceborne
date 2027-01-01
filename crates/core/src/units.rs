// SPDX-License-Identifier: Apache-2.0
//! Numbers as people read them.

use crate::sport::{Rate, Sport};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    #[default]
    Metric,
    Imperial,
}

pub const MILE: f64 = 1609.344;
pub const POUND: f64 = 0.453_592_37;
const INCH: f64 = 2.54;
/// A fluid ounce of the United States in millilitres.
pub const OUNCE: f64 = 29.573_529_562_5;

/// The unit of each kind of value. People mix them: miles, but kilograms and degrees Celsius.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scales {
    pub distance: Units,
    /// Weight and the measures of the body.
    pub weight: Units,
    pub warmth: Units,
    /// Blood glucose in mg/dL.
    pub mg: bool,
}

impl Scales {
    pub fn weight_unit(self) -> &'static str {
        match self.weight {
            Units::Metric => "kg",
            Units::Imperial => "lb",
        }
    }

    /// One of its units in kilograms.
    pub fn weight_factor(self) -> f64 {
        match self.weight {
            Units::Metric => 1.0,
            Units::Imperial => POUND,
        }
    }

    pub fn body_unit(self) -> &'static str {
        match self.weight {
            Units::Metric => "cm",
            Units::Imperial => "in",
        }
    }

    /// One of its units in centimetres.
    pub fn body_factor(self) -> f64 {
        match self.weight {
            Units::Metric => 1.0,
            Units::Imperial => INCH,
        }
    }

    pub fn drink_unit(self) -> &'static str {
        match self.weight {
            Units::Metric => "ml",
            Units::Imperial => "fl oz",
        }
    }

    /// One of its units in millilitres.
    pub fn drink_factor(self) -> f64 {
        match self.weight {
            Units::Metric => 1.0,
            Units::Imperial => OUNCE,
        }
    }

    /// Something to drink, such as `1,500 ml` or `12 fl oz`.
    pub fn drink(self, ml: f64) -> String {
        format!("{} {}", count((ml / self.drink_factor()).round() as i64), self.drink_unit())
    }

    pub fn warmth_unit(self) -> &'static str {
        match self.warmth {
            Units::Metric => "\u{b0}C",
            Units::Imperial => "\u{b0}F",
        }
    }

    pub fn warmth(self, celsius: f64) -> f64 {
        match self.warmth {
            Units::Metric => celsius,
            Units::Imperial => celsius * 1.8 + 32.0,
        }
    }

    pub fn warmth_change(self, celsius: f64) -> f64 {
        match self.warmth {
            Units::Metric => celsius,
            Units::Imperial => celsius * 1.8,
        }
    }

    pub fn celsius(self, shown: f64) -> f64 {
        match self.warmth {
            Units::Metric => shown,
            Units::Imperial => (shown - 32.0) / 1.8,
        }
    }
}

impl Units {
    /// A weight to lift, such as `12.5 kg` or `27.5 lb`.
    pub fn load(self, kg: f64) -> String {
        match self {
            Units::Metric => format!("{} kg", (kg * 100.0).round() / 100.0),
            Units::Imperial => format!("{} lb", (kg / POUND * 2.0).round() / 2.0),
        }
    }

    /// The next weight that dumbbells usually have, in kilograms.
    pub fn heavier(self, kg: f64, step: i32) -> f64 {
        let (one, sizes, widest) = match self {
            Units::Metric => (1.0, [(5.0, 0.5), (20.0, 1.0)], 2.5),
            Units::Imperial => (POUND, [(10.0, 1.0), (50.0, 2.5)], 5.0),
        };
        let now = (kg / one * 2.0).round() / 2.0;
        let by = sizes.iter().find(|s| now < s.0 || (now == s.0 && step < 0)).map_or(widest, |s| s.1);
        ((now + by * f64::from(step)) * one).clamp(0.0, 300.0)
    }

    /// A kilometre or a mile in metres.
    pub fn long(self) -> f64 {
        match self {
            Units::Metric => 1000.0,
            Units::Imperial => MILE,
        }
    }

    pub fn long_name(self) -> &'static str {
        match self {
            Units::Metric => "km",
            Units::Imperial => "mi",
        }
    }

    /// `12.34`, `0.00`, from 100 on `123.4`, from 1000 on `1,234`.
    pub fn distance(self, meters: f64) -> String {
        let v = meters.max(0.0) / self.long();
        // Cut and not rounded: 4.999 km is not yet 5.00.
        if v >= 1000.0 {
            count(v as i64)
        } else if v >= 100.0 {
            format!("{:.1}", (v * 10.0).floor() / 10.0)
        } else {
            format!("{:.2}", (v * 100.0 + 1e-6).floor() / 100.0)
        }
    }

    pub fn distance_named(self, meters: f64) -> String {
        format!("{} {}", self.distance(meters), self.long_name())
    }

    pub fn height(self, meters: f64) -> String {
        match self {
            Units::Metric => format!("{} m", count(meters.round() as i64)),
            Units::Imperial => format!("{} ft", count((meters / 0.3048).round() as i64)),
        }
    }

    /// The length of one step.
    pub fn step(self, meters: f64) -> String {
        match self {
            Units::Metric => format!("{} cm", (meters * 100.0).round()),
            Units::Imperial => format!("{} in", (meters / 0.0254).round()),
        }
    }

    /// Pace or speed for a sport, without its unit. A dash when it is not known.
    pub fn rate(self, sport: Sport, speed: Option<f64>) -> String {
        let Some(speed) = speed.filter(|s| s.is_finite() && *s > 0.2) else { return "\u{2013}".into() };
        match sport.rate() {
            Rate::Pace | Rate::None => pace(self.long() / speed),
            Rate::SwimPace => pace(if self == Units::Metric { 100.0 } else { 91.44 } / speed),
            Rate::Speed => format!("{:.1}", speed * 3600.0 / self.long()),
        }
    }

    pub fn rate_name(self, sport: Sport) -> &'static str {
        match (sport.rate(), self) {
            (Rate::Pace | Rate::None, Units::Metric) => "/km",
            (Rate::Pace | Rate::None, Units::Imperial) => "/mi",
            (Rate::SwimPace, Units::Metric) => "/100\u{a0}m",
            (Rate::SwimPace, Units::Imperial) => "/100\u{a0}yd",
            (Rate::Speed, Units::Metric) => "km/h",
            (Rate::Speed, Units::Imperial) => "mph",
        }
    }
}

fn pace(seconds: f64) -> String {
    let s = seconds.round() as u64;
    if s >= 3600 {
        return "\u{2013}".into();
    }
    format!("{}:{:02}", s / 60, s % 60)
}

/// `5:07`, `1:05:07`.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// `42 min`, `1 h 05 min`. No line ends between a number and its unit in the long form.
pub fn duration(seconds: f64) -> String {
    let m = (seconds.max(0.0) / 60.0).round() as u64;
    if m >= 60 {
        format!("{}\u{a0}h {:02}\u{a0}min", m / 60, m % 60)
    } else {
        format!("{m} min")
    }
}

/// `12,345`
pub fn count(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `1 night`, `1,200 nights`
pub fn counted(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{} {many}", count(n as i64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_is_not_many() {
        let nights = |n| counted(n, "night", "nights");
        assert_eq!((nights(0), nights(1), nights(1200)), ("0 nights".into(), "1 night".into(), "1,200 nights".into()));
    }

    #[test]
    fn drinks_are_in_the_unit_of_the_kitchen() {
        let ounces = Scales { weight: Units::Imperial, ..Scales::default() };
        assert_eq!(Scales::default().drink(1500.0), "1,500 ml");
        assert_eq!(ounces.drink(355.0), "12 fl oz");
        assert_eq!(ounces.drink(8.0 * ounces.drink_factor()), "8 fl oz");
    }

    #[test]
    fn weights_go_up_and_down_the_same_way() {
        for units in [Units::Metric, Units::Imperial] {
            let mut kg = 0.0;
            let mut up = vec![units.load(kg)];
            for _ in 0..30 {
                kg = units.heavier(kg, 1);
                up.push(units.load(kg));
            }
            for want in up.iter().rev().skip(1) {
                kg = units.heavier(kg, -1);
                assert_eq!(units.load(kg), *want);
            }
            assert_eq!(units.heavier(0.0, -1), 0.0);
        }
        assert_eq!((Units::Metric.load(12.5), Units::Imperial.load(12.5)), ("12.5 kg".into(), "27.5 lb".into()));
    }

    #[test]
    fn each_value_has_its_own_unit() {
        let s = Scales { distance: Units::Imperial, warmth: Units::Imperial, ..Scales::default() };
        assert_eq!((s.weight_unit(), s.body_unit(), s.warmth_unit()), ("kg", "cm", "\u{b0}F"));
        assert!((s.warmth(37.0) - 98.6).abs() < 1e-9 && (s.celsius(98.6) - 37.0).abs() < 1e-9);
        assert!((s.warmth_change(0.5) - 0.9).abs() < 1e-9);
        let s = Scales { weight: Units::Imperial, ..Scales::default() };
        assert!((80.0 / s.weight_factor() - 176.37).abs() < 0.01 && (s.body_factor() * 36.0 - 91.44).abs() < 1e-9);
    }

    #[test]
    fn writes_numbers() {
        let m = Units::Metric;
        assert_eq!(m.distance(4999.0), "4.99");
        assert_eq!(m.distance(5000.0), "5.00");
        assert_eq!(m.distance(123_456.0), "123.4");
        assert_eq!((m.distance(1_048_800.0), m.height(6882.4)), ("1,048".into(), "6,882 m".into()));
        assert_eq!(Units::Imperial.distance(5000.0), "3.10");
        assert_eq!(m.rate(Sport::Run, Some(1000.0 / 299.6)), "5:00");
        assert_eq!(m.rate(Sport::Run, None), "\u{2013}");
        assert_eq!(m.rate(Sport::Ride, Some(10.0)), "36.0");
        assert_eq!(m.rate(Sport::PoolSwim, Some(1.0)), "1:40");
        assert_eq!((clock(307.9), clock(3907.0)), ("5:07".into(), "1:05:07".into()));
        assert_eq!((duration(2520.0), duration(3900.0)), ("42 min".into(), "1\u{a0}h 05\u{a0}min".into()));
        assert_eq!((count(1_234_567), count(999), count(-1000)), ("1,234,567".into(), "999".into(), "-1,000".into()));
    }
}
