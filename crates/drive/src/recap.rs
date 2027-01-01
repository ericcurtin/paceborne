// SPDX-License-Identifier: Apache-2.0
//! Looks back at a week, a month or a year: the sums, what changed, the best day and the badges.

use crate::{badges, Facts, What};
use chrono::{Days, NaiveDate, Weekday};
use paceborne_core::{Sport, Units};
use paceborne_train::totals::{week_streak, Period};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub what: What,
    /// The sum, or the mean of a night for sleep.
    pub value: f64,
    /// The same of the time before, when that time was used at all.
    pub before: Option<f64>,
    pub best: Option<(NaiveDate, f64)>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Recap {
    pub title: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// The time is not over.
    pub open: bool,
    pub lines: Vec<Line>,
    /// Sports by time: minutes and number of activities.
    pub sports: Vec<(Sport, f64, u32)>,
    /// Activities by weekday from Monday.
    pub weekdays: [u32; 7],
    /// The one that took longest.
    pub longest: Option<String>,
    /// Weeks in a row with an activity, at the end of this time.
    pub streak: u32,
    pub badges: Vec<badges::Badge>,
    /// Two or three sentences that can be read aloud.
    pub summary: String,
}

pub fn title(period: Period, from: NaiveDate) -> String {
    let format = match period {
        Period::Week => "Week of %-d %B %Y",
        Period::Month => "%B %Y",
        Period::Year => "%Y",
    };
    from.format(format).to_string()
}

/// The day to look back from first. At the very beginning of a week, a month or a year the one before says more, if
/// anything is known about it.
pub fn first_look(facts: &Facts, period: Period, week: Weekday, today: NaiveDate, units: Units) -> NaiveDate {
    let start = period.start(today, week);
    let few = match period {
        Period::Week => 1,
        Period::Month => 3,
        Period::Year => 14,
    };
    let eve = start - Days::new(1);
    let early = (today - start).num_days() < few;
    if early && recap(facts, period, period.start(eve, week), week, today, units).is_some() {
        eve
    } else {
        today
    }
}

/// The recap of the time that holds `day`. Nothing when nothing is known about it.
pub fn recap(
    facts: &Facts,
    period: Period,
    day: NaiveDate,
    week: Weekday,
    today: NaiveDate,
    units: Units,
) -> Option<Recap> {
    let from = period.start(day, week);
    let to = period.next(from) - Days::new(1);
    let end = to.min(today);
    if from > today {
        return None;
    }
    let earlier = period.start(from - Days::new(1), week);
    // An open time is held against as many days of the one before.
    let earlier_end = (earlier + Days::new((end - from).num_days() as u64)).min(from - Days::new(1));
    let known = facts.first().is_some_and(|f| f <= earlier);
    let mut lines = Vec::new();
    for what in What::ALL {
        let mean = what == What::Sleep;
        let of = |a: NaiveDate, b: NaiveDate| {
            let days = facts.numbers(what).range(a..=b).filter(|(_, v)| **v > 0.0).count();
            facts.sum(what, a, b) / if mean { days.max(1) as f64 } else { 1.0 }
        };
        let value = of(from, end);
        if value <= 0.0 {
            continue;
        }
        let before = Some(of(earlier, earlier_end)).filter(|b| known && *b > 0.0);
        let best = facts.numbers(what).range(from..=end).max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)));
        lines.push(Line {
            what,
            value,
            before,
            best: best.map(|(d, v)| (*d, *v)),
            text: text(what, value, before, units),
        });
    }
    if lines.is_empty() {
        return None;
    }
    let mine: Vec<_> = facts.entries.iter().filter(|e| (from..=end).contains(&e.day)).collect();
    let mut sports: Vec<(Sport, f64, u32)> = Vec::new();
    let mut weekdays = [0; 7];
    for e in &mine {
        weekdays[chrono::Datelike::weekday(&e.day).num_days_from_monday() as usize] += 1;
        match sports.iter_mut().find(|s| s.0 == e.sport) {
            Some(s) => (s.1, s.2) = (s.1 + e.moving_s / 60.0, s.2 + 1),
            None => sports.push((e.sport, e.moving_s / 60.0, 1)),
        }
    }
    sports.sort_by(|a, b| b.1.total_cmp(&a.1));
    let earned = badges::earned(facts, end).into_iter().filter(|b| b.earned >= Some(from)).collect();
    let mut out = Recap {
        title: title(period, from),
        from,
        to,
        open: today <= to,
        lines,
        sports,
        weekdays,
        longest: mine.iter().max_by(|a, b| a.moving_s.total_cmp(&b.moving_s)).map(|e| e.id.clone()),
        streak: week_streak(&facts.entries, week, end).now,
        badges: earned,
        summary: String::new(),
    };
    out.summary = summary(&out, units);
    Some(out)
}

/// The change only when it is more than a tenth, because less is chance.
fn text(what: What, value: f64, before: Option<f64>, units: Units) -> String {
    let now = what.text(value, units);
    let now = if what == What::Sleep { format!("{now} a night") } else { now };
    match before {
        Some(b) if value > b * 1.1 => format!("{now}, {} more than before", what.text(value - b, units)),
        Some(b) if value < b * 0.9 => format!("{now}, {} less than before", what.text(b - value, units)),
        Some(_) => format!("{now}, about the same as before"),
        None => now,
    }
}

fn summary(r: &Recap, units: Units) -> String {
    let of = |what: What| r.lines.iter().find(|l| l.what == what);
    let mut out = Vec::new();
    if let Some(n) = of(What::Activities) {
        let time = of(What::Minutes).map_or(String::new(), |t| format!(" and {}", t.what.text(t.value, units)));
        out.push(format!("{}{time} on the move.", n.what.text(n.value, units)));
    }
    if let Some((day, value)) = of(What::Steps).and_then(|s| s.best) {
        out.push(format!("Your best day was {} with {}.", day.format("%-d %B"), What::Steps.text(value, units)));
    }
    if let Some(s) = of(What::Sleep) {
        out.push(format!("You slept {} a night.", What::Sleep.text(s.value, units)));
    }
    match r.badges.len() {
        0 => {}
        1 => out.push(format!("You earned one badge: {}.", r.badges[0].name)),
        n => out.push(format!("You earned {n} badges, the last one was {}.", r.badges[0].name)),
    }
    out.join(" ")
}

/// What a picture of the time can say, the most telling first: what it is, its name, number and unit.
pub fn figures(r: &Recap, units: Units) -> Vec<(What, String, String, String)> {
    const FIRST: [What; 6] = [What::Activities, What::Meters, What::Minutes, What::Ascent, What::Steps, What::Missions];
    let mut lines: Vec<&Line> = r.lines.iter().collect();
    lines.sort_by_key(|l| FIRST.iter().position(|f| *f == l.what).unwrap_or(FIRST.len()));
    lines
        .into_iter()
        .map(|l| {
            let text = l.what.text(l.value, units);
            let (number, unit) = text.split_once([' ', '\u{a0}']).unwrap_or((&text, ""));
            let (name, number, unit) = match l.what {
                What::Sleep => ("Sleep a night".into(), text, String::new()),
                What::Minutes if l.value >= 600.0 => (l.what.name().into(), number.into(), "hours".into()),
                What::Minutes => (l.what.name().into(), text, String::new()),
                What::Distance | What::Meters | What::Ascent | What::Energy | What::Water => {
                    (l.what.name().to_string(), number.into(), unit.into())
                }
                _ => (l.what.name().into(), number.into(), String::new()),
            };
            (l.what, name, number, unit)
        })
        .collect()
}

/// Minutes of activities by month of a year, or else by day, each with a short name.
pub fn bars(facts: &Facts, r: &Recap, period: Period) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    let format = match period {
        Period::Year => "%b",
        Period::Week => "%a",
        Period::Month => "%-d",
    };
    let mut at = r.from;
    while at <= r.to {
        let next = if period == Period::Year { Period::Month.next(at) } else { at + Days::new(1) };
        let mut name = at.format(format).to_string();
        match period {
            Period::Year => name.truncate(1),
            Period::Month if chrono::Datelike::day(&at) % 7 != 1 => name.clear(),
            _ => {}
        }
        out.push((name, facts.sum(What::Minutes, at, next - Days::new(1))));
        at = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::tests::{date, entry, even};

    fn facts() -> Facts {
        let mut steps = even("2026-01-01", 59, 6000.0);
        steps.insert(date("2026-02-14"), 16_000.0);
        Facts::new(vec![entry("2026-01-10", 5.0), entry("2026-02-03", 6.0), entry("2026-02-14", 12.0)])
            .with(What::Steps, steps)
            .with(What::Sleep, even("2026-02-01", 28, 430.0))
    }

    #[test]
    fn looks_back_at_a_month() {
        let r = recap(&facts(), Period::Month, date("2026-02-10"), Weekday::Mon, date("2026-03-02"), Units::default())
            .unwrap();
        assert_eq!((r.title.as_str(), r.open, r.to), ("February 2026", false, date("2026-02-28")));
        let of = |w: What| r.lines.iter().find(|l| l.what == w).unwrap();
        assert_eq!(of(What::Meters).text, "18.00 km, 13.00 km more than before");
        assert_eq!(
            (of(What::Steps).best, of(What::Steps).text.as_str()),
            (Some((date("2026-02-14"), 16_000.0)), "178,000 steps, about the same as before")
        );
        assert_eq!((of(What::Sleep).value, of(What::Sleep).before), (430.0, None));
        assert_eq!((r.sports[0].2, r.weekdays[1], r.longest.as_deref()), (2, 1, Some("2026-02-14")));
        assert!(r.badges.iter().any(|b| b.name == "Ten kilometres"));
        assert!(
            r.summary.starts_with(
                "2 activities and 1\u{a0}h 48\u{a0}min on the move. Your best day was 14 February with 16,000 steps."
            ),
            "{}",
            r.summary
        );
    }

    #[test]
    fn an_open_week_meets_as_many_days() {
        let r = recap(&facts(), Period::Week, date("2026-02-18"), Weekday::Mon, date("2026-02-18"), Units::default())
            .unwrap();
        let steps = &r.lines[0];
        assert_eq!((r.open, steps.value, steps.before), (true, 18_000.0, Some(18_000.0)));
        let nothing =
            |day: &str| recap(&facts(), Period::Year, date(day), Weekday::Mon, date("2026-02-18"), Units::default());
        assert!(nothing("2025-05-01").is_none() && nothing("2027-05-01").is_none());
        assert_eq!(nothing("2026-05-01").unwrap().title, "2026");
    }

    #[test]
    fn new_year_shows_the_year_before() {
        let f = Facts::new(Vec::new()).with(What::Steps, even("2026-11-01", 92, 8000.0));
        let of = |period, day| first_look(&f, period, Weekday::Mon, date(day), Units::default()).to_string();
        assert_eq!(of(Period::Year, "2027-01-01"), "2026-12-31");
        assert_eq!(of(Period::Month, "2027-01-03"), "2026-12-31");
        assert_eq!(of(Period::Month, "2027-01-04"), "2027-01-04");
        assert_eq!(of(Period::Week, "2026-12-28"), "2026-12-27");
        assert_eq!(of(Period::Week, "2026-12-29"), "2026-12-29");
        assert_eq!(of(Period::Year, "2026-01-02"), "2026-01-02", "nothing is known about 2025");
    }

    #[test]
    fn a_picture_of_a_year_has_twelve_bars_and_short_numbers() {
        let days: Vec<_> = ["2026-01-05", "2026-03-01", "2026-03-09"].iter().map(|d| entry(d, 120.0)).collect();
        let f = Facts::new(days).with(What::Steps, even("2026-01-01", 300, 8000.0));
        let (day, today) = (date("2026-05-01"), date("2026-12-31"));
        let of = |period| recap(&f, period, day, Weekday::Mon, today, Units::default()).unwrap();
        let year = of(Period::Year);
        let got = bars(&f, &year, Period::Year);
        assert_eq!((got.len(), got[0].clone(), got[1].1, got[2].1), (12, ("J".into(), 720.0), 0.0, 1440.0));
        assert_eq!(bars(&f, &of(Period::Month), Period::Month).len(), 31);
        assert_eq!(bars(&f, &of(Period::Week), Period::Week)[0].0, "Mon");
        let figures = figures(&year, Units::default());
        let text: Vec<String> = figures.iter().map(|f| format!("{} {}", f.2, f.3)).collect();
        assert_eq!(text[..3], ["3 ", "360.0 km", "36 hours"].map(String::from), "{text:?}");
        assert_eq!(figures[3].2, "2,400,000");
    }
}
