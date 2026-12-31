// SPDX-License-Identifier: Apache-2.0
//! Foods, portions, recipes and the diary of what was eaten.

use crate::{Entry, Item, Keep};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Of 100 g, or of what was eaten. What is not on the packet is not known and not zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Nutrients {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kcal: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protein: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fat: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saturated: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carbs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sugar: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fibre: Option<f64>,
    /// Grams of salt, which is 2.5 times the sodium.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub salt: Option<f64>,
}

/// The names of the values in their order, with units.
pub const NAMES: [(&str, &str); 8] = [
    ("Energy", "kcal"),
    ("Protein", "g"),
    ("Fat", "g"),
    ("of it saturated", "g"),
    ("Carbohydrate", "g"),
    ("of it sugar", "g"),
    ("Fibre", "g"),
    ("Salt", "g"),
];

impl Nutrients {
    pub fn list(&self) -> [Option<f64>; 8] {
        [self.kcal, self.protein, self.fat, self.saturated, self.carbs, self.sugar, self.fibre, self.salt]
    }

    pub fn from_list(v: [Option<f64>; 8]) -> Nutrients {
        let [kcal, protein, fat, saturated, carbs, sugar, fibre, salt] = v;
        Nutrients { kcal, protein, fat, saturated, carbs, sugar, fibre, salt }
    }

    pub fn times(&self, factor: f64) -> Nutrients {
        Nutrients::from_list(self.list().map(|v| v.map(|v| v * factor)))
    }

    /// Adds what is known. The sum counts from the first food that knows a value.
    pub fn plus(&self, other: &Nutrients) -> Nutrients {
        let mut out = self.list();
        for (a, b) in out.iter_mut().zip(other.list()) {
            *a = match (*a, b) {
                (Some(x), Some(y)) => Some(x + y),
                (x, y) => x.or(y),
            };
        }
        Nutrients::from_list(out)
    }

    /// Energy from protein, fat, carbohydrate and fibre with the factors of food labels.
    pub fn worked_out_kcal(&self) -> Option<f64> {
        Some(4.0 * self.protein? + 9.0 * self.fat? + 4.0 * self.carbs? + 2.0 * self.fibre.unwrap_or(0.0))
    }

    /// Removes what 100 g cannot hold, and fills in the energy when only that is missing.
    pub fn tidy(mut self) -> Nutrients {
        let mut list = self.list();
        for (i, v) in list.iter_mut().enumerate() {
            let most = if i == 0 { 902.0 } else { 100.0 };
            *v = v.filter(|v| v.is_finite() && (0.0..=most).contains(v));
        }
        self = Nutrients::from_list(list);
        self.kcal = self.kcal.or(self.worked_out_kcal().filter(|k| *k <= 902.0));
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Portion {
    /// `1 slice`, `1 cup`.
    pub name: String,
    pub grams: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Food {
    pub id: String,
    pub name: String,
    pub brand: String,
    pub per_100: Nutrients,
    pub portions: Vec<Portion>,
    /// `usda`, `open-food-facts`, `own` or `recipe`.
    pub source: String,
    pub barcode: Option<String>,
    pub favourite: bool,
}

impl Keep for Food {
    const KIND: &'static str = "food";
    fn id(&self) -> &str {
        &self.id
    }
}

impl Food {
    pub fn title(&self) -> String {
        if self.brand.is_empty() {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.brand)
        }
    }

    pub fn eaten(&self, grams: f64, meal: Meal) -> Eaten {
        Eaten {
            food: self.id.clone(),
            name: self.title(),
            source: self.source.clone(),
            meal,
            grams,
            per_100: self.per_100,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Meal {
    Breakfast,
    Lunch,
    Dinner,
    #[default]
    Snack,
}

impl Meal {
    pub const ALL: [Meal; 4] = [Meal::Breakfast, Meal::Lunch, Meal::Dinner, Meal::Snack];

    pub fn name(self) -> &'static str {
        match self {
            Meal::Breakfast => "Breakfast",
            Meal::Lunch => "Lunch",
            Meal::Dinner => "Dinner",
            Meal::Snack => "Snacks",
        }
    }

    /// What to call a meal without a name.
    fn one(self) -> &'static str {
        match self {
            Meal::Snack => "Snack",
            m => m.name(),
        }
    }

    /// The meal to offer at a time of day, in minutes after midnight.
    pub fn at(minute: u32) -> Meal {
        match minute / 60 {
            5..=10 => Meal::Breakfast,
            11..=14 => Meal::Lunch,
            17..=21 => Meal::Dinner,
            _ => Meal::Snack,
        }
    }
}

/// The values are kept with the entry, so that a later change of the food does not change the past.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eaten {
    pub food: String,
    pub name: String,
    #[serde(default)]
    pub source: String,
    pub meal: Meal,
    pub grams: f64,
    pub per_100: Nutrients,
}

/// Before the name of the app that a meal came from, in `Eaten::source`.
const APP: &str = "app:";

impl Eaten {
    /// A meal of another app. It gives sums and no weight, so the values stand for 100 g.
    pub fn of_app(app: &str, name: &str, meal: Meal, sums: Nutrients) -> Eaten {
        let name = if name.trim().is_empty() { meal.one() } else { name.trim() };
        Eaten {
            food: String::new(),
            name: name.into(),
            source: format!("{APP}{app}"),
            meal,
            grams: 100.0,
            per_100: sums,
        }
    }

    /// The other app that this came from. The grams mean nothing then.
    pub fn app(&self) -> Option<&str> {
        self.source.strip_prefix(APP)
    }

    pub fn nutrients(&self) -> Nutrients {
        self.per_100.times(self.grams / 100.0)
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Name the food.".into());
        }
        if !(0.1..=5000.0).contains(&self.grams) {
            return Err("An amount is between 0.1 g and 5 kg.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub parts: Vec<Part>,
    pub servings: f64,
    /// What it weighs when it is done. Otherwise the sum of the parts.
    pub cooked_grams: Option<f64>,
    pub steps: String,
    pub favourite: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub name: String,
    pub grams: f64,
    pub per_100: Nutrients,
}

impl Keep for Recipe {
    const KIND: &'static str = "recipe";
    fn id(&self) -> &str {
        &self.id
    }
}

impl Recipe {
    /// The recipe as a food with a portion. A value that one part does not know is too low, so it is
    /// left out when parts that make up more than a tenth of the weight do not know it.
    pub fn food(&self) -> Option<Food> {
        let raw: f64 = self.parts.iter().map(|p| p.grams.max(0.0)).sum();
        let grams = self.cooked_grams.filter(|g| *g > 0.0).unwrap_or(raw);
        if raw <= 0.0 || self.servings <= 0.0 {
            return None;
        }
        let mut sum = [0.0; 8];
        let mut unknown = [0.0; 8];
        for p in &self.parts {
            for (i, v) in p.per_100.list().into_iter().enumerate() {
                match v {
                    Some(v) => sum[i] += v * p.grams / 100.0,
                    None => unknown[i] += p.grams,
                }
            }
        }
        let value = |i: usize| (unknown[i] <= raw * 0.1).then(|| sum[i] / grams * 100.0);
        Some(Food {
            id: format!("recipe-{}", self.id),
            name: self.name.clone(),
            per_100: Nutrients::from_list(std::array::from_fn(value)),
            portions: vec![Portion { name: "1 serving".into(), grams: grams / self.servings }],
            source: "recipe".into(),
            favourite: self.favourite,
            ..Food::default()
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day {
    pub total: Nutrients,
    pub meals: Vec<(Meal, Nutrients, Vec<String>)>,
    /// How many foods did not know each value. The total is too low then.
    pub unknown: [usize; 8],
}

pub fn day(entries: &[Entry], day: NaiveDate) -> Day {
    let mut out = Day::default();
    let mut meals: BTreeMap<Meal, (Nutrients, Vec<String>)> = BTreeMap::new();
    for e in entries.iter().filter(|e| e.day() == day) {
        let Item::Meal(eaten) = &e.item else { continue };
        let n = eaten.nutrients();
        out.total = out.total.plus(&n);
        for (u, v) in out.unknown.iter_mut().zip(n.list()) {
            *u += usize::from(v.is_none());
        }
        let meal = meals.entry(eaten.meal).or_default();
        meal.0 = meal.0.plus(&n);
        meal.1.push(e.id.clone());
    }
    out.meals = meals.into_iter().map(|(m, (n, ids))| (m, n, ids)).collect();
    out
}

/// The sum of one of the `NAMES` on every day that has a food which knows it.
pub fn days(entries: &[Entry], which: usize) -> BTreeMap<NaiveDate, f64> {
    let mut out = BTreeMap::new();
    for e in entries {
        let Item::Meal(eaten) = &e.item else { continue };
        if let Some(v) = eaten.nutrients().list()[which] {
            *out.entry(e.day()).or_default() += v;
        }
    }
    out
}

fn eaten_here(e: &Entry) -> Option<&Eaten> {
    match &e.item {
        Item::Meal(eaten) if eaten.app().is_none() => Some(eaten),
        _ => None,
    }
}

/// Foods eaten most in the last entries, the most frequent first and the newest first among equals.
pub fn frequent(entries: &[Entry], most: usize) -> Vec<Eaten> {
    let mut all: Vec<(usize, i64, &Eaten)> = Vec::new();
    for e in entries {
        if let Some(eaten) = eaten_here(e) {
            match all.iter_mut().find(|a| a.2.food == eaten.food && a.2.name == eaten.name) {
                Some(a) => {
                    a.0 += 1;
                    if e.at_ms > a.1 {
                        (a.1, a.2) = (e.at_ms, eaten);
                    }
                }
                None => all.push((1, e.at_ms, eaten)),
            }
        }
    }
    all.sort_by_key(|a| std::cmp::Reverse((a.0, a.1)));
    all.into_iter().take(most).map(|a| a.2.clone()).collect()
}

/// What a day aims at. `None` means that there is no aim.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Goals {
    pub kcal: Option<f64>,
    pub protein: Option<(f64, f64)>,
    pub fat: Option<(f64, f64)>,
    pub carbs: Option<(f64, f64)>,
    /// At least.
    pub fibre: Option<f64>,
    /// At most.
    pub sugar: Option<f64>,
    pub saturated: Option<f64>,
    pub salt: Option<f64>,
}

/// Aims after public advice: protein from 0.83 g for each kilogram (EFSA 2012), fat 20 to 35 %,
/// carbohydrate 45 to 60 % (EFSA 2010), fibre 25 g, free sugar below 10 %, saturated fat below
/// 10 % and salt below 5 g (World Health Organization). `trains` lifts the protein.
pub fn goals(kcal: f64, weight_kg: Option<f64>, trains: bool) -> Goals {
    let share = |low: f64, high: f64, each: f64| Some(((kcal * low / each).round(), (kcal * high / each).round()));
    let protein = weight_kg.map(|kg| if trains { (1.2 * kg, 1.8 * kg) } else { (0.83 * kg, 1.6 * kg) });
    Goals {
        kcal: Some(kcal.round()),
        protein: protein.map(|(a, b)| (a.round(), b.round())).or(share(0.10, 0.20, 4.0)),
        fat: share(0.20, 0.35, 9.0),
        carbs: share(0.45, 0.60, 4.0),
        fibre: Some(25.0),
        sugar: Some((kcal * 0.10 / 4.0).round()),
        saturated: Some((kcal * 0.10 / 9.0).round()),
        salt: Some(5.0),
    }
}

/// Grams of carbohydrate for each kilogram on a day with so many minutes of training, after the
/// common advice of the American College of Sports Medicine and two bodies of dietitians (2016).
pub fn carbs_for(minutes: f64) -> (f64, f64) {
    match minutes {
        m if m < 45.0 => (3.0, 5.0),
        m if m < 75.0 => (5.0, 7.0),
        m if m < 240.0 => (6.0, 10.0),
        _ => (8.0, 12.0),
    }
}

impl Goals {
    /// The same energy with the carbohydrate that the training of the day asks for, as far as the least
    /// protein and a fifth of fat leave room for it.
    pub fn for_training(mut self, minutes: f64, weight_kg: Option<f64>) -> Goals {
        let (Some(kcal), Some(kg)) = (self.kcal, weight_kg) else { return self };
        let (low, high) = carbs_for(minutes);
        let protein = self.protein.map_or(kcal * 0.10, |p| p.0 * 4.0);
        let room = ((kcal * 0.80 - protein) / 4.0).max(0.0);
        let high = (high * kg).min(room);
        self.carbs = Some(((low * kg).min(high * 0.85).round(), high.round()));
        self
    }
}

/// Kilocalories to eat in a day with a goal for the weight. Never below what the body uses at rest.
/// The second value says that the wish was cut.
pub fn energy_goal(uses: f64, resting: f64, change: f64) -> (f64, bool) {
    let wish = uses + change;
    let held = wish.max(resting).max(1200.0);
    ((held / 10.0).round() * 10.0, wish < held - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{at, date};

    #[test]
    fn long_training_asks_for_more_carbohydrate() {
        let day = |kcal, minutes| goals(kcal, Some(70.0), true).for_training(minutes, Some(70.0)).carbs.unwrap();
        assert_eq!(day(2400.0, 0.0), (210.0, 350.0));
        assert_eq!(day(3000.0, 60.0), (350.0, 490.0));
        // 700 g do not fit beside the least protein and fat.
        assert_eq!(day(3400.0, 120.0), (420.0, 596.0));
        let (low, high) = day(1400.0, 120.0);
        assert!(low < high && high * 4.0 < 1400.0, "{low} {high}");
        let plain = goals(2000.0, None, false);
        assert_eq!(plain.for_training(60.0, None), plain);
    }

    fn bread() -> Food {
        let per_100 = Nutrients {
            kcal: Some(250.0),
            protein: Some(9.0),
            fat: Some(3.0),
            carbs: Some(45.0),
            fibre: Some(6.0),
            salt: Some(1.1),
            ..Nutrients::default()
        };
        Food { id: "b".into(), name: "Bread".into(), per_100, source: "own".into(), ..Food::default() }
    }

    #[test]
    fn a_day_adds_up_and_names_what_is_unknown() {
        let oil = Food {
            id: "o".into(),
            name: "Oil".into(),
            per_100: Nutrients { kcal: Some(884.0), fat: Some(100.0), ..Nutrients::default() },
            ..Food::default()
        };
        let list = [
            at("2026-03-01", 8, Item::Meal(bread().eaten(80.0, Meal::Breakfast))),
            at("2026-03-01", 9, Item::Meal(bread().eaten(40.0, Meal::Breakfast))),
            at("2026-03-01", 18, Item::Meal(oil.eaten(10.0, Meal::Dinner))),
            at("2026-03-02", 18, Item::Meal(oil.eaten(10.0, Meal::Dinner))),
        ];
        let d = day(&list, date("2026-03-01"));
        assert!((d.total.kcal.unwrap() - 388.4).abs() < 1e-9);
        assert!((d.total.salt.unwrap() - 1.32).abs() < 1e-9 && d.total.sugar.is_none());
        assert_eq!((d.meals.len(), d.unknown[7], d.unknown[5]), (2, 1, 3));
        assert_eq!(
            frequent(&list, 5).iter().map(|e| (e.name.as_str(), e.grams)).collect::<Vec<_>>(),
            [("Oil", 10.0), ("Bread", 40.0)]
        );
    }

    #[test]
    fn recipes_know_what_they_lose() {
        let part = |food: Food, grams| Part { name: food.name.clone(), grams, per_100: food.per_100 };
        let water = Food {
            name: "Water".into(),
            per_100: Nutrients { kcal: Some(0.0), ..Nutrients::default() },
            ..Food::default()
        };
        let mut r = Recipe { id: "s".into(), name: "Bread soup".into(), servings: 2.0, ..Recipe::default() };
        assert!(r.food().is_none());
        r.parts = vec![part(bread(), 200.0), part(water, 600.0)];
        r.cooked_grams = Some(700.0);
        let f = r.food().unwrap();
        assert!((f.per_100.kcal.unwrap() - 500.0 / 7.0).abs() < 1e-9 && f.per_100.protein.is_none());
        assert_eq!(f.portions[0].grams, 350.0);
    }

    #[test]
    fn tidies_wrong_labels() {
        let n = Nutrients {
            kcal: Some(2228.0),
            protein: Some(6.0),
            fat: Some(30.0),
            carbs: Some(57.0),
            salt: Some(-1.0),
            ..Nutrients::default()
        };
        let t = n.tidy();
        assert_eq!((t.kcal, t.salt), (Some(522.0), None));
    }

    #[test]
    fn goals_have_a_floor() {
        assert_eq!(energy_goal(2400.0, 1600.0, -550.0), (1850.0, false));
        assert_eq!(energy_goal(1900.0, 1600.0, -1100.0), (1600.0, true));
        let g = goals(2000.0, Some(70.0), false);
        assert_eq!((g.protein, g.fat, g.sugar), (Some((58.0, 112.0)), Some((44.0, 78.0)), Some(50.0)));
        assert_eq!((Meal::at(8 * 60), Meal::at(23 * 60)), (Meal::Breakfast, Meal::Snack));
    }
}
