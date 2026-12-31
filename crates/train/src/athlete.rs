// SPDX-License-Identifier: Apache-2.0
//! What is known about the person, and what has to be estimated.

use paceborne_core::sport::Sport;
use serde::{Deserialize, Serialize};

/// Where a number comes from. A screen shows it next to the number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Basis {
    /// Entered by the person or measured in a test.
    Known,
    /// Worked out from age or from other values.
    Estimated,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Value {
    pub value: f64,
    pub basis: Basis,
}

impl Value {
    fn known(value: Option<f64>) -> Option<Value> {
        value.map(|value| Value { value, basis: Basis::Known })
    }

    fn guess(value: f64) -> Value {
        Value { value, basis: Basis::Estimated }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Athlete {
    pub age: Option<f64>,
    /// 0.0 for women, 1.0 for men; half way when it is not given.
    pub male: f64,
    pub weight_kg: Option<f64>,
    pub rest_heart: Option<f64>,
    pub max_heart: Option<f64>,
    /// The heart rate that can be held for about an hour.
    pub threshold_heart: Option<f64>,
    /// Metres per second that can be held for about an hour of running.
    pub threshold_speed: Option<f64>,
    /// Watts that can be held for about an hour of cycling.
    pub threshold_power: Option<f64>,
    /// The lower ends of five heart-rate zones, set by hand.
    pub own_heart: Option<[f64; 5]>,
    /// The same three for rides. Most hearts beat a little slower there. Without them the general
    /// values count.
    pub ride_max_heart: Option<f64>,
    pub ride_threshold_heart: Option<f64>,
    pub ride_own_heart: Option<[f64; 5]>,
}

impl Default for Athlete {
    fn default() -> Self {
        Athlete {
            age: None,
            male: 0.5,
            weight_kg: None,
            rest_heart: None,
            max_heart: None,
            threshold_heart: None,
            threshold_speed: None,
            threshold_power: None,
            own_heart: None,
            ride_max_heart: None,
            ride_threshold_heart: None,
            ride_own_heart: None,
        }
    }
}

/// Tanaka, Monahan and Seals 2001. For one person in three the true value is more than ten beats
/// away.
pub fn max_heart_by_age(age: f64) -> f64 {
    208.0 - 0.7 * age
}

impl Athlete {
    /// The person with the heart rates of a sport. They are for zones only: effort and intensity are
    /// always judged by the general maximum.
    pub fn in_sport(self, sport: Sport) -> Athlete {
        let set = self.ride_max_heart.is_some() || self.ride_threshold_heart.is_some() || self.ride_own_heart.is_some();
        if !sport.is_ride() || !set {
            return self;
        }
        Athlete {
            max_heart: self.ride_max_heart.or(self.max_heart),
            threshold_heart: self.ride_threshold_heart,
            own_heart: self.ride_own_heart,
            ..self
        }
    }

    pub fn max_heart(&self) -> Option<Value> {
        Value::known(self.max_heart).or(self.age.map(|a| Value::guess(max_heart_by_age(a))))
    }

    /// Only a measured resting heart rate counts. There is no good way to guess it.
    pub fn rest_heart(&self) -> Option<f64> {
        self.rest_heart.filter(|h| (25.0..=110.0).contains(h))
    }

    /// The share of the way from rest to maximum, 0 to 1.
    pub fn reserve(&self, heart: f64) -> Option<f64> {
        let (rest, max) = (self.rest_heart()?, self.max_heart()?.value);
        (max > rest + 20.0).then(|| ((heart - rest) / (max - rest)).clamp(0.0, 1.0))
    }

    /// About 89 % of the maximum when it is not known. Trained people reach more.
    pub fn threshold_heart(&self) -> Option<Value> {
        Value::known(self.threshold_heart).or(self.max_heart().map(|m| Value::guess(m.value * 0.89)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_estimated() {
        let a = Athlete { age: Some(40.0), rest_heart: Some(60.0), ..Athlete::default() };
        assert_eq!(a.max_heart(), Some(Value { value: 180.0, basis: Basis::Estimated }));
        assert_eq!(Athlete { max_heart: Some(190.0), ..a }.max_heart().unwrap().basis, Basis::Known);
        assert_eq!(a.reserve(120.0), Some(0.5));
        assert_eq!((Athlete::default().max_heart(), Athlete::default().reserve(100.0)), (None, None));
        assert_eq!(Athlete { rest_heart: Some(5.0), ..a }.reserve(120.0), None);
    }
}
