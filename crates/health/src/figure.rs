// SPDX-License-Identifier: Apache-2.0
//! A number together with all that a screen has to say about it.

use paceborne_words::say;
use serde::Serialize;

/// Something that is not known, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Missing {
    pub what: &'static str,
    pub why: String,
}

impl Missing {
    pub fn new(what: &'static str, why: impl Into<String>) -> Missing {
        Missing { what, why: why.into() }
    }

    /// `Heart-rate variability: 3 of 7 nights are there.`
    pub fn text(&self) -> String {
        say!("{}: {}", self.what, self.why)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Figure {
    /// The page in `explain`.
    pub topic: &'static str,
    /// Nothing when it cannot be known. `missing` then says why.
    pub value: Option<f64>,
    pub unit: &'static str,
    /// Worked out and not measured or entered.
    pub estimate: bool,
    /// The apps and devices that the value was made from.
    pub origins: Vec<String>,
    /// What would make it possible or better.
    pub missing: Vec<Missing>,
}

impl Figure {
    pub fn new(topic: &'static str, value: f64, unit: &'static str) -> Figure {
        let value = Some(value).filter(|v| v.is_finite());
        Figure { topic, value, unit, estimate: false, origins: Vec::new(), missing: Vec::new() }
    }

    pub fn none(topic: &'static str, unit: &'static str, missing: Vec<Missing>) -> Figure {
        Figure { topic, value: None, unit, estimate: false, origins: Vec::new(), missing }
    }

    pub fn estimate(mut self) -> Figure {
        self.estimate = true;
        self
    }

    pub fn from(mut self, origins: impl IntoIterator<Item = String>) -> Figure {
        for o in origins {
            if !self.origins.contains(&o) {
                self.origins.push(o);
            }
        }
        self
    }

    pub fn but(mut self, missing: impl IntoIterator<Item = Missing>) -> Figure {
        self.missing.extend(missing);
        self
    }

    /// The word that stands next to the number, or nothing.
    pub fn label(&self) -> &'static str {
        if self.estimate {
            "estimate"
        } else {
            ""
        }
    }

    /// `From This phone and Paceborne`, or nothing.
    pub fn source_line(&self) -> String {
        let names = crate::origin_names(&self.origins, crate::origin_name);
        match names.as_slice() {
            [] => String::new(),
            [one] => say!("From {one}"),
            [rest @ .., last] => say!("From {} and {last}", rest.join(", ")),
        }
    }
}

/// One part of a score out of 100.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Part {
    pub key: &'static str,
    pub name: &'static str,
    pub points: f64,
    pub of: f64,
    /// What was measured, such as `7 h 12 min of 8 h 00 min`.
    pub text: String,
}

impl Part {
    /// `share` is 0 to 1.
    pub fn new(key: &'static str, name: &'static str, share: f64, of: f64, text: String) -> Part {
        Part { key, name, points: (share.clamp(0.0, 1.0) * of * 10.0).round() / 10.0, of, text }
    }
}

/// A score with every part open to see.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Score {
    pub figure: Figure,
    pub word: &'static str,
    pub parts: Vec<Part>,
}

/// The points of the parts that are known, on a scale to 100.
pub(crate) fn total(topic: &'static str, parts: &[Part], missing: Vec<Missing>) -> Figure {
    let (points, of) = parts.iter().fold((0.0, 0.0), |(p, o), x| (p + x.points, o + x.of));
    Figure::new(topic, (points / of * 100.0).round().clamp(0.0, 100.0), "of 100").estimate().but(missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_where_it_is_from() {
        let f = Figure::new("steps", 10.0, "").from(["android".to_string(), "x.y".into(), "android".into()]);
        assert_eq!(f.source_line(), "From This phone and x.y");
        let phones = ["com.android.healthconnect.phone.0123456789abcdef", "android", "com.android.healthconnect.phone"];
        let f = Figure::new("steps", 10.0, "").from(phones.map(String::from));
        assert_eq!(f.source_line(), "From This phone");
        let f = Figure::new("steps", 10.0, "").from(["com.maker.of.trackers.and.scales.wrist".to_string()]);
        assert_eq!(f.source_line(), "From com.maker.of.trackers.and.s…");
        assert_eq!((f.label(), f.clone().estimate().label()), ("", "estimate"));
        assert_eq!(Figure::new("steps", f64::NAN, "").value, None);
    }
}
