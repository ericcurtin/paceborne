// SPDX-License-Identifier: Apache-2.0
//! Questions about the own training in plain words, answered from the own activities. Fixed words are
//! looked for; the answer says how the question was read.

use crate::{
    best::{distances, Kind},
    fitness::curve,
    insight::{loads, shown, Insight},
    race::{predict, rough},
    totals::{sum, week_streak, Entry, Period},
};
use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use paceborne_core::{
    units::{clock, count, counted, duration, MILE},
    Sport, Units,
};

pub const EXAMPLES: [&str; 9] = [
    "How far did I run this month?",
    "What was my fastest 5 km this year?",
    "When was my longest ride?",
    "How often did I train last week?",
    "How fast could I run 10 km now?",
    "Am I getting faster?",
    "What was my average pace in the last 4 weeks?",
    "Which month did I climb the most?",
    "When did I last swim?",
];

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

const DAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    All,
    Run,
    Ride,
    Walk,
    Swim,
    Only(Sport),
}

impl Who {
    fn fits(self, sport: Sport) -> bool {
        match self {
            Who::All => true,
            Who::Run => sport.is_run(),
            Who::Ride => sport.is_ride(),
            Who::Walk => sport.is_walk(),
            Who::Swim => matches!(sport, Sport::PoolSwim | Sport::OpenSwim),
            Who::Only(s) => sport == s,
        }
    }

    fn name(self) -> String {
        match self {
            Who::All => "All sports".into(),
            Who::Run => "Running".into(),
            Who::Ride => "Cycling".into(),
            Who::Walk => "Walking and hiking".into(),
            Who::Swim => "Swimming".into(),
            Who::Only(s) => s.name().into(),
        }
    }

    /// The sport whose pace or speed stands for all of them.
    fn sport(self) -> Sport {
        match self {
            Who::All | Who::Run => Sport::Run,
            Who::Ride => Sport::Ride,
            Who::Walk => Sport::Walk,
            Who::Swim => Sport::PoolSwim,
            Who::Only(s) => s,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Distance,
    Time,
    Count,
    Ascent,
    Energy,
    Effort,
    Pace,
    Heart,
    Peak,
}

impl What {
    fn name(self) -> &'static str {
        match self {
            What::Distance => "distance",
            What::Time => "time",
            What::Count => "number of activities",
            What::Ascent => "height climbed",
            What::Energy => "energy",
            What::Effort => "effort",
            What::Pace => "average pace or speed",
            What::Heart => "average heart rate",
            What::Peak => "highest heart rate",
        }
    }

    /// Values that are not added up.
    fn is_level(self) -> bool {
        matches!(self, What::Pace | What::Heart | What::Peak)
    }

    fn most(self) -> String {
        match self {
            What::Peak => self.name().into(),
            What::Pace => "fastest pace or speed".into(),
            _ if self.is_level() => format!("highest {}", self.name()),
            _ => format!("most {}", self.name()),
        }
    }

    fn of(self, e: &[&Entry]) -> f64 {
        let t = sum(e.iter().copied());
        match self {
            What::Distance => t.meters,
            What::Time => t.moving_s,
            What::Count => f64::from(t.count),
            What::Ascent => t.ascent,
            What::Energy => t.kcal,
            What::Effort => t.effort,
            What::Pace => {
                let t = sum(e.iter().copied().filter(|e| e.meters > 0.0));
                if t.moving_s > 0.0 {
                    t.meters / t.moving_s
                } else {
                    0.0
                }
            }
            What::Heart => {
                let known = || e.iter().filter_map(|e| Some((e.heart?.0, e.moving_s)));
                known().map(|(v, s)| v * s).sum::<f64>() / known().map(|k| k.1).sum::<f64>().max(1.0)
            }
            What::Peak => e.iter().filter_map(|e| e.heart).map(|h| h.1).fold(0.0, f64::max),
        }
    }

    fn text(self, v: f64, who: Who, units: Units) -> String {
        match self {
            What::Distance => units.distance_named(v),
            What::Time => duration(v),
            What::Count if v == 1.0 => "Once".into(),
            What::Count => format!("{v:.0} times"),
            What::Ascent => units.height(v),
            What::Energy => format!("{} kcal", count(v.round() as i64)),
            What::Effort => format!("{v:.0}"),
            What::Heart | What::Peak => format!("{v:.0} bpm"),
            What::Pace => {
                let name = units.rate_name(who.sport());
                let gap = if name.starts_with('/') { "" } else { " " };
                format!("{}{gap}{name}", units.rate(who.sport(), Some(v)))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    /// All of it together.
    Sum,
    /// The average of a week.
    PerWeek,
    /// The activity with the most.
    Most,
    /// The week, month or year with the most.
    MostIn(Period),
    /// The least time over a distance.
    Fastest(f64),
    /// What a race of today would take.
    Could(f64),
    /// Weeks in a row: those of now, or the most ever.
    Streak(bool),
    /// The last one, of at least this length.
    Last(f64),
}

/// Days from the first to before the second, and what they are called.
#[derive(Clone, Debug, PartialEq)]
pub struct When {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub name: String,
    /// The days to compare with, and what they are called.
    pub before: Option<(NaiveDate, NaiveDate, &'static str)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The value, or a sentence when there is none.
    pub value: String,
    pub lines: Vec<String>,
    /// How the question was read.
    pub read: String,
    /// The activity that the answer is about.
    pub activity: Option<String>,
    /// The same time in days, weeks, months or years, for a chart.
    pub columns: Vec<Column>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Column {
    /// Empty where there is no room for a name.
    pub label: String,
    pub value: f64,
    pub text: String,
    pub strong: bool,
}

/// Values of days from `from` to before `to`, in steps that fit on a small screen.
/// `best` is the start of the step that the answer is about.
fn columns(
    list: &[&Entry],
    (from, to): (NaiveDate, NaiveDate),
    step: Option<Period>,
    best: Option<NaiveDate>,
    value: impl Fn(&[&Entry]) -> f64,
    text: impl Fn(f64) -> String,
) -> Vec<Column> {
    const MOST: usize = 14;
    let Some(first) = list.iter().map(|e| e.day).min() else { return Vec::new() };
    let from = if from == NaiveDate::MIN { first } else { from };
    let days = (to - from).num_days();
    let step = step.or(match days {
        ..=14 => None,
        15..=92 => Some(Period::Week),
        93..=400 => Some(Period::Month),
        _ => Some(Period::Year),
    });
    let next = |d: NaiveDate| step.map_or(d + Days::new(1), |s| s.next(d));
    let mut starts = vec![step.map_or(from, |s| s.start(from, Weekday::Mon))];
    while let Some(d) = starts.last().map(|d| next(*d)).filter(|d| *d < to) {
        starts.push(d);
    }
    // The latest ones, but never without the best.
    let at = best.and_then(|b| starts.iter().position(|d| *d == b));
    let skip = starts.len().saturating_sub(MOST).min(at.unwrap_or(usize::MAX));
    let starts: Vec<_> = starts.into_iter().skip(skip).take(MOST).collect();
    let (n, at) = (starts.len(), at.map(|i| i - skip));
    let apart = if n <= 7 { 1 } else { n.div_ceil(4) };
    let form = match step {
        None if n <= 7 => "%a",
        None | Some(Period::Week) => "%-d %b",
        Some(Period::Month) => "%b",
        Some(Period::Year) => "%Y",
    };
    let out: Vec<Column> = starts
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let part: Vec<&Entry> = list.iter().copied().filter(|e| e.day >= *d && e.day < next(*d)).collect();
            let named =
                at == Some(i) || (n - 1 - i) % apart == 0 && (apart == 1 || at.is_none_or(|a| a.abs_diff(i) > 1));
            let v = value(&part);
            Column {
                label: if named { d.format(form).to_string() } else { String::new() },
                value: v,
                text: text(v),
                strong: at == Some(i),
            }
        })
        .collect();
    // One column tells nothing that the value does not.
    if out.iter().filter(|c| c.value > 0.0).count() > 1 {
        out
    } else {
        Vec::new()
    }
}

pub fn words(text: &str) -> Vec<String> {
    let clean: String = text.to_lowercase().replace(['\'', '\u{2019}'], "").chars().fold(String::new(), |mut s, c| {
        // `5km` are two words, and `7.5` is one.
        let last = s.chars().last();
        if c.is_alphabetic() && last.is_some_and(|l| l.is_ascii_digit()) {
            s.push(' ');
        }
        let point = matches!(c, '.' | ',') && last.is_some_and(|l| l.is_ascii_digit());
        s.push(if c.is_alphanumeric() {
            c
        } else if point {
            '.'
        } else {
            ' '
        });
        s
    });
    clean.split_whitespace().map(|w| w.trim_matches('.').to_string()).filter(|w| !w.is_empty()).collect()
}

fn who(w: &[String]) -> Who {
    let text = format!(" {} ", w.join(" "));
    let named = Sport::ALL
        .iter()
        .filter(|s| !matches!(s, Sport::Run | Sport::Ride | Sport::Walk | Sport::Core | Sport::Other | Sport::Row))
        .filter(|s| text.contains(&format!(" {} ", s.name().to_lowercase().replace('-', " "))))
        .max_by_key(|s| s.name().len());
    if let Some(s) = named {
        return Who::Only(*s);
    }
    let any = |list: &[&str]| w.iter().any(|w| list.contains(&w.as_str()));
    if any(&["run", "runs", "ran", "running", "jog", "jogs", "jogging", "marathon"]) {
        Who::Run
    } else if any(&[
        "ride", "rides", "rode", "ridden", "riding", "cycle", "cycled", "cycling", "bike", "biked", "biking",
    ]) {
        Who::Ride
    } else if any(&["hike", "hikes", "hiked", "hiking"]) {
        Who::Only(Sport::Hike)
    } else if any(&["walk", "walks", "walked", "walking"]) {
        Who::Walk
    } else if any(&["swim", "swims", "swam", "swum", "swimming"]) {
        Who::Swim
    } else if any(&["gym", "strength", "weights", "lift", "lifted"]) {
        Who::Only(Sport::Strength)
    } else if any(&["row", "rowed", "rows"]) {
        Who::Only(Sport::Row)
    } else {
        Who::All
    }
}

pub fn names_sport(w: &[String]) -> bool {
    who(w) != Who::All
}

/// `5 km`, `10 k`, `3 miles`, `half marathon`.
fn distance(w: &[String]) -> Option<f64> {
    if let Some(i) = w.iter().position(|w| w == "marathon") {
        return Some(if i > 0 && w[i - 1] == "half" { 21_097.5 } else { 42_195.0 });
    }
    let pair = w.windows(2).find_map(|p| {
        let unit = match p[1].as_str() {
            "k" | "km" | "kms" | "kilometre" | "kilometres" | "kilometer" | "kilometers" => 1000.0,
            "m" | "metres" | "meters" => 1.0,
            "mile" | "miles" | "mi" => MILE,
            _ => return None,
        };
        let n = match p[0].as_str() {
            "half" => 0.5,
            "one" => 1.0,
            "five" => 5.0,
            "ten" => 10.0,
            n => n.parse::<f64>().ok()?,
        };
        Some(n * unit).filter(|m| (100.0..=1_000_000.0).contains(m))
    });
    pair.or_else(|| w.iter().any(|w| w == "mile").then_some(MILE))
}

fn day(year: i32, month: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(year, month, 1)
}

/// The time that the question is about, or none.
pub fn when(w: &[String], today: NaiveDate) -> Option<When> {
    let has = |a: &str, b: &str| w.windows(2).any(|p| p[0] == a && p[1] == b);
    let any = |list: &[&str]| w.iter().any(|w| list.contains(&w.as_str()));
    let end = today + Days::new(1);
    let some = |from, to, name: &str, before| Some(When { from, to, name: name.into(), before });
    if any(&["today"]) {
        return some(today, end, "today", None);
    }
    if has("before", "yesterday") {
        return some(today - Days::new(2), today - Days::new(1), "the day before yesterday", None);
    }
    if any(&["yesterday"]) {
        return some(today - Days::new(1), today, "yesterday", None);
    }
    // `on Saturday` is the latest one, and `last Saturday` never today.
    if let Some(i) = w.iter().position(|w| DAYS.contains(&w.as_str())) {
        let wanted = DAYS.iter().position(|d| *d == w[i]).unwrap_or(0) as u64;
        let back = (u64::from(today.weekday().num_days_from_monday()) + 7 - wanted) % 7;
        let back = if back == 0 && i > 0 && w[i - 1] == "last" { 7 } else { back };
        let day = today - Days::new(back);
        return some(day, day + Days::new(1), &day.format("%A, %-d %B").to_string(), None);
    }
    // `last 4 weeks`, `past ten days`, and `the last weeks` without a number
    let span = w.iter().position(|w| matches!(w.as_str(), "last" | "past" | "previous")).and_then(|i| {
        let rest = &w[i + 1..];
        if let Some(n) = rest.first()?.parse::<u32>().ok().filter(|n| (1..=1000).contains(n)) {
            return Some((n, rest.get(1)?));
        }
        let unit = rest.iter().find(|w| !matches!(w.as_str(), "few" | "couple" | "of" | "several"))?;
        let n = match unit.as_str() {
            "days" => 7,
            "weeks" => 4,
            "months" | "years" => 3,
            _ => return None,
        };
        Some((n, unit))
    });
    if let Some((n, unit)) = span {
        let from = match unit.trim_end_matches('s') {
            "day" => Some(end - Days::new(n.into())),
            "week" => Some(end - Days::new(u64::from(n) * 7)),
            "month" => Some(end - Months::new(n)),
            "year" => Some(end - Months::new(n * 12)),
            _ => None,
        };
        if let Some(from) = from {
            let days = (end - from).num_days() as u64;
            let name = format!("the last {n} {unit}");
            return Some(When {
                from,
                to: end,
                name,
                before: Some((from - Days::new(days), from, "The same time before")),
            });
        }
    }
    // `more than last week` is about this week. A year needs some weeks before it can be compared.
    let than =
        w.windows(3).find(|t| matches!(t[0].as_str(), "than" | "as") && matches!(t[1].as_str(), "last" | "previous"));
    if let Some(word) = than.map(|t| t[2].as_str()).filter(|t| matches!(*t, "week" | "month" | "year")) {
        let young = word == "year" && today.ordinal() < 60;
        let instead = if young { vec!["last", "12", "months"] } else { vec!["this", word] };
        return when(&instead.into_iter().map(String::from).collect::<Vec<_>>(), today);
    }
    let periods = [("week", Period::Week, 7), ("month", Period::Month, 31), ("year", Period::Year, 366)];
    for (word, period, _) in periods {
        let start = period.start(today, Weekday::Mon);
        let one_before = |s: NaiveDate| period.start(s - Days::new(1), Weekday::Mon);
        if has("this", word) {
            let last = one_before(start);
            // The same part of the one before is fair to compare with.
            let to = (last + (end - start)).min(start);
            let name = ["Last week by the same day", "Last month by the same day", "Last year by the same day"];
            let name = name[periods.iter().position(|p| p.0 == word).unwrap_or(0)];
            return some(start, end, &format!("this {word}"), Some((last, to, name)));
        }
        if has("last", word) || has("previous", word) {
            let last = one_before(start);
            let name = ["The week before", "The month before", "The year before"];
            let name = name[periods.iter().position(|p| p.0 == word).unwrap_or(0)];
            return some(last, start, &format!("last {word}"), Some((one_before(last), last, name)));
        }
    }
    let year =
        w.iter().filter(|w| w.len() == 4).find_map(|w| w.parse::<i32>().ok().filter(|y| (1970..=2100).contains(y)));
    let month = w.iter().enumerate().find_map(|(i, word)| {
        let m = MONTHS.iter().position(|m| m == word)? as u32 + 1;
        // May and march are words of their own.
        let sure = !matches!(m, 3 | 5)
            || year.is_some()
            || i > 0 && matches!(w[i - 1].as_str(), "in" | "of" | "since" | "last");
        sure.then_some(m)
    });
    let (from, period, name) = match (year, month) {
        (year, Some(m)) => {
            let y = year.unwrap_or(if m > today.month() { today.year() - 1 } else { today.year() });
            let from = day(y, m)?;
            (from, Period::Month, from.format("%B %Y").to_string())
        }
        (Some(y), None) => (day(y, 1)?, Period::Year, y.to_string()),
        (None, None) => return None,
    };
    if any(&["since"]) {
        return some(from, end, &format!("since {name}"), None);
    }
    let last = from - Months::new(12);
    some(from, period.next(from), &name, Some((last, period.next(last), "A year earlier")))
}

fn what(w: &[String]) -> Option<What> {
    let any = |list: &[&str]| w.iter().any(|w| list.contains(&w.as_str()));
    let has = |a: &str, b: &str| w.windows(2).any(|p| p[0] == a && p[1] == b);
    Some(if any(&["heart", "hr", "bpm", "pulse"]) {
        if any(&["highest", "maximum", "max", "peak", "top"]) && !any(&["average", "mean"]) {
            What::Peak
        } else {
            What::Heart
        }
    } else if any(&["pace", "speed", "fast", "faster", "fastest", "quickest"]) {
        What::Pace
    } else if any(&["calories", "calorie", "energy", "kcal", "burn", "burned", "burnt"]) {
        What::Energy
    } else if any(&["climb", "climbed", "climbing", "ascent", "elevation", "hilliest", "uphill", "height"]) {
        What::Ascent
    } else if any(&["effort", "load", "hardest", "hard", "strain"]) {
        What::Effort
    } else if has("how", "often")
        || any(&["times", "activities", "workouts", "sessions"])
        || (has("how", "many") && any(&["runs", "rides", "walks", "swims", "hikes"]))
    {
        What::Count
    } else if any(&["time", "hours", "minutes"])
        || (has("how", "long") && !any(&["distance"]))
        || (any(&["much"]) && any(&["train", "trained", "training", "exercise", "exercised"]) && !names_sport(w))
    {
        What::Time
    } else if any(&["far", "distance", "km", "kilometres", "kilometers", "miles", "longest", "furthest", "farthest"])
        || (any(&["much"]) && names_sport(w))
    {
        What::Distance
    } else {
        return None;
    })
}

fn how(w: &[String]) -> How {
    let any = |list: &[&str]| w.iter().any(|w| list.contains(&w.as_str()));
    let has = |a: &str, b: &str| w.windows(2).any(|p| p[0] == a && p[1] == b);
    let most = any(&[
        "most", "best", "biggest", "highest", "hardest", "longest", "furthest", "farthest", "hilliest", "record",
        "fastest", "quickest",
    ]);
    if any(&["streak", "streaks"]) {
        return How::Streak(most);
    }
    if let Some(m) = distance(w) {
        if any(&["could", "can", "would", "will", "predict", "predicted"]) {
            return How::Could(m);
        }
        if any(&["fastest", "best", "record", "quickest", "pb", "pr"]) {
            return How::Fastest(m);
        }
    }
    if has("did", "i") && has("i", "last") || has("last", "time") || has("my", "last") {
        // Nobody runs to the metre.
        return How::Last(distance(w).unwrap_or(0.0) * 0.97);
    }
    for (word, period) in [("week", Period::Week), ("month", Period::Month), ("year", Period::Year)] {
        let asked = has("which", word)
            || has("what", word)
            || has("best", word)
            || has("biggest", word)
            || has("a", word) && most;
        if asked {
            return How::MostIn(period);
        }
        if period == Period::Week && (has("a", word) || has("per", word) || has("each", word) || any(&["weekly"])) {
            return How::PerWeek;
        }
    }
    if most {
        How::Most
    } else {
        How::Sum
    }
}

fn date(d: NaiveDate) -> String {
    d.format("%A, %-d %B %Y").to_string()
}

fn capital(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// None when the question holds nothing that is known.
/// "Am I getting fitter?": not "how much faster", which asks for a number.
fn is_progress(w: &[String]) -> bool {
    let any = |list: &[&str]| w.iter().any(|w| list.contains(&w.as_str()));
    let compared = any(&["faster", "quicker", "slower"]) || names_sport(w) && any(&["better", "worse"]);
    any(&["fitter", "progress", "improve", "improved", "improving", "improvement"])
        || compared && any(&["getting", "become", "becoming", "got"])
}

/// One heading from what speed and fitness say. More training alone makes nobody fitter.
fn verdict(found: &[&'static str], fitter: bool) -> &'static str {
    match found {
        ["As fast as before", "Fitter than before"] if fitter => "More training, about the same speed",
        ["Slower than before", "Fitter than before"] if fitter => "More training, but not faster yet",
        ["Faster than before", "Less fit than before"] if fitter => "Less training, but faster",
        [.., last] if fitter => last,
        [first, ..] => first,
        [] => "Not known yet",
    }
}

/// Three months ago and now: the likely time over 5 km, and the fitness from all training.
fn progress(all: &[Insight], today: NaiveDate, fitter: bool) -> Answer {
    let then = today - Days::new(91);
    let mut lines = Vec::new();
    let mut found = Vec::new();
    let of = |day: NaiveDate| {
        let known: Vec<_> = shown(all).into_iter().filter(|s| s.day <= day).collect();
        predict(&known, 5000.0, day).map(|p| p.likely)
    };
    if let (Some(old), Some(new)) = (of(then), of(today)) {
        lines.push(format!("Likely time over 5 km: {} now, {} then. Both are estimates.", rough(new), rough(old)));
        let share = old / new - 1.0;
        // Less than this lies within the doubt of the estimate.
        found.push(match () {
            () if share > 0.015 => "Faster than before",
            () if share < -0.015 => "Slower than before",
            () => "As fast as before",
        });
    }
    let days = curve(&loads(all), &Default::default(), then, today, today);
    if let (Some(old), Some(new)) = (days.first().filter(|d| !d.settling && d.fitness >= 1.0), days.last()) {
        lines.push(format!("Fitness from all your training: {:.0} now, {:.0} then.", new.fitness, old.fitness));
        let share = new.fitness / old.fitness - 1.0;
        found.push(match () {
            () if share > 0.05 => "Fitter than before",
            () if share < -0.05 => "Less fit than before",
            () => "As fit as before",
        });
    }
    if found.is_empty() {
        lines.push("It takes about five months of training with heart rate, or runs at a good effort.".into());
    }
    Answer {
        value: verdict(&found, fitter).into(),
        lines,
        read: "Progress, now and three months ago".into(),
        activity: None,
        columns: vec![],
    }
}

pub fn answer(question: &str, all: &[Insight], today: NaiveDate, units: Units) -> Option<Answer> {
    let w = words(question);
    if is_progress(&w) {
        return Some(progress(all, today, w.iter().any(|w| w == "fitter")));
    }
    let (mut who, how, when) = (who(&w), how(&w), when(&w, today));
    let ask = what(&w);
    if ask.is_none() && matches!(how, How::Sum | How::PerWeek | How::Most | How::MostIn(_)) && who == Who::All {
        return None;
    }
    let ask = ask.unwrap_or(if matches!(how, How::Sum) && when.is_none() { What::Count } else { What::Distance });
    if matches!((how, who), (How::Fastest(_) | How::Could(_), Who::All)) || (ask == What::Pace && who == Who::All) {
        who = Who::Run;
    }
    let ever = NaiveDate::MIN;
    // A sum of a whole life says little; an average needs weeks that are alike.
    let when = when.unwrap_or_else(|| match how {
        How::PerWeek => When {
            from: today - Days::new(83),
            to: today + Days::new(1),
            name: "the last 12 weeks".into(),
            before: None,
        },
        How::Sum if ask.is_level() => When {
            from: today - Days::new(27),
            to: today + Days::new(1),
            name: "the last 4 weeks".into(),
            before: None,
        },
        _ => When { from: ever, to: today + Days::new(1), name: "all your activities".into(), before: None },
    });
    let inside = |from: NaiveDate, to: NaiveDate| -> Vec<&Entry> {
        all.iter().map(|i| &i.entry).filter(|e| who.fits(e.sport) && e.day >= from && e.day < to).collect()
    };
    let list = inside(when.from, when.to);
    let read = |what: &str| format!("{}, {what}, {}", who.name(), when.name);
    let none = |what: &str| Answer {
        value: if when.name == "today" || when.name.starts_with("this ") { "Nothing yet" } else { "Nothing found" }
            .into(),
        lines: vec![],
        read: read(what),
        activity: None,
        columns: vec![],
    };
    let drawn = |step, best| {
        // These differ too little for columns.
        if ask.is_level() {
            return Vec::new();
        }
        let to = when.to.min(today + Days::new(1));
        columns(&list, (when.from, to), step, best, |e| ask.of(e), |v| ask.text(v, who, units))
    };
    let about = |e: &Entry| {
        let mut parts = vec![date(e.day)];
        if e.meters > 0.0 {
            parts.push(units.distance_named(e.meters));
        }
        parts.push(duration(e.moving_s));
        format!("{}: {}", e.sport.name(), parts.join(", "))
    };
    Some(match how {
        How::Fastest(m) => {
            let sport = who.sport();
            let near = distances(sport).iter().find(|(d, _)| (d / m - 1.0).abs() < 0.01);
            let Some((d, name)) = near else {
                let names: Vec<_> = distances(sport).iter().map(|d| d.1).collect();
                return Some(Answer {
                    value: "Not kept for this distance".into(),
                    lines: vec![format!("There are best times for {}.", names.join(", "))],
                    read: read("best time"),
                    activity: None,
                    columns: vec![],
                });
            };
            let kind = Kind::time_over(sport, d.round() as u32);
            let marks =
                all.iter().flat_map(|i| &i.marks).filter(|k| k.kind == kind && k.day >= when.from && k.day < when.to);
            let mut marks: Vec<_> = marks.collect();
            marks.sort_by(|a, b| a.value.total_cmp(&b.value));
            let asked = format!("best time over {name}");
            let Some(best) = marks.first() else { return Some(none(&asked)) };
            let mut lines = vec![format!("{}, {}", date(best.day), What::Pace.text(d / best.value, who, units))];
            if let Some(next) = marks.get(1) {
                lines.push(format!("The next best was {}, {}.", clock(next.value), date(next.day)));
            }
            Answer {
                value: clock(best.value),
                lines,
                read: read(&asked),
                activity: Some(best.activity.clone()),
                columns: vec![],
            }
        }
        How::Could(m) => {
            let asked = format!("Running, likely time over {} now", units.distance_named(m).replace(".00 ", " "));
            let told = |value: String, lines| Answer { value, lines, read: asked, activity: None, columns: vec![] };
            if who.sport() != Sport::Run {
                return Some(told(
                    "Only for running".into(),
                    vec!["For other sports there is no such estimate.".into()],
                ));
            }
            match predict(&shown(all), m, today) {
                None => told(
                    "Not known yet".into(),
                    vec!["It takes a run of at least 1.5 km at a good effort in the last three months.".into()],
                ),
                Some(p) => told(
                    rough(p.likely),
                    vec![
                        format!("An estimate, between {} and {}.", rough(p.fast), rough(p.slow)),
                        format!(
                            "From {} in {}, {}.",
                            units.distance_named(p.from.meters),
                            clock(p.from.seconds),
                            date(p.from.day)
                        ),
                    ],
                ),
            }
        }
        How::Last(least) => {
            let over = if least > 0.0 {
                format!(" over {}", units.distance_named(least / 0.97).replace(".00 ", " "))
            } else {
                String::new()
            };
            let asked = format!("{}, the last time{over}", who.name());
            let far = inside(ever, today + Days::new(1)).into_iter().filter(|e| e.meters >= least);
            match far.max_by_key(|e| e.day) {
                None => Answer { read: asked, ..none("") },
                Some(e) => Answer {
                    value: match (today - e.day).num_days() {
                        0 => "Today".into(),
                        1 => "Yesterday".into(),
                        n => format!("{n} days ago"),
                    },
                    lines: vec![about(e)],
                    read: asked,
                    activity: Some(e.id.clone()),
                    columns: vec![],
                },
            }
        }
        How::Streak(longest) => {
            let mine: Vec<Entry> = inside(ever, today + Days::new(1)).into_iter().cloned().collect();
            let streak = week_streak(&mine, Weekday::Mon, today);
            let weeks = |n: u32| format!("{n} {}", if n == 1 { "week" } else { "weeks" });
            let (value, line) = if longest {
                (streak.longest, format!("In a row now: {}.", weeks(streak.now)))
            } else {
                (streak.now, format!("The most so far: {}.", weeks(streak.longest)))
            };
            let mut lines = vec![line];
            if streak.open && streak.now > 0 {
                lines.push("This week still needs an activity.".into());
            }
            Answer {
                value: weeks(value),
                lines,
                read: format!("{}, weeks in a row with an activity", who.name()),
                activity: None,
                columns: vec![],
            }
        }
        How::Most => {
            let asked = format!("the {} in one activity", ask.most());
            let ask = if ask == What::Count { What::Distance } else { ask };
            // A dash to the bus is not the fastest run.
            let useful = |e: &&&Entry| ask.of(&[**e]) > 0.0 && (ask != What::Pace || e.meters >= 1000.0);
            match list.iter().filter(useful).max_by(|a, b| ask.of(&[**a]).total_cmp(&ask.of(&[**b]))) {
                None => none(&asked),
                Some(e) => Answer {
                    value: ask.text(ask.of(&[*e]), who, units),
                    lines: vec![about(e)],
                    read: read(&asked),
                    activity: Some(e.id.clone()),
                    columns: vec![],
                },
            }
        }
        How::MostIn(period) => {
            let word = match period {
                Period::Week => "week",
                Period::Month => "month",
                Period::Year => "year",
            };
            let asked = format!("the {word} with the {}", ask.most());
            let mut by: std::collections::BTreeMap<NaiveDate, Vec<&Entry>> = Default::default();
            for e in &list {
                by.entry(period.start(e.day, Weekday::Mon)).or_default().push(e);
            }
            let mut by: Vec<_> = by.into_iter().map(|(d, l)| (d, ask.of(&l))).filter(|(_, v)| *v > 0.0).collect();
            by.sort_by(|a, b| b.1.total_cmp(&a.1));
            let name = |d: NaiveDate| match period {
                Period::Week => format!("the week from {}", d.format("%-d %B %Y")),
                Period::Month => d.format("%B %Y").to_string(),
                Period::Year => d.format("%Y").to_string(),
            };
            let Some(best) = by.first() else { return Some(none(&asked)) };
            let next = by.get(1).map(|n| format!("Then {} with {}.", name(n.0), ask.text(n.1, who, units)));
            Answer {
                value: capital(&name(best.0)),
                lines: [Some(ask.text(best.1, who, units)), next].into_iter().flatten().collect(),
                read: read(&asked),
                activity: None,
                columns: drawn(Some(period), Some(best.0)),
            }
        }
        How::PerWeek => {
            let first = list.iter().map(|e| e.day).min();
            let asked = format!("{} in an average week", ask.name());
            let Some(first) = first else { return Some(none(&asked)) };
            let weeks = ((when.to.min(today + Days::new(1)) - when.from.max(first)).num_days() as f64 / 7.0).max(1.0);
            let v = ask.of(&list);
            let value = if ask == What::Count {
                format!("{:.1} times", v / weeks)
            } else if ask.is_level() {
                ask.text(v, who, units)
            } else {
                ask.text(v / weeks, who, units)
            };
            Answer {
                value,
                lines: vec![format!(
                    "{} in {}.",
                    counted(list.len(), "activity", "activities"),
                    counted(weeks.round() as usize, "week", "weeks")
                )],
                read: read(&asked),
                activity: None,
                columns: drawn(None, None),
            }
        }
        How::Sum => {
            let v = ask.of(&list);
            let mut lines = Vec::new();
            if ask != What::Count && !list.is_empty() {
                let t = sum(list.iter().copied());
                let times = if t.count == 1 { "1 activity".into() } else { format!("{} activities", t.count) };
                lines.push(format!("{times} on {} {}.", t.days, if t.days == 1 { "day" } else { "days" }));
            }
            if let Some((from, to, name)) = when.before {
                let old = ask.of(&inside(from, to));
                if old > 0.0 {
                    lines.push(format!("{name}: {}.", ask.text(old, who, units).to_lowercase()));
                }
            }
            if list.is_empty() || v <= 0.0 {
                return Some(Answer { lines, ..none(ask.name()) });
            }
            Answer {
                value: ask.text(v, who, units),
                lines,
                read: read(ask.name()),
                activity: None,
                columns: drawn(None, None),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::best::Mark;

    fn d(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn one(id: &str, day: &str, sport: Sport, km: f64, minutes: f64, five: Option<f64>) -> Insight {
        let (day, id) = (d(day), id.to_string());
        let mark = |value| Mark { kind: Kind::RunTime(5000), value, activity: id.clone(), day };
        let entry = Entry {
            id: id.clone(),
            day,
            sport,
            meters: km * 1000.0,
            moving_s: minutes * 60.0,
            ascent: km * 10.0,
            heart: Some((120.0 + km, 150.0 + km)),
            ..Entry::default()
        };
        Insight { id: id.clone(), entry, marks: five.map(mark).into_iter().collect(), ..Insight::default() }
    }

    fn data() -> Vec<Insight> {
        vec![
            one("a", "2025-05-04", Sport::Run, 12.0, 60.0, Some(1500.0)),
            one("b", "2026-05-28", Sport::Run, 8.0, 40.0, Some(1450.0)),
            one("c", "2026-06-09", Sport::Ride, 60.0, 130.0, None),
            one("d", "2026-06-10", Sport::Run, 5.0, 25.0, Some(1490.0)),
            one("e", "2026-06-15", Sport::TrailRun, 10.0, 60.0, None),
            one("f", "2026-06-02", Sport::PoolSwim, 1.0, 30.0, None),
        ]
    }

    fn ask(q: &str) -> Answer {
        answer(q, &data(), d("2026-06-17"), Units::Metric).unwrap_or_else(|| panic!("{q}"))
    }

    #[test]
    fn adds_up() {
        assert_eq!(ask("How far did I run this month?").value, "15.00 km");
        assert_eq!(ask("how far did i run last week").value, "5.00 km");
        assert_eq!(ask("How far did I run in May?").value, "8.00 km");
        assert_eq!(ask("How far did I run in 2025?").value, "12.00 km");
        assert_eq!(ask("distance since june").value, "76.00 km");
        assert_eq!(ask("How often did I train in the last 10 days?").value, "3 times");
        assert_eq!(ask("How often did I train last week?").read, "All sports, number of activities, last week");
        assert_eq!(ask("What was my average pace in the last 4 weeks?").value, "5:26/km");
        assert_eq!(ask("average heart rate of my runs in June").value, "129 bpm");
        assert_eq!(ask("What was my highest heart rate on a run?").value, "162 bpm");
        assert_eq!(ask("When did I last run 8 km?").activity.as_deref(), Some("e"));
        assert_eq!(ask("What was my fastest run?").value, "5:00/km");
        assert_eq!(ask("What was my fastest ride?").activity.as_deref(), Some("c"));
        assert_eq!(ask("What is my longest streak?").value, "4 weeks");
        assert_eq!(ask("When did I last run 12 km?").read, "Running, the last time over 12 km");
        let of = |q: &str| when(&words(q), d("2026-06-17")).map(|w| w.name);
        assert_eq!(of("How far did I run in the last weeks?").as_deref(), Some("the last 4 weeks"));
        assert_eq!(of("How far did I run in the last few months?").as_deref(), Some("the last 3 months"));
        assert_eq!(of("How far did I run last week?").as_deref(), Some("last week"));
        assert_eq!(ask("How far did I run this month?").lines, ["2 activities on 2 days."]);
        assert_eq!(ask("How long did I ride today?").value, "Nothing yet");
    }

    #[test]
    fn finds_the_best() {
        let a = ask("What was my fastest 5km?");
        assert_eq!((a.value.as_str(), a.activity.as_deref()), ("24:10", Some("b")));
        assert_eq!(ask("fastest 5 k this month").value, "24:50");
        assert_eq!(ask("Best marathon").value, "Nothing found");
        assert_eq!(ask("fastest 7 km run").value, "Not kept for this distance");
        assert_eq!(ask("When was my longest ride?").activity.as_deref(), Some("c"));
        assert_eq!(ask("longest run this year").value, "10.00 km");
        assert_eq!(ask("Which month did I run the most?").value, "June 2026");
        assert_eq!(ask("Which month did I climb the most?").value, "June 2026");
        assert_eq!(ask("What is the most I ran in a week?").value, "The week from 28 April 2025");
    }

    #[test]
    fn looks_back_and_ahead() {
        assert_eq!(ask("How far did I run last Sunday?").read, "Running, distance, Sunday, 14 June");
        assert_eq!(ask("How much did I train last week?").read, "All sports, time, last week");
        let a = ask("When did I last swim?");
        assert_eq!((a.value.as_str(), a.activity.as_deref()), ("15 days ago", Some("f")));
        assert_eq!(ask("When was my last trail run").activity.as_deref(), Some("e"));
        assert!(ask("How fast could I run 10 km now?").lines[0].starts_with("An estimate"));
        let a = ask("Did I run more than last week?");
        assert_eq!(a.read, "Running, distance, this week");
        assert!(a.lines.iter().any(|l| l.starts_with("Last week by the same day: ")), "{:?}", a.lines);
        assert_eq!(ask("Did I run as far as last year?").read, "Running, distance, this year");
        assert_eq!(ask("How far do I run per week?").read, "Running, distance in an average week, the last 12 weeks");
    }

    #[test]
    fn compares_with_three_months_ago() {
        let mut all = vec![
            one("a", "2026-01-20", Sport::Run, 5.0, 26.0, None),
            one("b", "2026-06-01", Sport::Run, 5.0, 25.0, None),
        ];
        for (i, seconds) in all.iter_mut().zip([1560.0, 1500.0]) {
            i.marks =
                vec![Mark { kind: Kind::RunTime(5000), value: seconds, activity: i.id.clone(), day: i.entry.day }];
        }
        let told = |all: &[Insight], q: &str| answer(q, all, d("2026-06-17"), Units::Metric).unwrap();
        let a = told(&all, "Am I getting fitter?");
        assert_eq!(a.value, "Faster than before");
        assert_eq!(a.lines, ["Likely time over 5 km: 25:00 now, 26:00 then. Both are estimates."]);
        all.swap(0, 1);
        all[1].marks[0].value = 1400.0;
        assert_eq!(told(&all, "is my running improving").value, "Slower than before");
        assert_eq!(told(&all[..1], "Am I getting faster?").value, "Not known yet");
        let both = ["As fast as before", "Fitter than before"];
        assert_eq!(verdict(&both, true), "More training, about the same speed");
        assert_eq!((verdict(&both, false), verdict(&both[1..], true)), (both[0], both[1]));
    }

    #[test]
    fn answers_come_with_columns() {
        let labels = |q: &str| ask(q).columns.iter().map(|c| (c.label.clone(), c.value)).collect::<Vec<_>>();
        let named = |l: &[(&str, f64)]| l.iter().map(|(n, v)| (n.to_string(), *v)).collect::<Vec<_>>();
        assert_eq!(
            labels("How far did I run this month?"),
            named(&[("1 Jun", 0.0), ("8 Jun", 5000.0), ("15 Jun", 10_000.0)])
        );
        assert_eq!(labels("How far did I go last week?").len(), 7);
        assert_eq!(labels("How far did I run?"), named(&[("2025", 12_000.0), ("2026", 23_000.0)]));
        let most = ask("Which month did I run the most?").columns;
        assert_eq!(most.len(), 14);
        let best: Vec<_> = most.iter().filter(|c| c.strong).collect();
        assert_eq!((best.len(), best[0].label.as_str(), best[0].text.as_str()), (1, "Jun", "15.00 km"));
        assert_eq!(most[0].label, "");
        // A best that stands alone among its neighbours has no chart.
        assert!(ask("What is the most I ran in a week?").columns.is_empty());
        // One column or a pace has no chart.
        assert!(ask("How far did I run in May?").columns.is_empty());
        assert!(ask("What was my average pace in the last 4 weeks?").columns.is_empty());
    }

    #[test]
    fn every_example_is_understood_and_the_rest_is_not() {
        for q in EXAMPLES {
            assert!(answer(q, &data(), d("2026-06-17"), Units::Metric).is_some(), "{q}");
            answer(q, &[], d("2026-06-17"), Units::Imperial).unwrap();
        }
        for q in [
            "",
            "What is the weather?",
            "How much ferritin did I have?",
            "???",
            "Should I see a doctor",
            "\u{e9}\u{4e2d}",
        ] {
            assert_eq!(answer(q, &data(), d("2026-06-17"), Units::Metric), None, "{q}");
        }
    }
}
