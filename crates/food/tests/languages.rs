// SPDX-License-Identifier: Apache-2.0
//! Foods in the other languages. The language counts for the whole program, so these tests stand alone.

use paceborne_food::{
    table::{common, search},
    text::understand,
};
use paceborne_words::{choose, value, Lang};
use std::sync::{Mutex, PoisonError};

static ONE: Mutex<()> = Mutex::new(());

fn first(query: &str) -> &'static str {
    let id = search(query, &[], 1).first().map(|f| f.id.clone());
    common().iter().find(|f| Some(&f.id) == id.as_ref()).map_or("", |f| &f.name)
}

#[test]
fn finds_foods_by_their_translated_names() {
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    choose(Lang::German);
    for (query, name) in [
        ("Ei", "Egg, boiled"),
        ("Eier", "Egg, boiled"),
        ("brot", "Bread, white"),
        ("Weissbrot", "Bread, white"),
        ("Äpfel", "Apple, with skin"),
        ("Bananen", "Banana"),
        ("Kartoffeln gekocht", "Potato, boiled"),
        ("olivenöl", "Olive oil"),
        ("banana", "Banana"),
    ] {
        assert_eq!(first(query), name, "{query}");
    }
    choose(Lang::Spanish);
    for (query, name) in [
        ("huevos", "Egg, boiled"),
        ("platano", "Banana"),
        ("aceite oliva", "Olive oil"),
        ("fresas", "Strawberries"),
        ("atún", "Tuna, canned in water"),
    ] {
        assert_eq!(first(query), name, "{query}");
    }
    choose(Lang::French);
    for (query, name) in [
        ("œufs", "Egg, boiled"),
        ("oeuf", "Egg, boiled"),
        ("pommes de terre", "Potato, boiled"),
        ("huile d'olive", "Olive oil"),
        ("pomme", "Apple, with skin"),
    ] {
        assert_eq!(first(query), name, "{query}");
    }
}

#[test]
fn every_translated_name_finds_its_food() {
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    for lang in [Lang::German, Lang::Spanish, Lang::French] {
        choose(lang);
        for food in common() {
            let said = value(&food.name);
            let found = search(&said, &[], 8);
            assert!(found.iter().any(|f| value(&f.name) == said), "{said}");
        }
    }
}

#[test]
fn reads_a_meal_in_every_language() {
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let meal = |text: &str| -> Vec<(String, f64, bool)> {
        understand(text, &[])
            .into_iter()
            .map(|f| (f.food.map_or_else(String::new, |f| f.name), f.grams.round(), f.guessed))
            .collect()
    };
    let english = {
        choose(Lang::English);
        meal("2 slices of white bread, a banana and 200 ml whole milk")
    };
    for (lang, text) in [
        (Lang::German, "2 Scheiben Weißbrot, eine Banane und 200ml Vollmilch"),
        (Lang::Spanish, "2 rebanadas de pan blanco, un plátano y 200 ml de leche entera"),
        (Lang::French, "2 tranches de pain blanc, une banane et 200 ml de lait entier"),
    ] {
        choose(lang);
        assert_eq!(meal(text), english, "{text}");
    }
    // The example that the page shows.
    let english = {
        choose(Lang::English);
        meal("two eggs, 80 g oats and a banana")
    };
    for (lang, text) in [
        (Lang::German, "zwei Eier, 80 g Haferflocken und eine Banane"),
        (Lang::Spanish, "dos huevos, 80 g de copos de avena y un plátano"),
        (Lang::French, "deux œufs, 80 g de flocons d’avoine et une banane"),
    ] {
        choose(lang);
        assert_eq!(meal(text), english, "{text}");
    }
    choose(Lang::German);
    assert_eq!(meal("eine halbe Banane")[0].1, 41.0);
    assert_eq!(meal("150 g Reis, gekocht").len(), 1);
    assert!(meal("Erdbeeren")[0].1 > 90.0 && meal("eine Erdbeere")[0].1 < 30.0);
    choose(Lang::French);
    let oil = &meal("2 cuillères à café d'huile d'olive")[0];
    assert!(oil.0 == "Olive oil" && oil.1 < 12.0, "{oil:?}");
    choose(Lang::Spanish);
    assert_eq!(meal("un café con leche").len(), 1);
}
