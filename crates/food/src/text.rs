// SPDX-License-Identifier: Apache-2.0
//! Understands a line such as `2 slices of bread, a banana and 200 ml whole milk`.

use crate::{
    table::{one_of, search, words},
    tongue::{is_many, spoon, tongue},
};
use paceborne_diary::food::Food;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// The part of the text that it came from.
    pub text: String,
    /// Nothing when no food fits.
    pub food: Option<Food>,
    pub grams: f64,
    /// The amount was not said or not known for this food, so the person has to look at it.
    pub guessed: bool,
}

/// Grams, or millilitres taken as grams, for a unit of measure.
fn measure(word: &str) -> Option<f64> {
    Some(match word {
        "g" | "gram" | "gramme" | "ml" => 1.0,
        "kg" | "l" | "liter" | "litre" => 1000.0,
        "cl" => 10.0,
        "oz" | "ounce" => 28.35,
        "lb" | "pound" => 453.6,
        _ => return None,
    })
}

/// What a piece or a vessel holds when the food does not say so itself.
fn usual(word: &str) -> Option<f64> {
    Some(match word {
        "slice" => 35.0,
        "cup" | "mug" => 240.0,
        "glass" => 250.0,
        "bowl" => 300.0,
        "bottle" => 500.0,
        "can" => 330.0,
        "tbsp" | "tablespoon" => 15.0,
        "tsp" | "teaspoon" => 5.0,
        "handful" => 30.0,
        "piece" | "portion" | "serving" | "plate" => 150.0,
        _ => return None,
    })
}

fn count(word: &str) -> Option<f64> {
    let named = [
        ("a", 1.0),
        ("an", 1.0),
        ("one", 1.0),
        ("two", 2.0),
        ("three", 3.0),
        ("four", 4.0),
        ("five", 5.0),
        ("six", 6.0),
        ("half", 0.5),
        ("some", 1.0),
    ];
    if let Some(n) = named.iter().find(|n| n.0 == word) {
        return Some(n.1);
    }
    match word.split_once('/') {
        Some((a, b)) => Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok().filter(|b| *b > 0.0)?),
        None => word.replace(',', ".").parse().ok(),
    }
    .filter(|n: &f64| n.is_finite() && *n > 0.0)
}

/// Splits `200g` into the number and the unit.
fn apart(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in text.split_whitespace() {
        let word = word.to_lowercase();
        let end = word.find(|c: char| c.is_alphabetic()).unwrap_or(word.len());
        if end > 0 && end < word.len() && word.starts_with(|c: char| c.is_ascii_digit()) {
            out.extend([word[..end].to_string(), word[end..].to_string()]);
        } else {
            out.push(word);
        }
    }
    out
}

/// How a food is made. Such a word after a comma belongs to the food before it.
pub(crate) const MADE: [&str; 27] = [
    "raw",
    "cooked",
    "boiled",
    "fried",
    "grilled",
    "roasted",
    "roast",
    "baked",
    "steamed",
    "poached",
    "scrambled",
    "mashed",
    "toasted",
    "smoked",
    "dried",
    "fresh",
    "frozen",
    "canned",
    "tinned",
    "plain",
    "sliced",
    "chopped",
    "diced",
    "peeled",
    "skinless",
    "salted",
    "unsalted",
];

fn is_made(word: &str) -> bool {
    MADE.contains(&word) || tongue().is_some_and(|t| t.made(word))
}

/// `rice, cooked` is one food and not two.
pub(crate) fn glued(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, piece) in text.split(", ").enumerate() {
        let mut said = piece.split(['\n', ';']).next().unwrap_or(piece).split_whitespace().peekable();
        let is_same = said.peek().is_some() && said.all(|w| is_made(&w.trim_end_matches('.').to_lowercase()));
        out.push_str(if i == 0 {
            ""
        } else if is_same {
            " "
        } else {
            ", "
        });
        out.push_str(piece);
    }
    out
}

/// One entry for each food in the text. Commas in numbers stay, the others part two foods.
pub fn understand(text: &str, own: &[Food]) -> Vec<Found> {
    let text = glued(text);
    let text = tongue().map_or_else(|| text.clone(), |t| t.part(&text));
    let text = text.replace(" and ", "\n").replace(" with ", "\n").replace(" + ", "\n").replace(", ", "\n");
    let parts = text.split(['\n', ';']).map(|p| p.trim().trim_end_matches(['.', ','])).filter(|p| !p.is_empty());
    parts.map(|p| one(p, own)).collect()
}

fn one(text: &str, own: &[Food]) -> Found {
    let mut list = apart(text);
    let tongue = tongue();
    let count = |word: &String| count(word).or_else(|| tongue?.count(word));
    let mut number = list.first().and_then(count);
    if number.is_some() {
        list.remove(0);
        // `eine halbe Banane`
        if tongue.is_some() && list.first().and_then(count) == Some(0.5) {
            number = number.map(|n| n * 0.5);
            list.remove(0);
        }
        // `half a melon`
        if list.first().is_some_and(|w| w == "a" || w == "an") {
            list.remove(0);
        }
    }
    let n = number.unwrap_or(1.0);
    if tongue.is_some() {
        spoon(&mut list);
    }
    let unit = list.first().and_then(|w| words(w).into_iter().next()).unwrap_or_default();
    let unit = list.first().and_then(|w| tongue?.measure(w)).map_or(unit, Into::into);
    let (weight, vessel) = (measure(&unit).filter(|_| number.is_some()), usual(&unit));
    if list.len() > 1 && (weight.is_some() || vessel.is_some()) {
        list.remove(0);
    }
    if list.first().is_some_and(|w| w == "of") {
        list.remove(0);
    }
    if let Some(t) = tongue {
        t.bare(&mut list);
    }
    let find = |list: &[String]| search(&list.join(" "), own, 1).first().map(|f| (*f).clone());
    let bare: Vec<String> = list.iter().filter(|w| !is_made(w)).cloned().collect();
    let food = if bare.is_empty() { None } else { find(&list).or_else(|| find(&bare)) };
    let own_size = food.as_ref().and_then(|f| {
        let named = f.portions.iter().find(|p| !unit.is_empty() && words(&p.name).contains(&unit));
        let size = named.map(|p| p.grams).or_else(|| one_of(f).filter(|_| vessel.is_none()))?;
        Some(if number.is_none() { several(f, &list, size) } else { size })
    });
    let (grams, guessed) = match (weight, own_size, vessel) {
        (Some(w), ..) => (n * w, false),
        (_, Some(g), _) => (n * g, number.is_none()),
        (_, _, Some(g)) => (n * g, true),
        _ => (n * 100.0, true),
    };
    Found { text: text.into(), guessed: guessed || food.is_none(), food, grams: grams.clamp(0.1, 5000.0) }
}

/// `strawberries` without a number are more than one: a cup of them, or a handful of what is rich.
fn several(food: &Food, said: &[String], one: f64) -> f64 {
    let many = said.iter().any(|w| w == "sushi" || words(w).first().is_some_and(|s| s != w))
        || tongue().is_some() && said.iter().any(|w| is_many(food, w));
    let holds = |what: &str| food.portions.iter().find(|p| p.name.contains(what)).map(|p| p.grams);
    if !many || one >= 35.0 || holds("tsp").or(holds("tbsp")).is_some() {
        one
    } else if food.per_100.kcal.is_some_and(|k| k > 200.0) {
        30.0
    } else {
        holds("cup").unwrap_or(100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_breakfast_in_one_line() {
        let all = understand("2 slices of white bread, a banana and 200ml whole milk.", &[]);
        let short: Vec<(&str, f64, bool)> =
            all.iter().map(|f| (f.food.as_ref().unwrap().name.as_str(), f.grams.round(), f.guessed)).collect();
        assert_eq!(short[2], ("Milk, whole", 200.0, false));
        assert_eq!((short[0].0, short[0].2, short[1].0), ("Bread, white", false, "Banana"));
        assert!((40.0..80.0).contains(&short[0].1) && (70.0..140.0).contains(&short[1].1), "{short:?}");
    }

    #[test]
    fn the_way_it_is_made_is_no_food_of_its_own() {
        let all = understand("150 g rice, cooked\n120 g chicken breast, grilled, two eggs, boiled", &[]);
        let short: Vec<(&str, f64)> =
            all.iter().map(|f| (f.food.as_ref().map_or("", |f| f.name.as_str()), f.grams.round())).collect();
        assert_eq!(short.len(), 3, "{short:?}");
        assert!(short[0].0.starts_with("Rice") && short[0].1 == 150.0, "{short:?}");
        assert!(short[1].0.starts_with("Chicken breast") && short[1].1 == 120.0, "{short:?}");
        assert!(short[2].0.starts_with("Egg"), "{short:?}");
        assert!(understand("raw", &[]).iter().all(|f| f.food.is_none()));
    }

    #[test]
    fn says_when_it_had_to_guess() {
        let f = &understand("a bowl of lentil soup", &[])[0];
        assert_eq!((f.grams, f.guessed), (300.0, true));
        let f = &understand("half a xyzzy", &[])[0];
        assert!(f.food.is_none() && f.guessed);
        let f = &understand("1,5 kg potato", &[])[0];
        assert_eq!((f.grams, f.guessed), (1500.0, false));
        let grams = |t: &str| understand(t, &[])[0].grams.round();
        assert_eq!((grams("grapes"), grams("almonds"), grams("sushi")), (151.0, 30.0, 150.0));
        assert_eq!((grams("a strawberry") < 30.0, grams("8 grapes"), grams("6 pieces of sushi")), (true, 39.0, 180.0));
        assert!(grams("strawberries") > 90.0 && grams("garlic") < 10.0);
        assert!(understand(" , ", &[]).is_empty());
        let f = &understand("1/2 cup milk", &[])[0];
        assert!(f.food.as_ref().unwrap().name.starts_with("Milk") && (110.0..130.0).contains(&f.grams));
    }
}
