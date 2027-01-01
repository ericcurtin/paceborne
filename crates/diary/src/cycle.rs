// SPDX-License-Identifier: Apache-2.0
//! Periods, signs of the body and a careful look ahead.

use crate::{Entry, Item};
use chrono::{Days, NaiveDate};
use paceborne_health::{
    stats::{median, spread},
    Kind, Missing, Numbers,
};
use paceborne_words::{say, Dated};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Shown next to every fertile day.
pub const NO_CONTRACEPTION: &str =
    "This is an estimate from past cycles. It is no birth control and does not protect from \
pregnancy: ovulation can come much earlier or later than expected.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Flow {
    #[default]
    None,
    Spotting,
    Light,
    Medium,
    Heavy,
}

impl Flow {
    pub const ALL: [Flow; 5] = [Flow::None, Flow::Spotting, Flow::Light, Flow::Medium, Flow::Heavy];

    pub fn name(self) -> &'static str {
        match self {
            Flow::None => "No bleeding",
            Flow::Spotting => "Spotting",
            Flow::Light => "Light",
            Flow::Medium => "Medium",
            Flow::Heavy => "Heavy",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mucus {
    Dry,
    Sticky,
    Creamy,
    Watery,
    /// Clear and stretchy, as around ovulation.
    EggWhite,
}

/// What was noted on one day. The basal temperature is a `Vital` of its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Signs {
    pub flow: Flow,
    pub mucus: Option<Mucus>,
    /// The result of an ovulation test.
    pub ovulation_test: Option<bool>,
    pub symptoms: Vec<String>,
}

/// Words to choose from. Own ones are possible.
pub const SYMPTOMS: [&str; 16] = [
    "Cramps",
    "Headache",
    "Back pain",
    "Tender breasts",
    "Bloating",
    "Acne",
    "Tiredness",
    "Poor sleep",
    "Mood swings",
    "Low mood",
    "Irritable",
    "Appetite",
    "Nausea",
    "Diarrhoea",
    "Constipation",
    "Dizziness",
];

/// What the person told about the cycle. It decides which estimates make sense.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Off until somebody wants it.
    #[default]
    Off,
    Natural,
    /// Pill, implant, hormonal coil and the like. Bleeding does not follow ovulation.
    Hormonal,
    Pregnant {
        /// The first day of the last period.
        since: NaiveDate,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Period {
    pub start: NaiveDate,
    /// The last day with bleeding.
    pub end: NaiveDate,
}

impl Period {
    pub fn days(&self) -> i64 {
        (self.end - self.start).num_days() + 1
    }
}

/// The flow of each day, from entries of any order. The strongest entry of a day counts.
pub fn flows(entries: &[Entry]) -> BTreeMap<NaiveDate, Flow> {
    let mut out = BTreeMap::new();
    for e in entries {
        if let Item::Cycle(s) = &e.item {
            let flow = out.entry(e.day()).or_insert(Flow::None);
            *flow = s.flow.max(*flow);
        }
    }
    out
}

/// Bleeding that begins less than this many days after the last start is bleeding in between.
const SHORTEST: i64 = 15;

/// Periods, oldest first. Two days without an entry do not end a period, spotting does not begin one.
pub fn periods(flows: &BTreeMap<NaiveDate, Flow>) -> Vec<Period> {
    let mut out: Vec<Period> = Vec::new();
    for (day, _) in flows.iter().filter(|(_, f)| **f >= Flow::Light) {
        match out.last_mut() {
            Some(p) if (*day - p.end).num_days() <= 3 => p.end = *day,
            Some(p) if (*day - p.start).num_days() < SHORTEST => {}
            _ => out.push(Period { start: *day, end: *day }),
        }
    }
    out
}

/// Lengths of the last twelve cycles that can be believed. A cycle about twice or three times as
/// long as usual was most likely one that nobody wrote down.
pub fn lengths(periods: &[Period]) -> Vec<f64> {
    let all: Vec<f64> = periods
        .windows(2)
        .map(|w| (w[1].start - w[0].start).num_days() as f64)
        .filter(|d| (15.0..=120.0).contains(d))
        .collect();
    let usual = median(&all).unwrap_or(28.0).min(45.0);
    let good: Vec<f64> = all.into_iter().filter(|d| all_right(*d, usual)).collect();
    good[good.len().saturating_sub(12)..].to_vec()
}

fn all_right(length: f64, usual: f64) -> bool {
    length < usual * 1.75
}

/// How far through its cycle each day was, from 0 on the first day of a period to 1 on the first day
/// of the next. Only cycles that have ended and can be believed count.
pub fn progress(periods: &[Period]) -> Numbers {
    let usual = median(&lengths(periods)).unwrap_or(28.0).min(45.0);
    let mut out = Numbers::new();
    for w in periods.windows(2) {
        let long = (w[1].start - w[0].start).num_days();
        if long >= SHORTEST && all_right(long as f64, usual) {
            out.extend((0..long).map(|i| (w[0].start + Days::new(i as u64), i as f64 / long as f64)));
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Around {
    pub likely: NaiveDate,
    /// In about nine of ten cases it lies between these.
    pub from: NaiveDate,
    pub to: NaiveDate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Fertile {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub ovulation: NaiveDate,
    /// A temperature rise or a test speaks for it, and not only the calendar.
    pub seen: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Outlook {
    /// Day 1 is the first day of the period.
    pub cycle_day: i64,
    pub usual_length: f64,
    pub usual_period: f64,
    pub cycles: usize,
    pub next: Around,
    /// Only when asked for.
    pub fertile: Option<Fertile>,
    /// Days after the end of the range, when the period has not come.
    pub late: i64,
    pub text: String,
}

/// Days from ovulation to the next period: 12.4 in the mean of 600 000 cycles (Bull and others 2019).
const AFTER: u64 = 12;

/// Looks ahead from at least two whole cycles. `temperature` holds basal temperatures by day.
pub fn outlook(
    entries: &[Entry],
    temperature: &Numbers,
    mode: Mode,
    fertile: bool,
    today: NaiveDate,
) -> Result<Outlook, Missing> {
    let refuse = |why: &str| Err(Missing::new("Next period", why));
    match mode {
        Mode::Off => return refuse("the cycle calendar is switched off."),
        Mode::Pregnant { .. } => return refuse("there is no forecast during a pregnancy."),
        Mode::Natural | Mode::Hormonal => {}
    }
    let mut flows = flows(entries);
    flows.retain(|d, _| *d <= today);
    let periods = periods(&flows);
    let lengths = lengths(&periods);
    let Some(last) = periods.last().filter(|_| lengths.len() >= 2) else {
        return refuse("the first days of three periods are needed.");
    };
    if (today - last.start).num_days() > 120 {
        return refuse("the last period in the calendar is more than four months ago.");
    }
    let usual = median(&lengths).unwrap_or(28.0);
    let n = lengths.len() as f64;
    let step = spread(&lengths).unwrap_or(0.0).max(1.5) * (1.0 + 1.0 / n).sqrt();
    // With few cycles the spread is hardly known, so the range is wider.
    let reach = (1.64 * step * (1.0 + 1.0 / n)).ceil() as u64;
    let ovulated = signs_of_ovulation(entries, temperature, last.start, today);
    let likely = match ovulated {
        Some(day) if mode == Mode::Natural => day + Days::new(AFTER + 1),
        _ => last.start + Days::new(usual.round() as u64),
    };
    let reach = if ovulated.is_some() { reach.min(3) } else { reach };
    let next = Around { likely, from: likely - Days::new(reach), to: likely + Days::new(reach) };
    let late = (today - next.to).num_days().max(0);
    let window = (fertile && mode == Mode::Natural).then(|| {
        let ovulation = ovulated.unwrap_or(likely - Days::new(AFTER + 1));
        let sway = if ovulated.is_some() { 1 } else { reach.div_ceil(2) };
        // Sperm live up to five days, the egg for about one (Wilcox and others 1995).
        Fertile {
            from: ovulation - Days::new(5 + sway),
            to: ovulation + Days::new(1 + sway),
            ovulation,
            seen: ovulated.is_some(),
        }
    });
    let day = |d: NaiveDate| d.said("%-d %B");
    let mut text = if late > 0 {
        say!("The period was expected by {}. A range from past cycles can be wrong.", day(next.to))
    } else {
        say!("Around {}, most likely between {} and {}.", day(next.likely), day(next.from), day(next.to))
    };
    if late >= 7 && mode == Mode::Natural {
        text.push_str(&say!(" If you could be pregnant, take a test."));
    }
    let bled: Vec<f64> = periods.iter().map(|p| p.days() as f64).collect();
    Ok(Outlook {
        cycle_day: (today - last.start).num_days() + 1,
        usual_length: usual,
        usual_period: median(&bled).unwrap_or(5.0),
        cycles: lengths.len(),
        next,
        fertile: window,
        late,
        text,
    })
}

/// The day of ovulation from a positive test or from a rise of the basal temperature: three days
/// above the six before, the third by 0.2 degrees (Frank-Herrmann and others 2007).
fn signs_of_ovulation(
    entries: &[Entry],
    temperature: &Numbers,
    start: NaiveDate,
    today: NaiveDate,
) -> Option<NaiveDate> {
    let warm: Vec<(NaiveDate, f64)> = temperature
        .range(start..=today)
        .filter(|(_, v)| Kind::BodyTemperature.is_possible(**v))
        .map(|(d, v)| (*d, *v))
        .collect();
    for w in warm.windows(9) {
        let top = w[..6].iter().map(|x| x.1).fold(f64::MIN, f64::max);
        let near = (w[8].0 - w[0].0).num_days() <= 12;
        if near && w[6..].iter().all(|x| x.1 > top) && w[8].1 >= top + 0.2 - 1e-9 && w[6..].iter().all(|x| x.1 < 38.0) {
            return Some(w[6].0 - Days::new(1));
        }
    }
    let tests = entries.iter().filter(|e| (start..=today).contains(&e.day()));
    let first = tests.filter(|e| matches!(&e.item, Item::Cycle(s) if s.ovulation_test == Some(true))).map(Entry::day);
    first.min().map(|d| d + Days::new(1))
}

/// What is outside of the usual ranges of adults (Munro and others 2018), with a line on doctors.
pub fn remarks(entries: &[Entry], mode: Mode, today: NaiveDate) -> Vec<String> {
    let mut out = Vec::new();
    if mode != Mode::Natural {
        return out;
    }
    let periods = periods(&flows(entries));
    let lengths = lengths(&periods);
    if lengths.len() >= 3 {
        let usual = median(&lengths).unwrap_or(28.0);
        if !(24.0..=38.0).contains(&usual) {
            out.push(say!(
                "Your cycles are mostly {usual:.0} days long. Most adults have 24 to 38. Ask a doctor about it."
            ));
        }
        let (low, high) = lengths.iter().fold((f64::MAX, 0.0f64), |(l, h), v| (l.min(*v), h.max(*v)));
        if lengths.len() >= 6 && high - low > 9.0 {
            out.push(say!("Your cycles vary from {low:.0} to {high:.0} days. That is common in the first and last years with periods. Otherwise ask a doctor."));
        }
    }
    if let Some(p) = periods.last() {
        if p.days() > 8 {
            out.push(say!(
                "The last period took {} days. When bleeding takes more than 8 days or is very heavy, see a doctor.",
                p.days()
            ));
        }
        let since = (today - p.start).num_days();
        if (90..400).contains(&since) {
            out.push("There was no period for three months. If you are not pregnant, breast-feeding or near menopause, see a doctor.".into());
        }
    }
    out
}

/// Weeks and days of a pregnancy, and the day that is 280 days after the first day of the last
/// period.
pub fn pregnancy(since: NaiveDate, today: NaiveDate) -> Option<(i64, i64, NaiveDate)> {
    let days = (today - since).num_days();
    (0..=308).contains(&days).then(|| (days / 7, days % 7, since + Days::new(280)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{at, date};

    fn bleeding(starts: &[&str]) -> Vec<Entry> {
        let mut out = Vec::new();
        for s in starts {
            for (i, flow) in
                [Flow::Medium, Flow::Heavy, Flow::Medium, Flow::Light, Flow::Spotting].into_iter().enumerate()
            {
                let day = (date(s) + Days::new(i as u64)).to_string();
                out.push(at(&day, 9, Item::Cycle(Signs { flow, ..Signs::default() })));
            }
        }
        out
    }

    fn look(entries: &[Entry], today: &str) -> Result<Outlook, Missing> {
        outlook(entries, &Numbers::new(), Mode::Natural, true, date(today))
    }

    const FOUR: [&str; 5] = ["2026-01-01", "2026-01-29", "2026-02-27", "2026-03-27", "2026-04-25"];

    #[test]
    fn looks_ahead_with_a_range() {
        let o = look(&bleeding(&FOUR), "2026-05-01").unwrap();
        assert_eq!((o.cycle_day, o.usual_length, o.usual_period, o.cycles), (7, 28.5, 4.0, 4));
        assert!((date("2026-05-23")..=date("2026-05-24")).contains(&o.next.likely), "{o:?}");
        assert!(o.next.from < o.next.likely && o.next.likely < o.next.to && (o.next.to - o.next.from).num_days() <= 10);
        let f = o.fertile.unwrap();
        assert!(f.from < f.ovulation && f.ovulation < f.to && !f.seen && f.to < o.next.from);
        assert!(NO_CONTRACEPTION.contains("no birth control"));
        assert_eq!(
            outlook(&bleeding(&FOUR), &Numbers::new(), Mode::Hormonal, true, date("2026-05-01")).unwrap().fertile,
            None
        );
    }

    #[test]
    fn days_have_a_place_in_their_cycle() {
        let entries = bleeding(&["2026-01-01", "2026-01-29", "2026-02-26", "2026-05-25"]);
        let place = progress(&periods(&flows(&entries)));
        assert_eq!(place[&date("2026-01-01")], 0.0);
        assert_eq!(place[&date("2026-01-15")], 0.5);
        assert_eq!(place[&date("2026-01-29")], 0.0);
        // The long one was not written down in full, and the last one has not ended.
        assert_eq!(place.len(), 56);
    }

    #[test]
    fn refuses_when_it_cannot_know() {
        assert!(look(&bleeding(&FOUR[..2]), "2026-02-05").unwrap_err().why.contains("three periods"));
        assert!(look(&[], "2026-02-05").is_err());
        assert!(look(&bleeding(&FOUR), "2026-12-01").is_err());
        let pregnant = Mode::Pregnant { since: date("2026-04-25") };
        assert!(outlook(&bleeding(&FOUR), &Numbers::new(), pregnant, true, date("2026-05-01")).is_err());
        assert_eq!(pregnancy(date("2026-04-25"), date("2026-05-10")), Some((2, 1, date("2027-01-30"))));
    }

    #[test]
    fn a_forgotten_period_does_not_double_the_length() {
        let list = bleeding(&["2026-01-01", "2026-01-29", "2026-02-26", "2026-04-23", "2026-05-21"]);
        let o = look(&list, "2026-05-25").unwrap();
        assert_eq!((o.usual_length, o.cycles), (28.0, 3));
        // Spotting in the middle begins no cycle, and a day of bleeding neither.
        let mut more = bleeding(&FOUR);
        more.push(at("2026-02-10", 9, Item::Cycle(Signs { flow: Flow::Light, ..Signs::default() })));
        more.push(at("2026-03-12", 9, Item::Cycle(Signs { flow: Flow::Spotting, ..Signs::default() })));
        assert_eq!(look(&more, "2026-05-01").unwrap().cycles, 4);
    }

    #[test]
    fn says_when_it_is_late() {
        let o = look(&bleeding(&FOUR), "2026-06-10").unwrap();
        assert!(o.late >= 7 && o.text.contains("take a test"), "{o:?}");
        assert!(remarks(&bleeding(&FOUR), Mode::Natural, date("2026-06-10")).is_empty());
        assert!(remarks(&bleeding(&FOUR), Mode::Natural, date("2026-08-10"))[0].contains("three months"));
    }

    #[test]
    fn temperature_and_test_make_it_sharper() {
        let mut list = bleeding(&FOUR);
        let warm: Numbers = (0..18u64)
            .map(|i| (date("2026-04-30") + Days::new(i), if i < 12 { 36.4 + (i % 3) as f64 * 0.05 } else { 36.8 }))
            .collect();
        let o = outlook(&list, &warm, Mode::Natural, true, date("2026-05-17")).unwrap();
        assert_eq!(o.fertile.unwrap().ovulation, date("2026-05-11"));
        assert_eq!(o.next.likely, date("2026-05-24"));
        list.push(at("2026-05-08", 9, Item::Cycle(Signs { ovulation_test: Some(true), ..Signs::default() })));
        let o = look(&list, "2026-05-10").unwrap();
        assert!(o.fertile.unwrap().seen && o.fertile.unwrap().ovulation == date("2026-05-09"));
    }

    #[test]
    fn unusual_cycles_send_to_a_doctor() {
        let list = bleeding(&["2026-01-01", "2026-01-20", "2026-02-08", "2026-02-27", "2026-03-18"]);
        assert!(remarks(&list, Mode::Natural, date("2026-03-20"))[0].contains("Ask a doctor"));
        assert!(remarks(&list, Mode::Hormonal, date("2026-03-20")).is_empty());
    }
}
