// SPDX-License-Identifier: Apache-2.0
//! Drinks and how much a day asks for.

use crate::{Entry, Item};
use chrono::NaiveDate;
use paceborne_health::Figure;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum What {
    #[default]
    Water,
    Tea,
    Coffee,
    Juice,
    Milk,
    Soft,
    Beer,
    Wine,
    Spirits,
}

impl What {
    pub const ALL: [What; 9] = [
        What::Water,
        What::Tea,
        What::Coffee,
        What::Juice,
        What::Milk,
        What::Soft,
        What::Beer,
        What::Wine,
        What::Spirits,
    ];

    pub fn name(self) -> &'static str {
        match self {
            What::Water => "Water",
            What::Tea => "Tea",
            What::Coffee => "Coffee",
            What::Juice => "Juice",
            What::Milk => "Milk",
            What::Soft => "Soft drink",
            What::Beer => "Beer",
            What::Wine => "Wine",
            What::Spirits => "Spirits",
        }
    }

    /// The share of water in the drink.
    fn water(self) -> f64 {
        match self {
            What::Water | What::Tea | What::Coffee => 1.0,
            What::Juice | What::Milk | What::Soft => 0.88,
            What::Beer => 0.92,
            // Strong drinks give the body no water to keep.
            What::Wine | What::Spirits => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drink {
    pub ml: f64,
    #[serde(default)]
    pub what: What,
}

impl Drink {
    pub fn new(ml: f64) -> Drink {
        Drink { ml, what: What::Water }
    }

    pub fn water_ml(&self) -> f64 {
        self.ml * self.what.water()
    }
}

/// Buttons for quick entry, in millilitres.
pub const SIZES: [f64; 4] = [150.0, 250.0, 330.0, 500.0];

/// A daily amount to drink in millilitres. The public advice of 2.0 and 2.5 litres for women and men
/// counts the water in food, which is about a fifth (EFSA 2010). An hour of sport adds half a litre.
pub fn goal(male: Option<f64>, sport_minutes: f64) -> Figure {
    let base = 1600.0 + 400.0 * male.unwrap_or(0.5);
    let more = (sport_minutes / 60.0 * 500.0).clamp(0.0, 1500.0);
    Figure::new("water-goal", ((base + more) / 50.0).round() * 50.0, "ml").estimate()
}

/// Millilitres of water in the drinks of a day.
pub fn drunk(entries: &[Entry], day: NaiveDate) -> f64 {
    let of = |e: &Entry| match &e.item {
        Item::Water(d) if e.day() == day => d.water_ml(),
        _ => 0.0,
    };
    entries.iter().map(of).sum::<f64>() + 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{at, date};

    #[test]
    fn adds_up_the_day() {
        let list = [
            at("2026-03-01", 8, Item::Water(Drink { ml: 200.0, what: What::Coffee })),
            at("2026-03-01", 12, Item::Water(Drink::new(500.0))),
            at("2026-03-01", 20, Item::Water(Drink { ml: 200.0, what: What::Wine })),
            at("2026-03-02", 8, Item::Water(Drink::new(300.0))),
        ];
        assert_eq!(drunk(&list, date("2026-03-01")), 700.0);
        assert_eq!((goal(Some(0.0), 0.0).value, goal(Some(1.0), 60.0).value), (Some(1600.0), Some(2500.0)));
        assert_eq!(goal(None, 0.0).value, Some(1800.0));
        assert_eq!(goal(None, 9000.0).value, Some(3300.0));
    }
}
