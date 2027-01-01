// SPDX-License-Identifier: Apache-2.0
//! Finds foods by their names in the chosen language, and knows its words for numbers and measures.
//! In English nothing of this is used.

use crate::{table::common, text::MADE};
use paceborne_diary::food::Food;
use paceborne_words::{chosen, value, Lang};

/// The words of one language, small and without accents.
pub(crate) struct Tongue {
    /// Words that part two foods.
    between: [&'static str; 2],
    /// Words that say nothing about the food.
    small: &'static [&'static str],
    counts: &'static [(&'static str, f64)],
    /// A measure, and the English word for it.
    measures: &'static [(&'static str, &'static str)],
    made: &'static [&'static str],
    /// What most people mean by one word, as in the English list. Longer names are tied with `-`.
    usual: &'static [(&'static str, &'static str)],
}

const GERMAN: Tongue = Tongue {
    between: [" und ", " mit "],
    small: &["der", "die", "das", "den", "vom", "von"],
    counts: &[
        ("ein", 1.0),
        ("eine", 1.0),
        ("einen", 1.0),
        ("einem", 1.0),
        ("einer", 1.0),
        ("etwas", 1.0),
        ("zwei", 2.0),
        ("drei", 3.0),
        ("vier", 4.0),
        ("funf", 5.0),
        ("sechs", 6.0),
        ("halb", 0.5),
        ("halbe", 0.5),
        ("halben", 0.5),
        ("halber", 0.5),
        ("halbes", 0.5),
    ],
    measures: &[
        ("gramm", "g"),
        ("kilo", "kg"),
        ("scheibe", "slice"),
        ("tasse", "cup"),
        ("becher", "cup"),
        ("glas", "glass"),
        ("schale", "bowl"),
        ("schussel", "bowl"),
        ("teller", "plate"),
        ("flasche", "bottle"),
        ("dose", "can"),
        ("el", "tbsp"),
        ("essloffel", "tbsp"),
        ("tl", "tsp"),
        ("teeloffel", "tsp"),
        ("handvoll", "handful"),
        ("stuck", "piece"),
        ("portion", "portion"),
    ],
    made: &[
        "roh",
        "gekocht",
        "gegart",
        "gebraten",
        "gegrillt",
        "gebacken",
        "gedampft",
        "gerostet",
        "gerauchert",
        "getrocknet",
        "frisch",
        "tiefgekuhlt",
        "natur",
        "geschnitten",
        "gehackt",
        "geschalt",
        "gesalzen",
        "ungesalzen",
    ],
    usual: &[
        ("ei", "Egg, boiled"),
        ("brot", "Bread, white"),
        ("milch", "Milk, 2 % fat"),
        ("reis", "Rice, white, cooked"),
        ("kase", "Cheese, Gouda"),
        ("joghurt", "Yogurt, plain, whole milk"),
        ("jogurt", "Yogurt, plain, whole milk"),
        ("hahnchen", "Chicken breast, roasted, no skin"),
        ("huhn", "Chicken breast, roasted, no skin"),
        ("kartoffel", "Potato, boiled"),
        ("lachs", "Salmon, farmed, cooked"),
        ("thunfisch", "Tuna, canned in water"),
        ("bohne", "Beans, kidney, canned"),
        ("schokolade", "Chocolate, milk"),
        ("butter", "Butter, salted"),
        ("nudel", "Pasta, cooked"),
        ("apfel", "Apple, with skin"),
    ],
};

const SPANISH: Tongue = Tongue {
    between: [" y ", " con "],
    small: &["de", "del", "el", "la", "los", "las", "al", "a"],
    counts: &[
        ("un", 1.0),
        ("una", 1.0),
        ("uno", 1.0),
        ("dos", 2.0),
        ("tres", 3.0),
        ("cuatro", 4.0),
        ("cinco", 5.0),
        ("seis", 6.0),
        ("medio", 0.5),
        ("media", 0.5),
    ],
    measures: &[
        ("gramo", "g"),
        ("kilo", "kg"),
        ("litro", "l"),
        ("rebanada", "slice"),
        ("loncha", "slice"),
        ("rodaja", "slice"),
        ("taza", "cup"),
        ("vaso", "glass"),
        ("copa", "glass"),
        ("bol", "bowl"),
        ("cuenco", "bowl"),
        ("tazon", "bowl"),
        ("plato", "plate"),
        ("botella", "bottle"),
        ("lata", "can"),
        ("cucharada", "tbsp"),
        ("cucharadita", "tsp"),
        ("punado", "handful"),
        ("trozo", "piece"),
        ("pieza", "piece"),
        ("unidad", "piece"),
        ("racion", "portion"),
        ("porcion", "portion"),
    ],
    made: &[
        "crudo",
        "cruda",
        "cocido",
        "cocida",
        "cocinado",
        "cocinada",
        "hervido",
        "hervida",
        "frito",
        "frita",
        "asado",
        "asada",
        "plancha",
        "horno",
        "tostado",
        "tostada",
        "ahumado",
        "ahumada",
        "seco",
        "seca",
        "fresco",
        "fresca",
        "congelado",
        "congelada",
        "natural",
        "cortado",
        "cortada",
        "picado",
        "picada",
        "pelado",
        "pelada",
        "salado",
        "salada",
    ],
    usual: &[
        ("huevo", "Egg, boiled"),
        ("pan", "Bread, white"),
        ("leche", "Milk, 2 % fat"),
        ("arroz", "Rice, white, cooked"),
        ("queso", "Cheese, Gouda"),
        ("yogur", "Yogurt, plain, whole milk"),
        ("pollo", "Chicken breast, roasted, no skin"),
        ("patata", "Potato, boiled"),
        ("papa", "Potato, boiled"),
        ("salmon", "Salmon, farmed, cooked"),
        ("atun", "Tuna, canned in water"),
        ("alubia", "Beans, kidney, canned"),
        ("frijol", "Beans, kidney, canned"),
        ("judia", "Beans, kidney, canned"),
        ("chocolate", "Chocolate, milk"),
        ("mantequilla", "Butter, salted"),
        ("manzana", "Apple, with skin"),
        ("platano", "Banana"),
        ("banana", "Banana"),
    ],
};

const FRENCH: Tongue = Tongue {
    between: [" et ", " avec "],
    small: &["de", "du", "des", "d", "l", "le", "la", "les", "a", "au", "aux"],
    counts: &[
        ("un", 1.0),
        ("une", 1.0),
        ("deux", 2.0),
        ("trois", 3.0),
        ("quatre", 4.0),
        ("cinq", 5.0),
        ("six", 6.0),
        ("demi", 0.5),
        ("demie", 0.5),
    ],
    measures: &[
        ("gramme", "g"),
        ("kilo", "kg"),
        ("litre", "l"),
        ("tranche", "slice"),
        ("tasse", "cup"),
        ("verre", "glass"),
        ("bol", "bowl"),
        ("assiette", "plate"),
        ("bouteille", "bottle"),
        ("canette", "can"),
        ("boite", "can"),
        ("cuillere", "tbsp"),
        ("poignee", "handful"),
        ("morceau", "piece"),
        ("part", "portion"),
        ("portion", "portion"),
    ],
    made: &[
        "cru", "crue", "cuit", "cuite", "dur", "bouilli", "bouillie", "frit", "frite", "grille", "grillee", "roti",
        "rotie", "poche", "pochee", "fume", "fumee", "seche", "sechee", "frais", "fraiche", "surgele", "surgelee",
        "nature", "hache", "hachee", "pele", "pelee", "sale", "salee",
    ],
    usual: &[
        ("oeuf", "Egg, boiled"),
        ("pain", "Bread, white"),
        ("lait", "Milk, 2 % fat"),
        ("riz", "Rice, white, cooked"),
        ("fromage", "Cheese, Gouda"),
        ("yaourt", "Yogurt, plain, whole milk"),
        ("yogourt", "Yogurt, plain, whole milk"),
        ("poulet", "Chicken breast, roasted, no skin"),
        ("pomme-terre", "Potato, boiled"),
        ("saumon", "Salmon, farmed, cooked"),
        ("thon", "Tuna, canned in water"),
        ("haricot", "Beans, kidney, canned"),
        ("chocolat", "Chocolate, milk"),
        ("beurre", "Butter, salted"),
        ("pate", "Pasta, cooked"),
        ("pomme", "Apple, with skin"),
    ],
};

pub(crate) fn tongue() -> Option<&'static Tongue> {
    match chosen() {
        Lang::English => None,
        Lang::German => Some(&GERMAN),
        Lang::Spanish => Some(&SPANISH),
        Lang::French => Some(&FRENCH),
    }
}

/// Small letters without accents, so that `pure` finds `Purée`.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ß' => out.push_str("ss"),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            c => out.push(c),
        }
    }
    out
}

fn words(text: &str) -> Vec<String> {
    plain(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(Into::into).collect()
}

/// Whether one word is the other, or more than one of it.
fn same(a: &str, b: &str) -> bool {
    let many = |one: &str, more: &str| {
        one.len() > 1
            && more.strip_prefix(one).is_some_and(|end| ["", "e", "n", "s", "x", "en", "er", "es"].contains(&end))
    };
    many(a, b) || many(b, a)
}

/// How far a word of a name is from one that was typed. German ties words together: `Brot` is in `Weißbrot`.
fn apart(name: &str, asked: &str) -> Option<usize> {
    if name == asked {
        Some(0)
    } else if same(name, asked) {
        Some(1)
    } else if name.starts_with(asked) {
        Some(3)
    } else {
        (asked.len() > 3 && name.contains(asked)).then_some(5)
    }
}

/// What somebody typed, ready to be compared with many names.
pub(crate) struct Asked {
    words: Vec<String>,
    usual: Option<&'static str>,
}

impl Tongue {
    pub(crate) fn asked(&self, query: &str) -> Option<Asked> {
        let mut words = words(query);
        words.retain(|w| !self.small.contains(&&w[..]));
        let bare: Vec<&str> = words.iter().map(|w| &w[..]).filter(|w| !self.made(w) && !MADE.contains(w)).collect();
        let is = |usual: &str| {
            let parts = usual.split('-');
            parts.clone().count() == bare.len() && parts.zip(&bare).all(|(a, b)| same(a, b))
        };
        let usual = self.usual.iter().find(|u| is(u.0)).map(|u| u.1);
        (!words.is_empty()).then_some(Asked { words, usual })
    }

    /// Puts every food on a line of its own. `Café con leche` is one food.
    pub(crate) fn part(&self, text: &str) -> String {
        let mut out = text.to_string();
        for between in self.between {
            if !out.contains(between) {
                continue;
            }
            let low = plain(&out);
            let whole =
                common().iter().map(|f| plain(&value(&f.name)).replace(',', "")).filter(|n| n.contains(between));
            let kept: Vec<String> = whole.filter(|n| low.contains(&n[..])).collect();
            let mut line = String::new();
            for piece in out.split(between) {
                let is_one = !line.is_empty() && {
                    let with = plain(&format!("{line}{between}{piece}"));
                    let at = plain(&line).len();
                    kept.iter().any(|n| with.match_indices(&n[..]).any(|(from, n)| from < at && from + n.len() > at))
                };
                if !line.is_empty() {
                    line.push_str(if is_one { between } else { "\n" });
                }
                line.push_str(piece);
            }
            out = line;
        }
        out
    }

    /// Takes off what stands before the food: `de`, `d'`, and the kind of spoon.
    pub(crate) fn bare(&self, list: &mut Vec<String>) {
        while let Some(first) = list.first_mut() {
            if let Some((_, rest)) = first.split_once(['\'', '’']).filter(|(a, _)| matches!(*a, "d" | "l")) {
                *first = rest.to_string();
                return;
            }
            if list.len() < 2 || !self.small.contains(&&plain(&list[0])[..]) {
                return;
            }
            list.remove(0);
        }
    }

    pub(crate) fn count(&self, word: &str) -> Option<f64> {
        let word = plain(word);
        self.counts.iter().find(|c| c.0 == word).map(|c| c.1)
    }

    /// The English word for a measure.
    pub(crate) fn measure(&self, word: &str) -> Option<&'static str> {
        let word = plain(word);
        let word = word.trim_end_matches('.');
        self.measures
            .iter()
            .find(|m| m.0 == word)
            .or_else(|| self.measures.iter().find(|m| same(m.0, word)))
            .map(|m| m.1)
    }

    pub(crate) fn made(&self, word: &str) -> bool {
        let word = plain(word);
        self.made.iter().any(|m| same(m, &word))
    }
}

impl Asked {
    /// How well the food fits by its name in the chosen language, lower is better.
    pub(crate) fn fit(&self, food: &Food) -> Option<usize> {
        if self.usual == Some(&food.name) {
            return Some(0);
        }
        let said = value(&food.name);
        let name = words(&said);
        let mut cost = name.len();
        for (i, q) in self.words.iter().enumerate() {
            let (at, far) =
                name.iter().enumerate().filter_map(|(at, n)| Some((at, apart(n, q)?))).min_by_key(|(_, far)| *far)?;
            cost += at.abs_diff(i) * 2 + far;
        }
        let first = words(said.split(',').next().unwrap_or(&said));
        let other = first.iter().filter(|w| !self.words.iter().any(|q| apart(w, q).is_some())).count();
        Some(cost + other * 2)
    }
}

/// `cuillère à café` and `cuillère à soupe` are two measures of three words.
pub(crate) fn spoon(list: &mut Vec<String>) {
    if list.len() > 3 && plain(&list[0]).starts_with("cuiller") && plain(&list[1]) == "a" {
        let tea = plain(&list[2]) == "cafe";
        list.splice(..3, [if tea { "tsp" } else { "tbsp" }.to_string()]);
    }
}

/// Whether the word is the name of a food that is spoken of as many, such as `Erdbeeren`.
pub(crate) fn is_many(food: &Food, word: &str) -> bool {
    let word = plain(word);
    food.name.split([',', ' ']).next().is_some_and(|w| w.ends_with('s'))
        && words(&value(&food.name)).iter().any(|w| w.ends_with(&word))
}
