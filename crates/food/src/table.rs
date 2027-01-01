// SPDX-License-Identifier: Apache-2.0
//! About 800 common foods that need no network.

use crate::{text::MADE, tongue::tongue};
use paceborne_diary::food::{Food, Nutrients, Portion};
use std::sync::OnceLock;

pub const SOURCE: &str = "usda";
pub const CREDIT: &str = "U.S. Department of Agriculture, FoodData Central (public domain)";

const TEXT: &str = include_str!("../data/common.txt");

/// All foods of the table by name.
pub fn common() -> &'static [Food] {
    static FOODS: OnceLock<Vec<Food>> = OnceLock::new();
    FOODS.get_or_init(|| TEXT.lines().filter(|l| !l.starts_with('#')).filter_map(line).collect())
}

fn line(line: &str) -> Option<Food> {
    let mut cells = line.split('|');
    let (id, name, values, portions) = (cells.next()?, cells.next()?, cells.next()?, cells.next()?);
    let mut list = [None; 8];
    for (slot, value) in list.iter_mut().zip(values.split(' ')) {
        *slot = value.parse().ok();
    }
    let mut per_100 = Nutrients::from_list(list);
    // The table counts fibre as carbohydrate. European labels and the food service do not.
    if let (Some(carbs), Some(fibre)) = (per_100.carbs, per_100.fibre) {
        per_100.carbs = Some(((carbs - fibre).max(0.0) * 10.0).round() / 10.0);
    }
    let portion = |p: &str| {
        let (name, grams) = p.split_once('=')?;
        Some(Portion { name: format!("1 {}", name.trim()), grams: grams.parse().ok()? })
    };
    Some(Food {
        id: format!("{SOURCE}-{id}"),
        name: name.into(),
        per_100,
        portions: portions.split(';').filter_map(portion).collect(),
        source: SOURCE.into(),
        ..Food::default()
    })
}

/// Other words for the same food.
const WORDS: [(&str, &str); 33] = [
    ("eggplant", "aubergine"),
    ("zucchini", "courgette"),
    ("shrimp", "prawns"),
    ("chips", "fries"),
    ("crisps", "potato chips"),
    ("oatmeal", "porridge"),
    ("yoghurt", "yogurt"),
    ("arugula", "rocket"),
    ("scallion", "spring onion"),
    ("corn", "sweetcorn"),
    ("garbanzo", "chickpeas"),
    ("flaxseed", "linseed"),
    ("beet", "beetroot"),
    ("cookie", "biscuits"),
    ("donut", "doughnut"),
    ("jelly", "jam"),
    ("hamburger", "cheeseburger"),
    ("spaghetti", "pasta"),
    ("noodles", "pasta"),
    ("toast", "bread"),
    ("sausage", "frankfurter"),
    ("candy", "jelly sweets"),
    ("litchi", "lychee"),
    ("passionfruit", "passion fruit"),
    ("felafel", "falafel"),
    ("yuca", "cassava"),
    ("manioc", "cassava"),
    ("cactus", "nopales"),
    ("dasheen", "taro"),
    ("chili", "chilli"),
    ("whiskey", "whisky"),
    ("oatmilk", "oat milk"),
    ("potsticker", "dumplings"),
];

/// The grams of one of it, when nothing else is said: a medium piece, else any piece.
/// Of what has no pieces it is a spoon of rich or salty food, such as oil and mustard, and a cup of the rest.
pub fn one_of(food: &Food) -> Option<f64> {
    let spoon = |p: &&Portion| ["tbsp", "tsp", "spoon"].iter().any(|w| p.name.contains(w));
    let rich = food.per_100.kcal.is_some_and(|k| k > 200.0) || food.per_100.salt.is_some_and(|s| s > 1.5);
    let cup = |p: &&Portion| p.name.contains("cup");
    let all = || food.portions.iter();
    all()
        .find(|p| p.name.ends_with("medium"))
        .or_else(|| all().find(|p| !spoon(p) && !cup(p) && !p.name.starts_with("extra")))
        .or_else(|| all().find(|p| if rich { spoon(p) } else { cup(p) }))
        .map(|p| p.grams)
        // A table that only knows the cup of mustard.
        .or(all().next().map(|p| if rich { SPOON } else { p.grams }))
}

const SPOON: f64 = 15.0;

/// What most people mean when they say no more than this one word.
const USUAL: [(&str, &str); 13] = [
    ("egg", "Egg, boiled"),
    ("bread", "Bread, white"),
    ("milk", "Milk, 2 % fat"),
    ("rice", "Rice, white, cooked"),
    ("cheese", "Cheese, Gouda"),
    ("yogurt", "Yogurt, plain, whole milk"),
    ("chicken", "Chicken breast, roasted, no skin"),
    ("potato", "Potato, boiled"),
    ("salmon", "Salmon, farmed, cooked"),
    ("tuna", "Tuna, canned in water"),
    ("bean", "Beans, kidney, canned"),
    ("chocolate", "Chocolate, milk"),
    ("butter", "Butter, salted"),
];

pub(crate) fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(single).collect()
}

/// Takes the plural off, well enough to compare two words that went through it.
fn single(word: &str) -> String {
    let n = word.chars().count();
    if let Some(stem) = word.strip_suffix("ies").filter(|_| n > 4) {
        format!("{stem}y")
    } else if let Some(stem) = word.strip_suffix("oes").filter(|_| n > 4) {
        format!("{stem}o")
    } else {
        word.strip_suffix('s').filter(|s| n > 3 && !s.ends_with('s')).unwrap_or(word).into()
    }
}

/// How well a name fits, lower is better. Every word must be the beginning of a word of the name.
fn fit(name: &[String], query: &[String]) -> Option<usize> {
    let mut cost = name.len();
    for (i, q) in query.iter().enumerate() {
        let at = name.iter().position(|n| n.starts_with(q.as_str()))?;
        cost += at.abs_diff(i) * 2 + usize::from(name[at] != *q) * 3;
    }
    Some(cost)
}

/// Words before the first comma that nobody asked for. They make it another food: egg white is not an egg.
fn other(name: &str, query: &[String]) -> usize {
    words(name.split(',').next().unwrap_or(name))
        .iter()
        .filter(|w| !query.iter().any(|q| w.starts_with(q.as_str())))
        .count()
}

/// Foods whose name holds all the words, the best first. Own foods come before those of the table,
/// and favourites before all.
pub fn search<'a>(query: &str, own: &'a [Food], most: usize) -> Vec<&'a Food> {
    let asked = words(query);
    if asked.is_empty() {
        return Vec::new();
    }
    // `rice, cooked` means the same rice as `rice`.
    let bare: Vec<&String> = asked.iter().filter(|w| !MADE.contains(&w.as_str())).collect();
    let mut ways = vec![asked.clone()];
    for (from, to) in WORDS {
        if let Some(at) = asked.iter().position(|w| *w == single(from)) {
            let mut other = asked.clone();
            other.splice(at..=at, words(to));
            ways.push(other);
        }
    }
    let local = tongue().and_then(|t| t.asked(query));
    let table: &'a [Food] = common();
    let all = own.iter().map(|f| (0, f)).chain(table.iter().map(|f| (1, f)));
    let mut found: Vec<((bool, usize, usize), &Food)> = all
        .filter_map(|(rank, food)| {
            let name = words(&food.title());
            // In another language its own names come first, and the English ones are still found.
            let far = if rank == 1 && local.is_some() { 6 } else { 0 };
            let cost = ways
                .iter()
                .enumerate()
                .filter_map(|(i, w)| Some(fit(&name, w)? + (i + other(&food.name, w)) * 2 + far))
                .chain(local.as_ref().and_then(|l| l.fit(food)))
                .min()?;
            let usual = USUAL.iter().any(|(w, name)| rank == 1 && bare == [w] && food.name == *name);
            Some(((!food.favourite, rank, if usual { 0 } else { cost }), food))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    found.into_iter().take(most).map(|f| f.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_whole_and_believable() {
        let lines = TEXT.lines().filter(|l| !l.starts_with('#')).count();
        assert!(common().len() == lines && lines > 780);
        for f in common() {
            let kcal = f.per_100.kcal.unwrap_or_else(|| panic!("{} has no energy", f.name));
            assert_eq!(f.per_100.tidy(), f.per_100, "{}", f.name);
            // Alcohol has energy of its own, and much of cocoa and bran is not digested.
            let special = [
                "Beer",
                "Wine",
                "Spirits",
                "Liqueur",
                "Whisky",
                "Cider",
                "Cocktail",
                "Cocoa",
                "Wheat bran",
                "Oat bran",
            ]
            .iter()
            .any(|w| f.name.starts_with(w));
            if let Some(sum) = f.per_100.worked_out_kcal().filter(|_| !special) {
                assert!((sum - kcal).abs() <= 25.0 + kcal * 0.25, "{}: {kcal} and {sum}", f.name);
            }
            assert!(f.portions.iter().all(|p| p.grams > 0.0 && p.name.len() > 2), "{}", f.name);
        }
        let mut ids: Vec<_> = common().iter().map(|f| &f.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), lines);
    }

    #[test]
    fn finds_by_parts_plurals_and_other_words() {
        let first = |q: &str| search(q, &[], 5).first().map_or("", |f| f.name.as_str());
        assert_eq!(first("banana"), "Banana");
        assert_eq!(first("bananas"), "Banana");
        assert_eq!(first("whole milk"), "Milk, whole");
        assert_eq!(first("tomatoes"), "Tomato");
        assert_eq!(first("zucchini"), "Courgette, boiled");
        assert_eq!(first("spaghetti"), "Pasta, cooked");
        assert_eq!((first("latte"), first("chicken curry")), ("Coffee, latte", "Curry with chicken"));
        assert_eq!((first("sushi"), first("oat milk")), ("Sushi, mixed", "Oat milk"));
        assert_eq!(first("pancakes"), "Pancake");
        assert_eq!((first("eggs"), first("egg white")), ("Egg, boiled", "Egg white"));
        assert_eq!((first("milk"), first("chicken")), ("Milk, 2 % fat", "Chicken breast, roasted, no skin"));
        for (word, name) in USUAL {
            assert_eq!(first(word), name);
        }
        let one = |q: &str| one_of(search(q, &[], 1)[0]).unwrap();
        assert_eq!((one("egg"), one("whole milk"), one("apple with skin")), (50.0, 244.0, 169.0));
        assert!(one("olive oil") < 20.0 && one("peanut butter") < 40.0 && one("mustard") < 20.0);
        assert_eq!((first("rice, cooked"), first("boiled potatoes")), ("Rice, white, cooked", "Potato, boiled"));
        assert_eq!(first("xyzzy"), "");
        assert!(search("", &[], 5).is_empty() && search("bread", &[], 3).len() == 3);
    }

    #[test]
    fn own_foods_and_favourites_come_first() {
        let own = [
            Food { name: "Banana bread".into(), ..Food::default() },
            Food { name: "Banana shake".into(), favourite: true, ..Food::default() },
        ];
        let names: Vec<&str> = search("banana", &own, 3).iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Banana shake", "Banana bread", "Banana"]);
    }
}
