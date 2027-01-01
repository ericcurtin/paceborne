// SPDX-License-Identifier: Apache-2.0
//! Understands a sentence for the diary, such as `weight 72.4, drank 500 ml, a bad headache and 125/80`.
//! Fixed rules, on the device. What no rule knows is looked for among the foods.

use crate::text::{self, Found};
use paceborne_core::units::{Scales, Units};
use paceborne_diary::{
    body::{Measure, Weighing, POUND},
    food::Food,
    glucose::{Glucose, Moment, MG},
    medicine::{Dose, Medicine},
    mood::{Mood, Symptom, SYMPTOMS},
    pressure::Pressure,
    record::Vital,
    water::{Drink, What},
    Item, Kind,
};

/// What the rules know about the person.
#[derive(Clone, Copy, Debug, Default)]
pub struct Known<'a> {
    /// Own foods and recipes.
    pub foods: &'a [Food],
    /// The unit of a number that has none.
    pub scales: Scales,
    pub medicines: &'a [Medicine],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// Ready to save, with the words that it came from.
    Entry(Item, String),
    /// A food. It may be one that was not found.
    Food(Found),
}

fn numbers(part: &str) -> Vec<f64> {
    part.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .filter_map(|n| n.trim_matches(['.', ',']).replace(',', ".").parse().ok())
        .collect()
}

fn has(part: &str, words: &[&str]) -> bool {
    part.split(|c: char| !c.is_alphanumeric()).any(|w| words.contains(&w))
}

/// Digits and letters that stick together come apart: `500ml` is `500 ml`.
fn spaced(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut before = ' ';
    for c in text.chars() {
        if before.is_ascii_digit() && c.is_alphabetic() {
            out.push(' ');
        }
        out.push(c);
        before = c;
    }
    out
}

fn pressure(part: &str) -> Option<Item> {
    let n = numbers(part);
    let named = part.contains("blood pressure") || has(part, &["bp", "pressure"]);
    let pair = part.split_whitespace().any(|w| {
        w.split_once('/').is_some_and(|(a, b)| {
            matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(a), Ok(b)) if (60.0..=260.0).contains(&a) && (30.0..=160.0).contains(&b))
        })
    });
    let (upper, lower) = (*n.first()?, *n.get(1)?);
    let pulse = n.get(2).map(|p| p.round() as u16);
    (named || pair).then_some(Item::Pressure(Pressure { upper, lower, pulse }))
}

fn weight(part: &str, scales: Scales) -> Option<Item> {
    let named = has(part, &["weight", "weigh", "weighed", "scale"]);
    // Food is weighed in grams, a person is not.
    if !named || has(part, &["g", "gram", "grams"]) {
        return None;
    }
    let n = numbers(part);
    let first = *n.first()?;
    let kg = if has(part, &["st", "stone"]) {
        (first * 14.0 + n.get(1).unwrap_or(&0.0)) * POUND
    } else if has(part, &["lb", "lbs", "pounds"]) {
        first * POUND
    } else if has(part, &["kg", "kilo", "kilos", "kilograms"]) {
        first
    } else {
        first * scales.weight_factor()
    };
    let fat = part.contains("fat").then(|| n.last().copied()).flatten().filter(|_| n.len() > 1);
    Some(Item::Weight(Weighing { kg, fat }))
}

/// The same words as on the page of the measures.
pub const PLACES: [&str; 7] = ["Waist", "Hips", "Chest", "Neck", "Upper arm", "Thigh", "Calf"];

fn measure(part: &str, scales: Scales) -> Option<Item> {
    let place = PLACES.iter().find(|p| part.contains(&p.to_lowercase()))?;
    // A chicken has a thigh too.
    let around = ["my", "the", "is", "was", "now", "around", "upper", "arm", "cm", "in", "inch", "inches"];
    let low = place.to_lowercase();
    let mut words = part.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty());
    if !words.all(|w| w == low || around.contains(&w)) {
        return None;
    }
    let value = *numbers(part).first()?;
    let factor = if has(part, &["cm"]) {
        1.0
    } else if has(part, &["in", "inch", "inches"]) {
        2.54
    } else {
        scales.body_factor()
    };
    Some(Item::Measure(Measure { place: (*place).into(), cm: value * factor }))
}

fn vital(part: &str) -> Option<Item> {
    let heart = has(part, &["pulse", "heart"]);
    // A pulse alone is the one at rest. With other words, or that high, it can be anything.
    let calm = numbers(part).first().is_some_and(|n| *n < 100.0)
        && part.split(|c: char| !c.is_alphabetic()).all(|w| {
            ["", "my", "pulse", "heart", "rate", "is", "was", "of", "bpm", "today", "this", "morning"].contains(&w)
        });
    let kind = if has(part, &["temperature", "fever"]) && !has(part, &["water", "room", "oven", "skin"]) {
        Kind::BodyTemperature
    } else if heart && !has(part, &["variability"]) && (has(part, &["resting", "rest"]) || calm) {
        Kind::RestingHeart
    } else if has(part, &["oxygen", "spo2", "saturation"]) {
        Kind::Oxygen
    } else if has(part, &["hrv", "variability"]) {
        Kind::Hrv
    } else if part.contains("breathing rate") {
        Kind::Breathing
    } else {
        return None;
    };
    // The 2 of SpO2 is no value.
    let value = *numbers(&part.replace("spo2", "")).first()?;
    // No living body is that warm in degrees Celsius, and none that cold in Fahrenheit.
    let warm = kind == Kind::BodyTemperature && value > 50.0;
    let value = if warm { ((value - 32.0) / 1.8 * 100.0).round() / 100.0 } else { value };
    Some(Item::Vital(Vital { vital: kind, value }))
}

/// Short words that can follow the name of a medicine.
const SMALL: [&str; 9] = ["and", "at", "for", "in", "now", "on", "or", "too", "the"];

/// A medicine of the person, by the first word of its name. More words decide between two vitamins.
fn dose(part: &str, medicines: &[Medicine]) -> Option<Item> {
    let taken = has(part, &["took", "taken", "take", "had", "used"]);
    let left_out = has(part, &["skipped", "skip", "forgot", "missed", "not"]) || part.contains("n't");
    if !taken && !left_out {
        return None;
    }
    let told: Vec<&str> = part.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let said = |m: &&Medicine| {
        let name = m.name.to_lowercase();
        let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
        let Some(at) = words.next().and_then(|w| told.iter().position(|t| *t == w)) else { return 0 };
        // Vitamin C is not Vitamin D.
        let letter = |w: &&str| w.len() < 4 && w.starts_with(char::is_alphabetic) && !SMALL.contains(w);
        if let (Some(mine), Some(theirs)) =
            (words.clone().next().filter(letter), told.get(at + 1).filter(|w| letter(w)))
        {
            let plain = |w: &str| w.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
            if mine != *theirs && mine != plain(theirs) && plain(mine) != *theirs {
                return 0;
            }
        }
        1 + words.filter(|w| told.contains(w)).count()
    };
    // The first one of those with the same number.
    let m = medicines.iter().rev().max_by_key(said).filter(|m| said(m) > 0)?;
    Some(Item::Dose(Dose { medicine: m.id.clone(), due: None, taken: !left_out }))
}

fn glucose(part: &str) -> Option<Item> {
    let named = has(part, &["glucose", "mmol"]) || part.contains("blood sugar") || part.contains("mg/dl");
    let value = *numbers(part).first()?;
    // No reading in mmol/l is that high, and none in mg/dl that low.
    let mmol = if value > 35.0 { value / MG } else { value };
    let moment = if has(part, &["fasting", "fasted"]) {
        Moment::Fasting
    } else if has(part, &["before"]) {
        Moment::BeforeMeal
    } else if has(part, &["after"]) {
        Moment::AfterMeal
    } else {
        Moment::Any
    };
    named.then_some(Item::Glucose(Glucose { mmol, moment }))
}

fn mood(part: &str) -> Option<Item> {
    if !(has(part, &["mood", "feel", "feeling", "felt"])) {
        return None;
    }
    let very = has(part, &["very", "really", "so"]);
    let good = has(part, &["good", "happy", "great", "well", "fine", "wonderful"]);
    let not = has(part, &["not"]) || part.contains("n't");
    let mood = if good && not {
        2
    } else if has(part, &["bad", "low", "sad", "down", "awful", "terrible"]) {
        2 - u8::from(very || has(part, &["awful", "terrible"]))
    } else if good {
        4 + u8::from(very || has(part, &["great", "wonderful"]))
    } else if has(part, &["ok", "okay", "right", "average"]) {
        3
    } else {
        return None;
    };
    Some(Item::Mood(Mood { mood, stress: None, tags: Vec::new() }))
}

fn symptom(part: &str) -> Option<Item> {
    let name = SYMPTOMS.iter().find(|s| part.contains(&s.to_lowercase()))?;
    let strength = if has(part, &["strong", "bad", "severe", "terrible", "awful"]) {
        3
    } else if has(part, &["mild", "slight", "little", "light"]) {
        1
    } else {
        2
    };
    Some(Item::Symptom(Symptom { name: (*name).into(), strength }))
}

/// What may stand around the name of a drink. With any other word it is something to eat, such as coffee cake.
const AROUND: [&str; 52] = [
    "water",
    "tea",
    "coffee",
    "espresso",
    "i",
    "had",
    "a",
    "an",
    "of",
    "another",
    "one",
    "two",
    "three",
    "four",
    "half",
    "some",
    "more",
    "ml",
    "cl",
    "l",
    "liter",
    "litre",
    "liters",
    "litres",
    "glass",
    "glasses",
    "cup",
    "cups",
    "oz",
    "ounce",
    "ounces",
    "fl",
    "pint",
    "pints",
    "five",
    "six",
    "mug",
    "mugs",
    "bottle",
    "bottles",
    "black",
    "green",
    "herbal",
    "mint",
    "still",
    "sparkling",
    "tap",
    "hot",
    "cold",
    "big",
    "small",
    "large",
];

/// Water, tea and coffee without milk are drinks. Others have energy, so they are better a food, unless the
/// sentence says that somebody drank them.
fn drink(part: &str, usual: Units) -> Option<Item> {
    let what = [
        (What::Water, "water"),
        (What::Tea, "tea"),
        (What::Coffee, "coffee"),
        (What::Coffee, "espresso"),
        (What::Juice, "juice"),
        (What::Milk, "milk"),
        (What::Beer, "beer"),
        (What::Wine, "wine"),
        (What::Soft, "lemonade"),
    ];
    let drank = has(part, &["drank", "drunk", "drink"]);
    let what = what.into_iter().find(|w| has(part, &[w.1])).map(|w| w.0);
    let what = match what {
        Some(w @ (What::Water | What::Tea | What::Coffee)) => w,
        Some(w) if drank => w,
        None if drank => What::Water,
        _ => return None,
    };
    if !drank && !part.split(|c: char| !c.is_alphabetic()).all(|w| w.is_empty() || AROUND.contains(&w)) {
        return None;
    }
    let count = if part.contains("1/2") { Some(0.5) } else { numbers(part).first().copied() };
    let named = [("two", 2.0), ("three", 3.0), ("four", 4.0), ("five", 5.0), ("six", 6.0), ("half", 0.5)];
    let count = count.or(named.into_iter().find(|n| has(part, &[n.0])).map(|n| n.1)).unwrap_or(1.0);
    let vessel = if has(part, &["ml"]) {
        1.0
    } else if has(part, &["cl"]) {
        10.0
    } else if has(part, &["l", "liter", "litre", "liters", "litres"]) {
        1000.0
    } else if has(part, &["oz", "ounce", "ounces"]) {
        paceborne_core::units::OUNCE
    } else if has(part, &["pint", "pints"]) {
        // The pint of the United States, where weights are in pounds, is smaller.
        if usual == Units::Imperial {
            473.0
        } else {
            568.0
        }
    } else if has(part, &["bottle", "bottles"]) {
        500.0
    } else if has(part, &["cup", "cups", "mug", "mugs"]) || matches!(what, What::Tea | What::Coffee) {
        200.0
    } else {
        250.0
    };
    Some(Item::Water(Drink { ml: count * vessel, what }))
}

/// Cuts at commas that are not inside a number, at line ends, at full stops before a space and at `and`.
fn parts(text: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let letters: Vec<char> = text.chars().collect();
    for (i, c) in letters.iter().enumerate() {
        let next = letters.get(i + 1);
        let cut = matches!(c, ';' | '\n') || (matches!(c, ',' | '.') && next.is_none_or(|n| n.is_whitespace()));
        if cut {
            all.push(String::new());
        } else if let Some(last) = all.last_mut() {
            last.push(*c);
        }
    }
    all.iter()
        .flat_map(|p| p.split(" and "))
        .map(|p| p.trim().trim_start_matches("and ").to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Every part of the sentence as an entry or a food.
pub fn understand(text: &str, known: Known) -> Vec<Said> {
    let mut out = Vec::new();
    let mut foods: Vec<String> = Vec::new();
    for part in parts(&text::glued(text)) {
        let low = spaced(&part.to_lowercase());
        let item = dose(&low, known.medicines)
            .or_else(|| pressure(&low))
            .or_else(|| weight(&low, known.scales))
            .or_else(|| measure(&low, known.scales))
            .or_else(|| vital(&low))
            .or_else(|| glucose(&low))
            .or_else(|| mood(&low))
            .or_else(|| symptom(&low))
            .or_else(|| drink(&low, known.scales.weight));
        match item {
            Some(item) => out.push(Said::Entry(item, part)),
            None => foods.push(eaten(&part)),
        }
    }
    out.extend(foods.iter().flat_map(|f| text::understand(f, known.foods)).map(Said::Food));
    out
}

/// Without the words before the food: `I had two eggs for lunch` is `two eggs`.
fn eaten(part: &str) -> String {
    let skip = ["i", "ate", "had", "have", "eaten", "just", "then", "also", "today", "my", "was", "is"];
    let words: Vec<&str> = part.split_whitespace().skip_while(|w| skip.contains(&w.to_lowercase().as_str())).collect();
    let end = words.iter().position(|w| *w == "for").unwrap_or(words.len());
    words[..end].join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_diary::medicine::Rhythm;

    fn items(text: &str) -> Vec<Item> {
        understand(text, Known::default())
            .into_iter()
            .filter_map(|s| if let Said::Entry(item, _) = s { Some(item) } else { None })
            .collect()
    }

    fn foods(text: &str) -> Vec<(String, f64)> {
        understand(text, Known::default())
            .into_iter()
            .filter_map(|s| {
                if let Said::Food(f) = s {
                    Some((f.food.map_or(String::new(), |x| x.name), f.grams))
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn values_with_their_words() {
        let all = items("Weight 72,4 kg, drank 500ml. Blood pressure 125/80 pulse 61 and a bad headache");
        assert_eq!(all.len(), 4, "{all:?}");
        assert_eq!(all[0], Item::Weight(Weighing { kg: 72.4, fat: None }));
        assert_eq!(all[1], Item::Water(Drink { ml: 500.0, what: What::Water }));
        assert!(matches!(&all[2], Item::Pressure(p) if (p.upper, p.lower) == (125.0, 80.0) && p.pulse.is_some()));
        assert_eq!(all[3], Item::Symptom(Symptom { name: "Headache".into(), strength: 3 }));
    }

    #[test]
    fn drinks_by_the_vessel() {
        assert_eq!(items("two glasses of water"), [Item::Water(Drink { ml: 500.0, what: What::Water })]);
        assert_eq!(items("a coffee"), [Item::Water(Drink { ml: 200.0, what: What::Coffee })]);
        assert_eq!(items("0.75 l water"), [Item::Water(Drink { ml: 750.0, what: What::Water })]);
        assert_eq!(items("I drank a beer"), [Item::Water(Drink { ml: 250.0, what: What::Beer })]);
    }

    #[test]
    fn moods_and_units() {
        assert!(matches!(&items("I feel very good")[..], [Item::Mood(m)] if m.mood == 5));
        assert!(matches!(&items("feeling low")[..], [Item::Mood(m)] if m.mood == 2));
        assert!(matches!(&items("weighed 160 lb")[..], [Item::Weight(w)] if (w.kg - 72.57).abs() < 0.01));
        let scales = Scales { weight: Units::Imperial, ..Scales::default() };
        let pounds = |text: &str| understand(text, Known { scales, ..Known::default() });
        assert!(matches!(&pounds("weight 160")[..], [Said::Entry(Item::Weight(w), _)] if (w.kg - 72.57).abs() < 0.01));
        assert!(matches!(&pounds("weight 72 kg")[..], [Said::Entry(Item::Weight(w), _)] if w.kg == 72.0));
        assert!(matches!(&items("drank 16 oz")[..], [Item::Water(d)] if (d.ml - 473.0).abs() < 1.0));
        assert!(matches!(&items("12 oz of water")[..], [Item::Water(d)] if (d.ml - 354.8).abs() < 1.0));
        assert!(matches!(&items("a pint of water")[..], [Item::Water(d)] if d.ml == 568.0));
        assert!(matches!(&pounds("two pints of water")[..], [Said::Entry(Item::Water(d), _)] if d.ml == 946.0));
        assert!(matches!(&items("not feeling great")[..], [Item::Mood(m)] if m.mood == 2));
        assert!(matches!(&items("weight 11 st 6")[..], [Item::Weight(w)] if (w.kg - 72.57).abs() < 0.01));
        assert!(matches!(&items("fasting glucose 5.4")[..], [Item::Glucose(g)] if g.moment == Moment::Fasting));
        assert!(matches!(&items("glucose 100")[..], [Item::Glucose(g)] if (g.mmol - 5.55).abs() < 0.01));
    }

    #[test]
    fn a_number_without_a_unit_is_in_that_of_the_person() {
        let scales = Scales { weight: Units::Imperial, ..Scales::default() };
        let one = |text: &str| match understand(text, Known { scales, ..Known::default() }).remove(0) {
            Said::Entry(item, _) => item,
            Said::Food(f) => panic!("{f:?}"),
        };
        assert!(matches!(one("weight 160"), Item::Weight(w) if (w.kg - 72.57).abs() < 0.01));
        assert!(matches!(one("weight 72.4 kg, "), Item::Weight(w) if w.kg == 72.4));
        assert!(matches!(one("waist 32"), Item::Measure(m) if (m.cm - 81.28).abs() < 0.01 && m.place == "Waist"));
        assert!(matches!(one("waist 82 cm"), Item::Measure(m) if m.cm == 82.0));
    }

    #[test]
    fn measures_and_other_values() {
        assert!(matches!(&items("weight 72.4 with 21.5 % fat")[..], [Item::Weight(w)] if w.fat == Some(21.5)));
        assert!(matches!(&items("upper arm 31")[..], [Item::Measure(m)] if m.place == "Upper arm" && m.cm == 31.0));
        let vital = |text: &str| match &items(text)[..] {
            [Item::Vital(v)] => (v.vital, v.value),
            other => panic!("{other:?}"),
        };
        assert_eq!(vital("temperature 37.8"), (Kind::BodyTemperature, 37.8));
        assert_eq!(vital("a fever of 100.4 F"), (Kind::BodyTemperature, 38.0));
        assert_eq!(vital("resting heart rate 52"), (Kind::RestingHeart, 52.0));
        assert_eq!(vital("pulse 58 this morning"), (Kind::RestingHeart, 58.0));
        assert!(items("pulse 140").is_empty() && items("pulse 90 after the stairs").is_empty());
        assert_eq!(vital("SpO2 97"), (Kind::Oxygen, 97.0));
        assert!(matches!(&items("a mild fever")[..], [Item::Symptom(s)] if s.name == "Fever"));
        assert!(items("150 g chicken thigh").is_empty());
    }

    #[test]
    fn a_medicine_of_the_person() {
        let pill = Medicine {
            id: "m1".into(),
            name: "Examplin 50".into(),
            dose: "1 tablet".into(),
            rhythm: Rhythm::AsNeeded,
            times: Vec::new(),
            from: Default::default(),
            to: None,
            left: None,
            pieces: None,
            note: String::new(),
        };
        let other = |id: &str, name: &str| Medicine { id: id.into(), name: name.into(), ..pill.clone() };
        let medicines = [other("c", "Vitamin C"), other("d", "Vitamin D (drops)"), pill];
        let said = |text: &str| understand(text, Known { medicines: &medicines, ..Known::default() });
        assert!(
            matches!(&said("took my examplin")[..], [Said::Entry(Item::Dose(d), _)] if d.taken && d.medicine == "m1")
        );
        assert!(matches!(&said("forgot the Examplin")[..], [Said::Entry(Item::Dose(d), _)] if !d.taken));
        let of = |text: &str| match &said(text)[..] {
            [Said::Entry(Item::Dose(d), _)] => d.medicine.clone(),
            _ => String::new(),
        };
        assert_eq!((of("used vitamin d"), of("took my vitamin")), ("d".into(), "c".into()));
        assert_eq!((of("took vitamin d3"), of("took vitamin b12")), ("d".into(), String::new()));
        assert_eq!(of("took my vitamin at noon"), "c");
        assert!(matches!(&said("took a banana")[..], [Said::Food(_)]));
    }

    #[test]
    fn the_rest_is_food() {
        let all = foods("I had two eggs for breakfast, a banana and 200 ml water");
        assert_eq!(all.len(), 2, "{all:?}");
        assert!(all[0].0.contains("gg") && all[1].0.starts_with("Banana"), "{all:?}");
        assert!(items("two eggs and a banana").is_empty());
        assert!(items("coffee cake").is_empty() && items("weighed 200 g chicken").is_empty());
        assert!(understand("  ", Known::default()).is_empty());
    }
}
