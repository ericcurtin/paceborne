// SPDX-License-Identifier: Apache-2.0
//! Questions about the own values and records in plain words. The answer is a value or a list of what
//! is there, never a word about what it means.

use crate::{
    lab,
    medicine::Medicine,
    record::{due, Record, What},
};
use chrono::{Days, NaiveDate};
use paceborne_health::{Kind, Numbers};
use paceborne_train::ask::{names_sport, when, words, Answer, Column, When};

pub const EXAMPLES: [&str; 6] = [
    "How did I sleep last week?",
    "How many steps did I walk this month?",
    "What was my highest resting heart rate this year?",
    "What do I weigh?",
    "Which vaccinations are due?",
    "Which medicines do I take?",
];

/// Something that has one value a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// Minutes asleep.
    Sleep,
    Of(Kind),
    /// One of `food::NAMES`, from the meals.
    Eaten(usize),
}

impl Value {
    fn name(self) -> &'static str {
        match self {
            Value::Sleep => "sleep",
            Value::Of(kind) => kind.name(),
            Value::Eaten(i) => EATEN[i],
        }
    }

    fn is_sum(self) -> bool {
        match self {
            Value::Sleep => false,
            Value::Of(kind) => kind.is_sum(),
            Value::Eaten(_) => true,
        }
    }

    /// Columns begin at nothing, so they suit only what can be nothing.
    fn has_columns(self) -> bool {
        self == Value::Sleep || self.is_sum()
    }
}

/// Names of `food::NAMES` that stand alone.
const EATEN: [&str; 8] = ["Energy eaten", "Protein", "Fat", "Saturated fat", "Carbohydrate", "Sugar", "Fibre", "Salt"];

pub struct Known<'a> {
    /// The days of the value that the question wants.
    pub numbers: &'a Numbers,
    /// The lower blood pressure of the same days.
    pub lower: &'a Numbers,
    pub records: &'a [Record],
    pub medicines: &'a [Medicine],
    /// How a value is written, with its unit.
    pub text: &'a dyn Fn(Value, f64, Option<f64>) -> String,
}

/// Words side by side, and what they stand for. The longer ones first.
const VALUES: [(&str, Value); 43] = [
    ("resting heart", Value::Of(Kind::RestingHeart)),
    ("resting pulse", Value::Of(Kind::RestingHeart)),
    ("heart rate variability", Value::Of(Kind::Hrv)),
    ("hrv", Value::Of(Kind::Hrv)),
    ("heart rate", Value::Of(Kind::Heart)),
    ("pulse", Value::Of(Kind::Heart)),
    ("blood pressure", Value::Of(Kind::BloodPressure)),
    ("blood oxygen", Value::Of(Kind::Oxygen)),
    ("oxygen", Value::Of(Kind::Oxygen)),
    ("blood glucose", Value::Of(Kind::Glucose)),
    ("blood sugar", Value::Of(Kind::Glucose)),
    ("glucose", Value::Of(Kind::Glucose)),
    ("skin temperature", Value::Of(Kind::SkinTemperature)),
    ("body temperature", Value::Of(Kind::BodyTemperature)),
    ("temperature", Value::Of(Kind::BodyTemperature)),
    ("fever", Value::Of(Kind::BodyTemperature)),
    ("breathing", Value::Of(Kind::Breathing)),
    ("breaths", Value::Of(Kind::Breathing)),
    ("body fat", Value::Of(Kind::BodyFat)),
    ("protein", Value::Eaten(1)),
    ("saturated fat", Value::Eaten(3)),
    ("fat", Value::Eaten(2)),
    ("carbohydrate", Value::Eaten(4)),
    ("carbohydrates", Value::Eaten(4)),
    ("carbs", Value::Eaten(4)),
    ("sugar", Value::Eaten(5)),
    ("fibre", Value::Eaten(6)),
    ("fiber", Value::Eaten(6)),
    ("salt", Value::Eaten(7)),
    ("calories did i eat", Value::Of(Kind::Food)),
    ("vo2 max", Value::Of(Kind::Vo2Max)),
    ("weigh", Value::Of(Kind::Weight)),
    ("weight", Value::Of(Kind::Weight)),
    ("water", Value::Of(Kind::Water)),
    ("drink", Value::Of(Kind::Water)),
    ("drank", Value::Of(Kind::Water)),
    ("eat", Value::Of(Kind::Food)),
    ("ate", Value::Of(Kind::Food)),
    ("steps", Value::Of(Kind::Steps)),
    ("floors", Value::Of(Kind::Floors)),
    ("sleep", Value::Sleep),
    ("slept", Value::Sleep),
    ("asleep", Value::Sleep),
];

/// Too common in names and questions to find a record by.
const COMMON: [&str; 16] = [
    "blood", "test", "with", "from", "last", "total", "level", "value", "acute", "free", "left", "right", "health",
    "doctor", "week", "month",
];

/// Five years back is far enough for a best.
const YEARS: u64 = 5 * 365;

fn day(d: NaiveDate) -> String {
    d.format("%-d %B %Y").to_string()
}

fn plain(value: String, lines: Vec<String>, read: String) -> Answer {
    Answer { value, lines, read, activity: None, columns: vec![] }
}

fn value(w: &[String]) -> Option<Value> {
    let text = format!(" {} ", w.join(" "));
    let value = VALUES.iter().find(|(name, _)| text.contains(&format!(" {name} ")))?.1;
    // `How much iron did I eat` asks for something that the meals do not hold.
    let of = w.windows(2).find(|p| p[0] == "much").map(|p| p[1].as_str());
    if value == Value::Of(Kind::Food) && of.is_some_and(|w| !["did", "do", "have", "food", "energy"].contains(&w)) {
        return None;
    }
    // The heart rate of a run is a question about training, and so is the highest one ever.
    let sport = names_sport(w) || value == Value::Of(Kind::Heart) && is_high(w);
    (!sport || value == Value::Of(Kind::Steps)).then_some(value)
}

/// `Last night` belongs to the day of waking up.
fn time(w: &[String], value: Option<Value>, today: NaiveDate) -> Option<When> {
    let night = value == Some(Value::Sleep) && w.windows(2).any(|p| p[0] == "last" && p[1] == "night");
    if night {
        return Some(When { from: today, to: today + Days::new(1), name: "last night".into(), before: None });
    }
    when(w, today)
}

/// The value that a question is about, and the first day that the answer needs.
pub fn wants(question: &str, today: NaiveDate) -> Option<(Value, NaiveDate)> {
    let w = words(question);
    let value = value(&w)?;
    let first = match time(&w, Some(value), today) {
        Some(t) => t.before.map_or(t.from, |b| b.0.min(t.from)),
        None if is_high(&w) || is_low(&w) => today - Days::new(YEARS),
        None if is_change(&w) => today - Days::new(365),
        None => today - Days::new(90),
    };
    Some((value, first.max(today - Days::new(YEARS))))
}

/// None when the question holds nothing that is known here.
pub fn answer(question: &str, known: &Known, today: NaiveDate) -> Option<Answer> {
    let w = words(question);
    let value = value(&w);
    let when = time(&w, value, today);
    match value {
        Some(v) => Some(measured(v, &w, when, known, today)),
        None if names_sport(&w) || is_high(&w) && w.iter().any(|w| w == "heart" || w == "pulse") => None,
        None => written(&w, when, known, today),
    }
}

fn is_high(w: &[String]) -> bool {
    let list = ["highest", "most", "max", "maximum", "best", "longest", "biggest"];
    // The name of the value is no question for the highest one.
    w.iter().enumerate().any(|(i, x)| list.contains(&x.as_str()) && !(x == "max" && i > 0 && w[i - 1].ends_with('2')))
}

fn is_low(w: &[String]) -> bool {
    let list = ["lowest", "least", "min", "minimum", "worst", "shortest", "fewest"];
    w.iter().any(|w| list.contains(&w.as_str()))
}

fn is_change(w: &[String]) -> bool {
    let list = ["lose", "lost", "gain", "gained", "change", "changed", "drop", "dropped", "rise", "risen"];
    w.iter().any(|w| list.contains(&w.as_str()))
}

fn measured(value: Value, w: &[String], when: Option<When>, known: &Known, today: NaiveDate) -> Answer {
    let any = |list: &[&str]| w.iter().any(|w| list.contains(&w.as_str()));
    let all = known.numbers;
    let say = |v: f64| (known.text)(value, v, None);
    // Blood pressure has two values.
    let both = |v: f64, list: &[(NaiveDate, f64)]| {
        let lower: Vec<f64> = list.iter().filter_map(|d| known.lower.get(&d.0).copied()).collect();
        (known.text)(value, v, (!lower.is_empty()).then(|| lower.iter().sum::<f64>() / lower.len() as f64))
    };
    let end = today + Days::new(1);
    let inside = |from: NaiveDate, to: NaiveDate| -> Vec<(NaiveDate, f64)> {
        all.range(from..to.max(from)).map(|(d, v)| (*d, *v)).collect()
    };
    let average = |list: &[(NaiveDate, f64)]| list.iter().map(|v| v.1).sum::<f64>() / list.len().max(1) as f64;
    let (high, low) = (is_high(w), is_low(w));
    // A temperature in °F starts at 32, so a difference of two cannot be written like a value.
    let plain_zero = !matches!(value, Value::Of(Kind::BodyTemperature | Kind::SkinTemperature | Kind::BloodPressure));
    if is_change(w) && !value.has_columns() && plain_zero {
        let (from, to, name) =
            when.map_or((end - Days::new(365), end, "the last 12 months".into()), |t| (t.from, t.to.min(end), t.name));
        let read = format!("{}, first and last value, {name}", value.name());
        let list = inside(from, to);
        let [first, .., last] = list.as_slice() else {
            return plain("Not enough values in this time".into(), vec![], read);
        };
        let by = last.1 - first.1;
        let told = say(by.abs());
        let text = match () {
            _ if told == say(0.0) => "No change".into(),
            _ if by > 0.0 => format!("{told} more"),
            _ => format!("{told} less"),
        };
        let line = |d: &(NaiveDate, f64)| format!("{} on {}", say(d.1), day(d.0));
        return plain(text, vec![format!("From {} to {}.", line(first), line(last))], read);
    }
    if when.is_none() && !high && !low && !value.has_columns() {
        let read = format!("{}, the latest value", value.name());
        let Some((d, v)) = all.range(..end).next_back() else {
            return plain("No value yet".into(), vec![], read);
        };
        let month = inside(end - Days::new(30), end);
        let mut lines = vec![format!("On {}.", day(*d))];
        if month.len() > 1 {
            lines.push(format!("The average of the last 30 days is {}.", both(average(&month), &month)));
        }
        return plain(both(*v, &[(*d, *v)]), lines, read);
    }
    let (from, to, name) = match &when {
        Some(t) => (t.from, t.to.min(end), t.name.clone()),
        None if high || low => (NaiveDate::MIN, end, "the days that are here".into()),
        // Today is not over, which would make the average of a sum too small.
        None if value.is_sum() => (today - Days::new(7), today, "the last 7 days".into()),
        None => (end - Days::new(7), end, "the last 7 days".into()),
    };
    let list = inside(from, to);
    if high || low {
        let read = format!("{}, the {} of a day, {name}", value.name(), if high { "highest" } else { "lowest" });
        let best = if high {
            list.iter().max_by(|a, b| a.1.total_cmp(&b.1))
        } else {
            list.iter().min_by(|a, b| a.1.total_cmp(&b.1))
        };
        return match best {
            None => plain("No value in this time".into(), vec![], read),
            Some((d, v)) => plain(
                both(*v, &[(*d, *v)]),
                vec![
                    format!("On {}.", day(*d)),
                    format!("The average of these days is {}.", both(average(&list), &list)),
                ],
                read,
            ),
        };
    }
    let days = |n: usize| if n == 1 { "1 day".to_string() } else { format!("{n} days") };
    let one_day = to - Days::new(1) == from;
    let read = |what: &str| {
        if one_day {
            format!("{}, {name}", value.name())
        } else {
            format!("{}, {what}, {name}", value.name())
        }
    };
    if list.is_empty() {
        return plain("No value in this time".into(), vec![], read("average of a day"));
    }
    let mean = average(&list);
    let total = value.is_sum() && any(&["many", "much", "total", "altogether"]) && when.is_some() && list.len() > 1;
    let mut lines = Vec::new();
    if total {
        lines.push(format!("{} a day on average, from {}.", say(mean), days(list.len())));
    } else if list.len() > 1 {
        let (least, most) = list.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v.1), b.max(v.1)));
        lines.push(format!("Between {} and {}, from {}.", say(least), say(most), days(list.len())));
    }
    if let Some((from, to, name)) = when.and_then(|t| t.before) {
        let old = inside(from, to);
        if !old.is_empty() {
            let v = if total { say(average(&old) * old.len() as f64) } else { both(average(&old), &old) };
            lines.push(format!("{name}: {v}."));
        }
    }
    let columns = if value.has_columns() { columns(&list, from, to, say) } else { vec![] };
    Answer {
        value: if total { say(mean * list.len() as f64) } else { both(mean, &list) },
        lines,
        read: read(if total { "added up" } else { "average of a day" }),
        activity: None,
        columns,
    }
}

/// A column a day for up to two weeks, else the average day of every week, the latest ones.
fn columns(list: &[(NaiveDate, f64)], from: NaiveDate, to: NaiveDate, say: impl Fn(f64) -> String) -> Vec<Column> {
    const MOST: i64 = 14;
    let from = list.first().map_or(from, |f| f.0.max(from));
    let step = if (to - from).num_days() <= MOST { 1 } else { 7 };
    let n = (to - from).num_days().div_euclid(step).min(MOST);
    if n < 2 {
        return vec![];
    }
    let form = if step == 1 && n <= 7 { "%a" } else { "%-d %b" };
    let apart = if n <= 7 { 1 } else { (n + 3) / 4 };
    let columns = (0..n).rev().map(|back| {
        let first = to - Days::new(((back + 1) * step) as u64);
        let last = first + Days::new(step as u64);
        let part: Vec<f64> = list.iter().filter(|v| v.0 >= first && v.0 < last).map(|v| v.1).collect();
        let v = part.iter().sum::<f64>() / part.len().max(1) as f64;
        Column {
            label: if back % apart == 0 { first.format(form).to_string() } else { String::new() },
            value: v,
            text: say(v),
            strong: false,
        }
    });
    let columns: Vec<_> = columns.collect();
    if columns.iter().filter(|c| c.value > 0.0).count() > 1 {
        columns
    } else {
        vec![]
    }
}

fn written(w: &[String], when: Option<When>, known: &Known, today: NaiveDate) -> Option<Answer> {
    let starts = |list: &[&str]| w.iter().any(|w| list.iter().any(|l| w.starts_with(l)));
    let is = |list: &[&str]| w.iter().any(|w| list.contains(&w.as_str()));
    let name = |r: &Record| match r.detail() {
        d if d.is_empty() => r.title.clone(),
        d => format!("{}: {d}", r.title),
    };
    let inside = |r: &&Record| when.as_ref().is_none_or(|t| r.day.is_some_and(|d| d >= t.from && d < t.to));
    let about = |what: &str| when.as_ref().map_or(what.to_string(), |t| format!("{what}, {}", t.name));

    // A name of its own, such as tetanus or ferritin.
    let named = |title: &str| {
        words(title).iter().any(|t| t.chars().count() >= 3 && !COMMON.contains(&t.as_str()) && w.contains(t))
    };
    let mut found: Vec<&Record> = known.records.iter().filter(|r| named(&r.title)).filter(inside).collect();
    if !found.is_empty() {
        found.sort_by_key(|r| std::cmp::Reverse(r.day));
        let first = found[0];
        let one = found.iter().all(|r| r.title == first.title);
        let value = match (&first.what, first.day) {
            (What::Lab { value, unit, .. }, _) if one => format!("{value} {unit}").trim().to_string(),
            (_, Some(d)) if one => day(d),
            _ if one => first.title.clone(),
            _ => format!("{} records", found.len()),
        };
        return Some(plain(value, found.iter().map(|r| name(r)).collect(), about("your records with this name")));
    }
    let medicine = |m: &Medicine| {
        [m.name.clone(), m.dose.clone()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
    };
    let own: Vec<&Medicine> = known.medicines.iter().filter(|m| named(&m.name)).collect();
    if let Some(m) = own.first() {
        let mut lines: Vec<String> = own.iter().map(|m| medicine(m)).collect();
        lines.push(match m.to {
            Some(to) => format!("From {} to {}.", day(m.from), day(to)),
            None => format!("Since {}.", day(m.from)),
        });
        return Some(plain(m.name.clone(), lines, "your medicines with this name".into()));
    }

    if starts(&["medicine", "medication", "pill", "tablet"]) {
        let on: Vec<String> = known
            .medicines
            .iter()
            .filter(|m| m.from <= today && m.to.is_none_or(|to| to >= today))
            .map(medicine)
            .collect();
        return Some(counted(on, "medicine", "medicines", "your medicines of today".into()));
    }
    let shot = starts(&["vaccin", "jab", "immuni"]) || is(&["shot", "shots"]);
    if shot && is(&["due", "next", "need"]) {
        let list = due(known.records, today, 366);
        let lines = list
            .iter()
            .map(|(r, d)| format!("{} {} due on {}.", r.title, if *d < today { "was" } else { "is" }, day(*d)));
        let value = match list.first() {
            None => "None in the next year".to_string(),
            Some((r, _)) => r.title.clone(),
        };
        return Some(plain(value, lines.collect(), "vaccinations that are due within a year".into()));
    }
    let groups: [(bool, &str, &str, &str); 6] = [
        (shot, "Vaccinations", "vaccination", "vaccinations"),
        (starts(&["allerg"]), "Allergies", "allergy", "allergies"),
        (starts(&["condition", "diagnos", "illness"]), "Conditions", "condition", "conditions"),
        (starts(&["operation", "surger"]), "Operations", "operation", "operations"),
        (starts(&["visit", "appointment"]) || is(&["doctor"]), "Visits", "visit", "visits"),
        (
            starts(&["lab"]) || w.windows(2).any(|p| p[0] == "blood" && p[1].starts_with("test")),
            "Laboratory values",
            "laboratory value",
            "laboratory values",
        ),
    ];
    let Some((_, group, one, many)) = groups.into_iter().find(|g| g.0) else {
        // A value that is known, but not of this person.
        let lab = lab::named(w)?;
        return Some(plain(format!("No {lab} here"), vec![], about("your laboratory values")));
    };
    let mut list: Vec<&Record> = known.records.iter().filter(|r| r.group() == group).filter(inside).collect();
    list.sort_by_key(|r| std::cmp::Reverse(r.day));
    if group == "Visits" {
        // The question is mostly about the next one.
        if let Some(next) = list.iter().rev().find(|r| r.day.is_some_and(|d| d >= today)).filter(|_| when.is_none()) {
            let day = next.day.map(day).unwrap_or_default();
            return Some(plain(day, vec![name(next)], "the next visit".into()));
        }
    }
    if group == "Laboratory values" {
        // Only the latest of each name.
        let mut seen = Vec::new();
        list.retain(|r| {
            !seen.contains(&r.title) && {
                seen.push(r.title.clone());
                true
            }
        });
    }
    Some(counted(list.iter().map(|r| name(r)).collect(), one, many, about(&format!("your {many}"))))
}

fn counted(lines: Vec<String>, one: &str, many: &str, read: String) -> Answer {
    let value = match lines.len() {
        0 => format!("No {many} here"),
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    };
    plain(value, lines, read)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn record(title: &str, day: &str, what: What) -> Record {
        Record {
            id: title.to_lowercase() + day,
            title: title.into(),
            day: Some(d(day)),
            note: String::new(),
            emergency: false,
            what,
        }
    }

    fn told(question: &str) -> Option<Answer> {
        let today = d("2026-06-17");
        let days =
            |n: u64, f: &dyn Fn(u64) -> f64| -> Numbers { (0..n).map(|i| (today - Days::new(i), f(i))).collect() };
        let numbers = match wants(question, today).map(|w| w.0) {
            Some(Value::Of(Kind::Steps)) => days(40, &|_| 8000.0),
            Some(Value::Of(Kind::RestingHeart)) => days(40, &|i| if i == 5 { 60.0 } else { 50.0 }),
            Some(Value::Of(Kind::Weight)) => Numbers::from([(d("2026-06-01"), 72.5), (d("2026-06-15"), 71.5)]),
            Some(Value::Of(Kind::BloodPressure)) => days(4, &|_| 120.0),
            Some(Value::Eaten(1)) => days(20, &|_| 90.0),
            Some(Value::Sleep) => days(20, &|i| 7.0 + (i % 2) as f64),
            _ => Numbers::new(),
        };
        let lower = if question.contains("pressure") { days(4, &|_| 80.0) } else { Numbers::new() };
        let shot = |again: Option<&str>| What::Vaccination {
            dose: String::new(),
            product: String::new(),
            lot: String::new(),
            again: again.map(d),
        };
        let lab = |value| What::Lab { value, unit: "ug/l".into(), low: Some(30.0), high: None };
        let records = [
            record("Tetanus", "2016-09-01", shot(Some("2026-09-01"))),
            record("Ferritin", "2025-05-02", lab(28.0)),
            record("Ferritin", "2026-05-02", lab(41.0)),
            record("Birch pollen", "2020-01-01", What::Allergy { reaction: "Sneezing".into() }),
        ];
        let medicines: Vec<Medicine> = serde_json::from_value(serde_json::json!([
            { "id": "a", "name": "Iron", "dose": "1 tablet", "from": "2026-05-01" },
            { "id": "b", "name": "Old one", "dose": "", "from": "2025-05-01", "to": "2025-06-01" },
        ]))
        .unwrap();
        let text = |v: Value, x: f64, low: Option<f64>| match (v, low) {
            (_, Some(low)) => format!("{x:.0}/{low:.0}"),
            (Value::Sleep, _) => format!("{x:.1} h"),
            _ => format!("{x:.1}"),
        };
        let known = Known { numbers: &numbers, lower: &lower, records: &records, medicines: &medicines, text: &text };
        answer(question, &known, today)
    }

    fn value(question: &str) -> String {
        told(question).unwrap_or_else(|| panic!("{question}")).value
    }

    #[test]
    fn values_of_days_are_averaged_added_up_or_the_latest() {
        assert_eq!(value("What do I weigh?"), "71.5");
        assert_eq!(value("What is my blood pressure?"), "120/80");
        assert_eq!(value("How did I sleep last week?"), "7.6 h");
        // The 17th is the third day of the week.
        assert_eq!(value("How many steps did I walk this week?"), "24000.0");
        assert_eq!(value("What was my highest resting heart rate this month?"), "60.0");
        assert_eq!(value("What was my body fat last year?"), "No value in this time");
        assert!(told("What was my highest heart rate?").is_none());
        assert_eq!(value("How much weight did I lose this year?"), "1.0 less");
        assert!(!is_high(&words("What is my VO2max?")) && is_high(&words("What was my highest VO2 max?")));
        assert_eq!(told("How did I sleep last week?").unwrap().columns.len(), 7);
        assert_eq!(value("How did I sleep last night?"), "7.0 h");
        assert_eq!(value("How much protein did I eat yesterday?"), "90.0");
        assert_eq!(value("How much protein did I eat this week?"), "270.0");
        assert_eq!(
            told("How much iron did I eat?"),
            Some(plain(
                "Iron".into(),
                vec!["Iron, 1 tablet".into(), "Since 1 May 2026.".into()],
                "your medicines with this name".into()
            ))
        );
    }

    #[test]
    fn only_the_days_that_are_needed_are_asked_for() {
        let today = d("2026-06-17");
        assert_eq!(wants("How did I sleep this week?", today), Some((Value::Sleep, d("2026-06-08"))));
        assert_eq!(wants("What do I weigh?", today), Some((Value::Of(Kind::Weight), d("2026-03-19"))));
        assert_eq!(wants("How far did I run?", today), None);
    }

    #[test]
    fn records_are_found_by_kind_and_by_name() {
        assert_eq!(value("Which vaccinations are due?"), "Tetanus");
        assert_eq!(value("When was my last tetanus shot?"), "1 September 2016");
        assert_eq!(value("What am I allergic to?"), "1 allergy");
        let iron = told("What is my ferritin?").unwrap();
        assert_eq!(iron.value, "41 ug/l");
        assert_eq!(iron.lines.len(), 2);
        assert_eq!(value("What was my ferritin in May 2025?"), "28 ug/l");
        assert_eq!(value("How much magnesium did I have?"), "No magnesium here");
        assert_eq!(value("Which lab values do I have?"), "1 laboratory value");
        assert_eq!(value("Which medicines do I take?"), "1 medicine");
        assert_eq!(value("Which operations did I have?"), "No operations here");
    }

    #[test]
    fn training_is_left_to_the_other_answers() {
        for q in ["How far did I run this month?", "What was my heart rate on my last run?", "Hello"] {
            assert_eq!(told(q), None, "{q}");
        }
    }
}
