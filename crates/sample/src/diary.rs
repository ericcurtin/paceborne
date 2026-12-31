// SPDX-License-Identifier: Apache-2.0
//! What the made-up person wrote down.

use crate::{dice, wave, Today};
use chrono::{Datelike, Days, NaiveDate, Weekday};
use paceborne_diary::{
    body::Weighing,
    cycle::{Flow, Signs},
    food::{Food, Meal, Nutrients, Portion},
    glucose::{Glucose, Moment},
    medicine::{Dose, Due, Medicine, Rhythm},
    mood::{Calm, Mood, Symptom},
    pressure::Pressure,
    record::{Record, What},
    water::{self, Drink},
    Entry, Item,
};

const PILL: &str = "sample-vitamin-d";

fn tenth(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Names in the table of common foods, with grams.
type Plate = &'static [(&'static str, f64)];

/// Four times a day with three plates to choose from.
const MEALS: [(f64, Meal, [Plate; 3]); 4] = [
    (
        7.4,
        Meal::Breakfast,
        [
            &[("Oats, dry", 60.0), ("Milk, 2 % fat", 200.0), ("Banana", 110.0)],
            &[("Bread, rye", 90.0), ("Cheese, Gouda", 40.0), ("Tomato", 80.0)],
            &[("Yogurt, plain, whole milk", 200.0), ("Walnuts", 25.0), ("Apple, with skin", 160.0)],
        ],
    ),
    (
        12.7,
        Meal::Lunch,
        [
            &[("Lentil soup", 400.0), ("Bread, wholemeal", 80.0)],
            &[("Rice, brown, cooked", 220.0), ("Chicken breast, roasted, no skin", 130.0), ("Broccoli, boiled", 150.0)],
            &[("Potato, baked with skin", 280.0), ("Cheese, cottage, 2 % fat", 150.0)],
        ],
    ),
    (16.2, Meal::Snack, [&[("Almonds", 25.0)], &[("Pear", 170.0)], &[("Rice cake", 18.0), ("Peanut butter", 20.0)]]),
    (
        19.4,
        Meal::Dinner,
        [
            &[("Pasta, cooked", 260.0), ("Pasta sauce, tomato", 150.0), ("Cheese, Parmesan", 20.0)],
            &[("Salmon, farmed, cooked", 150.0), ("Potato, boiled", 250.0), ("Peas, frozen, boiled", 120.0)],
            &[("Eggs, scrambled", 150.0), ("Bread, multi-grain", 100.0), ("Carrot, raw", 100.0)],
        ],
    ),
];

pub fn entries(d: &Today, offset_min: i32) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut add = |hour: f64, item: Item| {
        let at_ms = d.at(hour);
        let id = format!("sample-{}-{}-{}", item.kind(), d.n, out.len());
        out.push(Entry { id, at_ms, offset_min, note: String::new(), item });
    };
    for i in 0..5 + (3.0 * dice(d.n, 100)) as u64 {
        let ml = [200.0, 250.0, 300.0][(dice(d.n, 110 + i) * 3.0) as usize % 3];
        let what = if i == 0 { water::What::Coffee } else { water::What::Water };
        add(7.5 + 1.8 * i as f64, Item::Water(Drink { ml, what }));
    }
    for (i, (hour, meal, choice)) in MEALS.iter().enumerate() {
        for (name, grams) in choice[(dice(d.n, 120 + i as u64) * 3.0) as usize % 3] {
            if let Some(food) = paceborne_food::table::common().iter().find(|f| f.name == *name) {
                add(*hour, Item::Meal(food.eaten(*grams, *meal)));
            }
        }
    }
    if matches!(d.day.weekday(), Weekday::Mon | Weekday::Wed | Weekday::Sat) {
        let kg = tenth(74.6 - 2.3 * d.along + 0.35 * wave(d.n, 130));
        add(7.0, Item::Weight(Weighing { kg, fat: Some(tenth(24.5 - 1.3 * d.along + 0.4 * wave(d.n, 131))) }));
    }
    // Two weeks of measuring twice a day at the end, and one day in each week before.
    if d.along > 0.92 || d.n % 7 == 3 {
        for (i, hour) in [(0u64, 7.1), (1, 20.5)] {
            let upper = (123.0 + 5.0 * wave(d.n, 140 + i) - 2.0 * i as f64).round();
            let lower = (77.0 + 3.0 * wave(d.n, 142 + i)).round();
            add(hour, Item::Pressure(Pressure { upper, lower, pulse: Some((61.0 + 3.0 * wave(d.n, 144 + i)) as u16) }));
        }
    }
    if d.n % 14 == 5 {
        add(7.2, Item::Glucose(Glucose { mmol: tenth(5.1 + 0.25 * wave(d.n, 150)), moment: Moment::Fasting }));
        add(14.8, Item::Glucose(Glucose { mmol: tenth(6.4 + 0.6 * wave(d.n, 151)), moment: Moment::AfterMeal }));
    }
    let taken = dice(d.n, 160) > 0.07;
    let due = Some(Due { day: d.day, minute: 8 * 60 });
    if taken {
        add(8.1, Item::Dose(Dose { medicine: PILL.into(), due, taken }));
    }
    if dice(d.n, 170) < 0.8 {
        let mood = (3.7 + 0.7 * wave(d.n, 2) - 1.8 * d.ill).round().clamp(1.0, 5.0) as u8;
        let mut tags = vec![["Work", "Family", "Friends", "Outside"][(dice(d.n, 171) * 4.0) as usize % 4].to_string()];
        if d.run.is_some() {
            tags.push("Sport".into());
        }
        if d.ill > 0.0 {
            tags.push("Illness".into());
        }
        let stress = (2.5 - 0.7 * wave(d.n, 2) + 0.8 * d.ill).round().clamp(1.0, 5.0) as u8;
        add(21.0, Item::Mood(Mood { mood, stress: Some(stress), tags }));
    }
    if d.ill > 0.0 {
        let strength = if d.ill > 0.7 { 2 } else { 1 };
        for name in ["Runny nose", "Cough", "Tiredness"] {
            add(9.0, Item::Symptom(Symptom { name: name.into(), strength }));
        }
    } else if dice(d.n, 180) < 0.05 {
        add(15.0, Item::Symptom(Symptom { name: "Headache".into(), strength: 1 }));
    }
    if breathes(d) {
        add(22.0, Item::Calm(Calm { minutes: 5.0, what: "Slow breathing".into(), hrv: None }));
    }
    // Every 28 days or a day more, five days long.
    let flow = [Flow::Medium, Flow::Heavy, Flow::Medium, Flow::Light, Flow::Light];
    let first = [9, 37, 66, 94, 122, 151, 179];
    if let Some(f) = first.iter().find_map(|f| flow.get(d.n.checked_sub(*f)?)) {
        add(8.0, Item::Cycle(Signs { flow: *f, ..Signs::default() }));
    }
    out
}

/// Five minutes of slow breathing that end at ten in the evening.
pub fn breathes(d: &Today) -> bool {
    dice(d.n, 190) < 0.4
}

pub fn medicines(first: NaiveDate) -> Vec<Medicine> {
    let one = |id: &str, name: &str, dose: &str, rhythm, times, left| Medicine {
        id: id.into(),
        name: name.into(),
        dose: dose.into(),
        rhythm,
        times,
        from: first,
        to: None,
        left,
        pieces: Some(1.0),
        note: String::new(),
    };
    vec![
        one(PILL, "Vitamin D (sample)", "1 tablet", Rhythm::Daily, vec![8 * 60], Some(23.0)),
        one("sample-spray", "Nasal spray (sample)", "1 puff", Rhythm::AsNeeded, vec![], None),
    ]
}

pub fn records(today: NaiveDate) -> Vec<Record> {
    let ago = |days: u64| Some(today - Days::new(days));
    let one = |id: &str, title: &str, day, emergency, what| Record {
        id: format!("sample-{id}"),
        title: title.into(),
        day,
        note: String::new(),
        emergency,
        what,
    };
    let vaccination =
        |dose: &str, again| What::Vaccination { dose: dose.into(), product: String::new(), lot: String::new(), again };
    vec![
        one("tetanus", "Tetanus", ago(3400), false, vaccination("booster", Some(today + Days::new(40)))),
        one("flu", "Influenza", ago(95), false, vaccination("", None)),
        one("birch", "Birch pollen", None, true, What::Allergy { reaction: "Sneezing, itchy eyes".into() }),
        one("knee", "Knee operation", ago(2900), false, What::Operation),
        one(
            "ldl",
            "LDL cholesterol",
            ago(61),
            false,
            What::Lab { value: 2.7, unit: "mmol/l".into(), low: None, high: Some(3.0) },
        ),
        one(
            "visit",
            "Yearly check",
            Some(today + Days::new(12)),
            false,
            What::Visit { with: "Dr. Sample".into(), questions: "Is my blood pressure fine?".into() },
        ),
        one("contact", "Kim Sample", None, true, What::Contact { phone: "555 0100".into() }),
    ]
}

/// An own food, as somebody would type it in.
pub fn foods() -> Vec<Food> {
    vec![Food {
        id: "sample-granola".into(),
        name: "Granola from my oven (sample)".into(),
        per_100: Nutrients {
            kcal: Some(452.0),
            protein: Some(11.0),
            fat: Some(20.0),
            saturated: Some(3.0),
            carbs: Some(53.0),
            sugar: Some(17.0),
            fibre: Some(8.0),
            salt: Some(0.1),
        },
        portions: vec![Portion { name: "bowl".into(), grams: 55.0 }],
        source: "own".into(),
        favourite: true,
        ..Food::default()
    }]
}
