// SPDX-License-Identifier: Apache-2.0
//! An activity in a few sentences, written by fixed rules from its own numbers and from the history.

use crate::{
    best::{Kind, Records},
    effort::Method,
    insight::{matched, Insight},
};
use chrono::NaiveDate;
use paceborne_core::{
    splits::splits,
    sport::Sport,
    track::Point,
    units::{clock, Units},
};
use paceborne_words::say;

fn group(sport: Sport) -> Option<&'static str> {
    match sport {
        Sport::Wheelchair => Some("wheelchair outing"),
        s if s.is_run() => Some("run"),
        s if s.is_ride() => Some("ride"),
        s if s.is_walk() => Some("walk"),
        _ => None,
    }
}

/// Easy, steady or hard by the time in the five heart-rate zones. Twenty minutes in the upper two make
/// it hard, however long the easy parts around them are.
fn feel(zones: &[f64]) -> Option<&'static str> {
    let all: f64 = zones.iter().sum();
    if zones.len() != 5 || all < 300.0 {
        return None;
    }
    let (easy, hard) = (zones[0] + zones[1], zones[3] + zones[4]);
    Some(match () {
        () if hard >= all * 0.4 || hard >= 1200.0 => "hard",
        () if easy >= all * 0.7 => "easy",
        () => "steady",
    })
}

/// Each kind of outing with its effort as one text, for languages whose words change with each other.
fn named(feel: &str, name: &str) -> &'static str {
    match (feel, name) {
        ("easy", "run") => "An easy run",
        ("easy", "ride") => "An easy ride",
        ("easy", "walk") => "An easy walk",
        ("easy", _) => "An easy wheelchair outing",
        ("steady", "run") => "A steady run",
        ("steady", "ride") => "A steady ride",
        ("steady", "walk") => "A steady walk",
        ("steady", _) => "A steady wheelchair outing",
        (_, "run") => "A hard run",
        (_, "ride") => "A hard ride",
        (_, "walk") => "A hard walk",
        _ => "A hard wheelchair outing",
    }
}

/// How much quicker the second half was, as a share. Not for hills, where halves say nothing.
fn halves(points: &[Point], ascent: f64) -> Option<f64> {
    let meters = points.last()?.dist - points.first()?.dist;
    if meters < 3000.0 || ascent > meters * 0.01 {
        return None;
    }
    let parts = splits(points, meters / 2.0);
    Some(parts.get(1)?.speed()? / parts.first()?.speed()? - 1.0)
}

/// What kind of outing it was, how it was paced, and how it compares with the four weeks before.
/// `fast` names the fast parts of an interval session, such as "6 × 400 m".
pub fn summary(this: &Insight, all: &[Insight], points: &[Point], units: Units, fast: Option<&str>) -> Vec<String> {
    let e = &this.entry;
    let Some(name) = group(e.sport) else { return Vec::new() };
    if e.meters < 100.0 || e.moving_s < 60.0 {
        return Vec::new();
    }
    let way = |m: f64| format!("{} {}", units.distance(m), units.long_name());
    let feel = feel(&this.heart_zones);
    let kind = match (this.race, feel) {
        (true, _) => say!("A race: a {name}"),
        _ if fast.is_some() => say!("A {name} with {}, in all", fast.unwrap_or_default()),
        (_, Some(feel)) => named(feel, name).into(),
        _ => say!("A {name}"),
    };
    let rate = units.rate(e.sport, Some(e.meters / e.moving_s));
    let mut out = vec![say!(
        "{kind}{} {} in {}, at {rate}\u{a0}{}.",
        if fast.is_some() && !this.race { "" } else { " of" },
        way(e.meters),
        clock(e.moving_s),
        units.rate_name(e.sport)
    )];
    if let Some(more) = halves(points, e.ascent).filter(|_| fast.is_none()) {
        let percent = (more.abs() * 100.0).round();
        out.push(match () {
            () if percent < 2.0 => "Both halves were about equally fast.".into(),
            () if more > 0.0 => say!("The second half was {percent:.0}\u{a0}% faster than the first."),
            () => say!("The second half was {percent:.0}\u{a0}% slower than the first."),
        });
    }
    let before: Vec<f64> = all
        .iter()
        .filter(|i| group(i.entry.sport) == Some(name) && (1..=28).contains(&(e.day - i.entry.day).num_days()))
        .map(|i| i.entry.meters)
        .collect();
    if before.len() >= 3 {
        let mean = before.iter().sum::<f64>() / before.len() as f64;
        let share = e.meters / mean;
        out.push(match () {
            () if share > 1.15 => {
                say!("The distance is longer than your usual {} of the four weeks before.", way(mean))
            }
            () if share < 0.85 => {
                say!("The distance is shorter than your usual {} of the four weeks before.", way(mean))
            }
            () => "The distance is about your usual one of the four weeks before.".into(),
        });
    }
    out
}

/// Whole weeks since one of the same kind had at least this much, up to the day itself. When none
/// ever had, the weeks since the first one.
fn weeks_since(this: &Insight, all: &[Insight], value: impl Fn(&Insight) -> f64) -> i64 {
    let name = group(this.entry.sport);
    let earlier =
        || all.iter().filter(|i| i.id != this.id && i.entry.day <= this.entry.day && group(i.entry.sport) == name);
    let days = |day: NaiveDate| (this.entry.day - day).num_days();
    let as_much = earlier().filter(|i| value(i) >= value(this)).map(|i| days(i.entry.day)).min();
    as_much.or_else(|| earlier().map(|i| days(i.entry.day)).max()).unwrap_or(0) / 7
}

/// The best three things to say about an activity, the rarest first.
pub fn top(this: &Insight, all: &[Insight]) -> Vec<String> {
    let Some(name) = group(this.entry.sport) else { return Vec::new() };
    let mut found: Vec<(i64, String)> = Vec::new();
    // Only what was known on that day counts, so that the words stay true later.
    let known = all.iter().filter(|i| i.entry.day <= this.entry.day);
    let records = Records::new(known.flat_map(|i| i.marks.iter().cloned()));
    for (place, mark) in records.of(&this.id) {
        let rivals = records.best(&mark.kind).len();
        let time = mark.kind.distance().is_some();
        if rivals < 2 || !(time || matches!(mark.kind, Kind::BiggestClimb | Kind::MostClimbing)) {
            continue;
        }
        let what = mark.kind.name();
        let long = mark.kind.distance().map_or(0, |m| i64::from(m) / 1000);
        let of = if time { say!(" in {}", clock(mark.value)) } else { String::new() };
        let first = if time {
            say!("Your fastest {} up to then{of}", what.replace("Half mile", "half mile"))
        } else {
            say!("Your record up to then: {}", what.to_lowercase())
        };
        match place {
            1 => found.push((1000 + long, format!("{first}."))),
            2 => found.push((300 + long, say!("Second best up to then: {what}{of}."))),
            _ => {}
        }
    }
    let same = matched(all, &this.id);
    let past: Vec<_> = same.iter().filter(|i| i.entry.day <= this.entry.day).collect();
    if past.len() >= 3 && past.iter().all(|i| i.entry.moving_s >= this.entry.moving_s) {
        found.push((600, say!("The quickest of {} times on this course.", past.len())));
    }
    let mut since = |weeks: i64, what: &str| {
        if weeks >= 3 {
            found.push((400 + weeks.min(150), say!("{what} in {weeks} weeks.")));
        }
    };
    since(weeks_since(this, all, |i| i.entry.meters), &say!("Your longest {name}"));
    if this.entry.ascent >= 50.0 {
        since(weeks_since(this, all, |i| i.entry.ascent), &say!("Your {name} with the most climbing"));
    }
    if this.effort.is_some_and(|e| e.score >= 30.0 && e.method != Method::Sport) {
        since(weeks_since(this, all, |i| i.entry.effort.unwrap_or(0.0)), &say!("Your hardest {name}"));
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    // One time says it: a fast 10 km is often a fast 5 km too.
    let mut times = 0;
    found.retain(|f| {
        times += u32::from(f.1.starts_with("Your fastest"));
        times < 2 || !f.1.starts_with("Your fastest")
    });
    found.into_iter().take(3).map(|f| f.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        athlete::Athlete,
        tests::{day, steady},
    };
    use paceborne_core::track::Activity;

    fn outing(id: &str, on: &str, meters: f64, speed: f64) -> (Insight, Vec<Point>) {
        let points = steady((meters / speed) as u32, speed, Some(120));
        let mut a = Activity { id: id.into(), sport: Sport::Run, ..Activity::default() };
        a.start_ms = day(on).and_hms_opt(9, 0, 0).unwrap().and_utc().timestamp_millis();
        (a.summary.meters, a.summary.moving_s) = (meters, meters / speed);
        let who = Athlete { age: Some(35.0), max_heart: Some(185.0), rest_heart: Some(55.0), ..Athlete::default() };
        (Insight::new(&a, &points, &who), points)
    }

    #[test]
    fn a_run_in_words() {
        let mut all: Vec<Insight> =
            ["2026-05-01", "2026-05-08", "2026-05-15"].iter().map(|d| outing(d, d, 5000.0, 2.5).0).collect();
        let (this, points) = outing("now", "2026-05-22", 8000.0, 3.0);
        all.push(this.clone());
        let session = summary(&this, &all, &points, Units::Metric, Some("6 × 400 m"));
        assert!(session[0].starts_with("A run with 6 × 400 m, in all 8.0") && session.len() == 2, "{session:?}");
        let words = summary(&this, &all, &points, Units::Metric, None);
        assert!(words[0].contains("run of 8.0") && words[0].contains("44:2"), "{words:?}");
        assert_eq!(words[1], "Both halves were about equally fast.");
        assert!(words[2].starts_with("The distance is longer than your usual 5.0"), "{words:?}");
        let facts = top(&this, &all);
        assert!(facts[0].starts_with("Your fastest 5 km run up to then in 27:4"), "{facts:?}");
        assert!(facts.contains(&"Your longest run in 3 weeks.".to_string()), "{facts:?}");
        // The first ones have nothing to be compared with.
        assert_eq!(top(&all[0], &all), Vec::<String>::new());
    }

    #[test]
    fn halves_and_zones() {
        let mut points = steady(3000, 3.0, None);
        points.iter_mut().filter(|p| p.t > 1_500_000).for_each(|p| p.dist = 4500.0 + (p.dist - 4500.0) * 1.1);
        assert!((halves(&points, 0.0).unwrap() - 0.1).abs() < 0.02);
        assert_eq!(halves(&points, 200.0), None);
        assert_eq!(feel(&[600.0, 300.0, 60.0, 0.0, 0.0]), Some("easy"));
        assert_eq!(feel(&[0.0, 300.0, 300.0, 300.0, 200.0]), Some("hard"));
        assert_eq!(feel(&[1100.0, 1300.0, 360.0, 300.0, 1380.0]), Some("hard"));
        assert_eq!(feel(&[2400.0, 1800.0, 300.0, 600.0, 0.0]), Some("easy"));
        assert_eq!(feel(&[10.0, 0.0, 0.0, 0.0, 0.0]), None);
    }
}
