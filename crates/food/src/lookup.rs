// SPDX-License-Identifier: Apache-2.0
//! Asks an open food service about a barcode. Off until it is switched on. This file only makes the
//! request and reads the answer; the caller sends it and keeps the answer in the store.

use paceborne_diary::food::{Food, Nutrients, Portion};
use paceborne_words::say;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SOURCE: &str = "open-food-facts";
/// The licence asks for this line next to the data.
pub const CREDIT: &str = "Open Food Facts contributors, Open Database License (ODbL) 1.0";
pub const LICENCE: &str = "https://opendatacommons.org/licenses/odbl/1-0/";
/// Shown beside the switch.
pub const WHAT_IS_SENT: &str = "When you scan or type a barcode that Paceborne does not know yet, its digits go to Open Food \
Facts, together with your network address and the name of this app. Nothing about you, your meals or your health is sent. \
Answers are kept on the device, so that the same barcode is not asked twice.";

/// An answer is asked for again after this time.
pub const KEEP_MS: i64 = 90 * 86_400_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Another address with the same service, such as a copy of your own.
    pub address: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { on: false, address: "https://world.openfoodfacts.org".into() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub url: String,
    pub user_agent: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The switch is off. Show `WHAT_IS_SENT`.
    Off,
    /// The digits are not a barcode of a product.
    Digits,
    /// Only https, or http on this computer and in the home network.
    Address,
}

const FIELDS: &str = "code,product_name,generic_name,brands,nutriments,serving_size,serving_quantity,product_quantity";

pub fn request(settings: &Settings, digits: &str, version: &str) -> Result<Request, Refused> {
    if !settings.on {
        return Err(Refused::Off);
    }
    let code = crate::barcode::product(digits).ok_or(Refused::Digits)?;
    let address = settings.address.trim().trim_end_matches('/');
    if !paceborne_core::address::is_safe(address) {
        return Err(Refused::Address);
    }
    Ok(Request {
        url: format!("{address}/api/v2/product/{code}.json?fields={FIELDS}"),
        user_agent: format!("Paceborne/{version} (https://github.com/ericcurtin/paceborne)"),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Found(Box<Food>),
    /// The service does not know the barcode. This is worth keeping too.
    Unknown,
    /// Too many questions or a service that is down. Ask again later and keep nothing.
    Later,
    /// Not what the service usually says.
    Broken(String),
}

/// Reads what came back. The words of the service are data from strangers: they are cut to a length
/// and values that cannot be true are left out.
pub fn read(code: &str, status: u16, body: &str) -> Answer {
    match status {
        200 | 404 => {}
        429 | 500..=599 => return Answer::Later,
        s => return Answer::Broken(say!("the food service answered with {s}.")),
    }
    let Ok(json) = serde_json::from_str::<Value>(body) else {
        return if status == 404 { Answer::Unknown } else { Answer::Broken("the answer could not be read.".into()) };
    };
    let product = &json["product"];
    if !product.is_object() || json["status"].as_i64() == Some(0) {
        return Answer::Unknown;
    }
    match food(code, product) {
        Some(food) => Answer::Found(Box::new(food)),
        None => Answer::Unknown,
    }
}

/// A number, also when it is written as text.
fn number(v: &Value) -> Option<f64> {
    let n = v.as_f64().or_else(|| v.as_str()?.trim().replace(',', ".").parse().ok())?;
    n.is_finite().then_some(n)
}

fn words(v: &Value, most: usize) -> String {
    let text: String = v.as_str().unwrap_or("").chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

fn food(code: &str, p: &Value) -> Option<Food> {
    let name = [&p["product_name"], &p["generic_name"]].map(|v| words(v, 120)).into_iter().find(|n| !n.is_empty())?;
    let n = &p["nutriments"];
    let of = |key: &str| number(&n[format!("{key}_100g")]);
    let kcal = of("energy-kcal").or_else(|| Some(of("energy-kj").or_else(|| of("energy"))? / 4.184));
    let per_100 = Nutrients {
        kcal,
        protein: of("proteins"),
        fat: of("fat"),
        saturated: of("saturated-fat"),
        carbs: of("carbohydrates"),
        sugar: of("sugars"),
        fibre: of("fiber"),
        salt: of("salt").or_else(|| Some(of("sodium")? * 2.5)),
    }
    .tidy();
    let mut portions = Vec::new();
    let mut portion = |name: String, grams: Option<f64>| {
        if let Some(grams) = grams.filter(|g| (0.5..=5000.0).contains(g)) {
            portions.push(Portion { name, grams });
        }
    };
    let size = words(&p["serving_size"], 40);
    let size = if size.is_empty() { "1 serving".into() } else { say!("1 serving ({size})") };
    portion(size, number(&p["serving_quantity"]));
    portion("1 pack".into(), number(&p["product_quantity"]));
    let brand = words(&p["brands"], 200).split(',').next().unwrap_or("").trim().chars().take(60).collect();
    Some(Food {
        id: format!("{SOURCE}-{code}"),
        name,
        brand,
        per_100,
        portions,
        source: SOURCE.into(),
        barcode: Some(code.into()),
        favourite: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "4006381333931";

    fn on() -> Settings {
        Settings { on: true, ..Settings::default() }
    }

    #[test]
    fn nothing_is_asked_until_it_is_switched_on() {
        assert_eq!(request(&Settings::default(), CODE, "0.1"), Err(Refused::Off));
        assert_eq!(request(&on(), "4006381333932", "0.1"), Err(Refused::Digits));
        let http = Settings { address: "http://example.com".into(), ..on() };
        assert_eq!(request(&http, CODE, "0.1"), Err(Refused::Address));
        let r = request(&on(), CODE, "0.1.7").unwrap();
        assert!(r.url.starts_with("https://world.openfoodfacts.org/api/v2/product/4006381333931.json?fields=code,"));
        assert_eq!(r.user_agent, "Paceborne/0.1.7 (https://github.com/ericcurtin/paceborne)");
        assert!(!WHAT_IS_SENT.contains("  "));
    }

    #[test]
    fn reads_a_product() {
        let body = r#"{"code":"4006381333931","status":1,"product":{"product_name":" Sample  oat bar ","brands":"Example,Other",
            "serving_size":"40 g","serving_quantity":"40","product_quantity":200,"nutriments":{"energy-kcal_100g":412,
            "proteins_100g":"8,1","fat_100g":15,"carbohydrates_100g":58.5,"sugars_100g":950,"salt_100g":0.4}}}"#;
        let Answer::Found(f) = read(CODE, 200, body) else { panic!() };
        assert_eq!((f.title().as_str(), f.barcode.as_deref()), ("Sample oat bar (Example)", Some(CODE)));
        assert_eq!((f.per_100.kcal, f.per_100.protein, f.per_100.sugar), (Some(412.0), Some(8.1), None));
        assert_eq!(
            f.portions.iter().map(|p| (p.name.as_str(), p.grams)).collect::<Vec<_>>(),
            [("1 serving (40 g)", 40.0), ("1 pack", 200.0)]
        );
        assert_eq!(crate::credit(&f.source), CREDIT);
    }

    #[test]
    fn energy_in_kilojoules_and_sodium() {
        let body = r#"{"status":1,"product":{"generic_name":"Juice","nutriments":{"energy_100g":184.096,"sodium_100g":0.02}}}"#;
        let Answer::Found(f) = read(CODE, 200, body) else { panic!() };
        assert!((f.per_100.kcal.unwrap() - 44.0).abs() < 1e-9 && (f.per_100.salt.unwrap() - 0.05).abs() < 1e-9);
    }

    #[test]
    fn answers_without_a_product() {
        assert_eq!(read(CODE, 404, r#"{"status":0,"status_verbose":"product not found"}"#), Answer::Unknown);
        assert_eq!(read(CODE, 200, r#"{"status":1,"product":{"nutriments":{}}}"#), Answer::Unknown);
        assert_eq!((read(CODE, 503, ""), read(CODE, 429, "")), (Answer::Later, Answer::Later));
        assert!(matches!(read(CODE, 200, "<html>"), Answer::Broken(_)));
        assert!(matches!(read(CODE, 403, ""), Answer::Broken(_)));
    }
}
