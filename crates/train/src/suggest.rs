// SPDX-License-Identifier: Apache-2.0
//! What to do today and how much this week, from what was done lately, from how the person is and
//! from what the person wants.

use crate::{
    fitness::{balance, week_range, Loads, Trend},
    plan::{
        sessions::{hard, steady, strides, Targets},
        Aim, Kind, Plan, State, Status, LOW_READINESS,
    },
    totals::Entry,
};
use chrono::{Days, NaiveDate};
use paceborne_core::{sport::Sport, workout::Workout};
use paceborne_words::say;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Focus {
    Fitter,
    #[default]
    Active,
    Event,
    Recovery,
}

impl Focus {
    pub const ALL: [Focus; 4] = [Focus::Active, Focus::Fitter, Focus::Event, Focus::Recovery];

    pub fn name(self) -> &'static str {
        match self {
            Focus::Active => "Stay active",
            Focus::Fitter => "Get fitter",
            Focus::Event => "An event",
            Focus::Recovery => "Recover",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Focus::Active => "Regular and mostly easy, one brisker day a week.",
            Focus::Fitter => "A bit more each week, with two harder days.",
            Focus::Event => "Two harder days and one long one. With a plan, the plan sets the week.",
            Focus::Recovery => "About half of your usual week, and all of it easy.",
        }
    }

    /// The share of the usual week, from and to.
    fn share(self) -> (f64, f64) {
        match self {
            Focus::Active => (0.8, 1.1),
            Focus::Fitter => (1.0, 1.2),
            Focus::Event => (0.95, 1.15),
            Focus::Recovery => (0.4, 0.65),
        }
    }

    fn hard_days(self) -> usize {
        match self {
            Focus::Active => 1,
            Focus::Fitter | Focus::Event => 2,
            Focus::Recovery => 0,
        }
    }
}

/// What the advice is made from.
pub struct Facts<'a> {
    pub entries: &'a [Entry],
    pub loads: &'a Loads,
    pub status: &'a Status,
    pub today: NaiveDate,
    /// The first day of this week.
    pub week: NaiveDate,
    pub focus: Focus,
    pub plan: Option<&'a Plan>,
    pub targets: Targets,
}

/// How much effort this week should hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Week {
    pub done: f64,
    pub low: f64,
    pub high: f64,
    pub reasons: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Rest,
    Easy,
    Steady,
    Hard,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Idea {
    Train { sport: Sport, minutes: f64, workout: Workout, purpose: String },
    Strength,
    Stretch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub level: Level,
    pub reason: String,
    /// The level of each idea, or none for something else. The one for today comes first.
    pub ideas: Vec<(Option<Level>, Idea)>,
}

fn since(entries: &[Entry], today: NaiveDate, days: i64) -> impl Iterator<Item = &Entry> {
    entries.iter().filter(move |e| (0..days).contains(&(today - e.day).num_days()))
}

fn is_moving(sport: Sport) -> bool {
    sport.is_run() || sport.is_ride() || sport.is_walk() || sport == Sport::Wheelchair
}

/// The sport of most outings in four weeks, and their middle length in minutes.
fn usual(facts: &Facts) -> (Sport, f64) {
    let mut lately: Vec<&Entry> = since(facts.entries, facts.today, 28).filter(|e| is_moving(e.sport)).collect();
    if lately.is_empty() {
        lately = facts.entries.iter().filter(|e| is_moving(e.sport)).take(5).collect();
    }
    let group = |s: Sport| match s {
        s if s.has_own_records() => s,
        s if s.is_run() => Sport::Run,
        s if s.is_ride() => Sport::Ride,
        _ => Sport::Walk,
    };
    let times = |s: Sport| lately.iter().filter(|e| group(e.sport) == group(s)).count();
    let Some(most) = lately.iter().map(|e| group(e.sport)).max_by_key(|s| (times(*s), *s == Sport::Run)) else {
        return (Sport::Walk, 25.0);
    };
    let mut lengths: Vec<f64> =
        lately.iter().filter(|e| group(e.sport) == most).map(|e| e.moving_s / 60.0).filter(|m| *m >= 10.0).collect();
    lengths.sort_by(f64::total_cmp);
    let middle = lengths.get(lengths.len() / 2).copied().unwrap_or(25.0);
    (most, middle.clamp(15.0, if most.is_ride() { 120.0 } else { 75.0 }))
}

/// Days of the last week with clearly more effort than a usual active day.
fn hard_days(facts: &Facts) -> Vec<NaiveDate> {
    let from = facts.today - Days::new(27);
    let lately: Vec<f64> = facts.loads.range(from..=facts.today).map(|(_, l)| *l).filter(|l| *l > 0.0).collect();
    if lately.len() < 4 {
        return Vec::new();
    }
    let mean = lately.iter().sum::<f64>() / lately.len() as f64;
    let week = facts.today - Days::new(6);
    facts.loads.range(week..=facts.today).filter(|(_, l)| **l > mean * 1.3).map(|(d, _)| *d).collect()
}

/// Below this readiness a day stays easy.
pub const LOW: f64 = LOW_READINESS;

fn is_low(status: &Status) -> bool {
    status.readiness.is_some_and(|r| r < LOW)
}

pub fn week(facts: &Facts) -> Option<Week> {
    let usual = week_range(facts.loads, facts.week)?.0 / 0.8;
    let done = facts.loads.range(facts.week..=facts.today).map(|(_, l)| l).sum::<f64>() + 0.0;
    let (from, to) = facts.focus.share();
    let (mut low, mut high) = (usual * from, usual * to);
    let mut reasons = vec![say!("Your last three weeks had {usual:.0} on average.")];
    if let Some((plan, minutes)) = facts.plan.and_then(|p| Some((p, minutes_of_week(p, facts.week)?))) {
        // What a minute of this person's training usually costs.
        let sport = plan.setup.aim.sport();
        let alike = |e: &&Entry| e.sport.is_ride() == sport.is_ride() && is_moving(e.sport) && e.moving_s > 0.0;
        let (effort, time) = since(facts.entries, facts.today, 42)
            .filter(alike)
            .filter_map(|e| Some((e.effort?, e.moving_s / 60.0)))
            .fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
        if time > 60.0 {
            let planned = effort / time * minutes;
            (low, high) = (planned * 0.9, planned * 1.1);
            reasons = vec![say!("Your plan has {minutes:.0} minutes this week, at your usual effort for a minute.")];
        }
    } else {
        reasons.push(say!("You chose \u{201c}{}\u{201d}.", facts.focus.name()));
    }
    if facts.status.ill {
        return Some(Week {
            done,
            low: 0.0,
            high: done.max(1.0),
            reasons: vec!["You are ill. Nothing more is asked of you this week.".into()],
        });
    }
    if is_low(facts.status) || facts.status.soreness >= 2 {
        (low, high) = (low * 0.8, high * 0.85);
        let why = if is_low(facts.status) { "your readiness is low" } else { "you are sore" };
        reasons.push(say!("A little less, because {why} today."));
    }
    Some(Week { done, low, high, reasons })
}

fn minutes_of_week(plan: &Plan, monday: NaiveDate) -> Option<f64> {
    let days = monday..monday + Days::new(7);
    let sum: f64 =
        plan.sessions.iter().filter(|s| days.contains(&s.day) && s.state != State::Dropped).map(|s| s.minutes).sum();
    (sum > 0.0).then_some(sum)
}

fn judge(facts: &Facts) -> (Level, String) {
    let status = facts.status;
    let days_since = |d: NaiveDate| (facts.today - d).num_days();
    let hard = hard_days(facts);
    let last = facts.entries.iter().map(|e| days_since(e.day)).filter(|d| *d >= 0).min();
    let trend = balance(facts.loads, facts.today).trend;
    let active_days = (0..7).filter(|i| facts.loads.contains_key(&(facts.today - Days::new(*i)))).count();
    let full = week(facts).filter(|w| w.done >= w.high);
    let (level, reason) = match () {
        () if status.ill => (Level::Rest, "You are ill. Rest helps more than any training."),
        () if status.soreness >= 3 => (Level::Rest, "You are very sore. Give your legs a day."),
        () if status.readiness.is_some_and(|r| r < 20.0) => {
            (Level::Rest, "Your body asks for rest: readiness is very low.")
        }
        () if last == Some(0) => (Level::Rest, "You have trained today. What follows is only if you want more."),
        () if last.is_none() => (Level::Easy, "A short, easy start. Tomorrow you should want to go again."),
        () if is_low(status) => (Level::Easy, "Your readiness is low today, so keep it easy."),
        () if status.soreness == 2 => (Level::Easy, "You are sore, so keep it easy."),
        () if last >= Some(8) => (Level::Easy, "It has been more than a week. Start again gently."),
        () if trend == Trend::Jumping => (Level::Easy, "Your last seven days were much more than usual."),
        () if active_days >= 6 => {
            (Level::Rest, "You were active on six days in a row. A free day makes the work count.")
        }
        () if hard.iter().any(|d| days_since(*d) == 1) => {
            (Level::Easy, "Yesterday was hard. Easy today lets it sink in.")
        }
        () if facts.focus == Focus::Recovery => (Level::Easy, "You chose to recover."),
        () if full.is_some() => (Level::Easy, "This week already holds what it should."),
        () if hard.len() < facts.focus.hard_days()
            && hard.iter().all(|d| days_since(*d) > 2)
            && trend != Trend::Unknown =>
        {
            (Level::Hard, "You are rested, and this week has room for something harder.")
        }
        () => (Level::Steady, "Long enough to count, easy enough to talk."),
    };
    (level, reason.into())
}

/// An outing of a level. For walks, harder means longer.
fn outing(facts: &Facts, level: Level, sport: Sport, usual: f64) -> Idea {
    let five = |m: f64| (m / 5.0).round().max(2.0) * 5.0;
    let foot = sport == Sport::Run || sport == Sport::Ride;
    // The pace of a run means nothing for a sport with wheels moved by hand.
    let targets = Targets { index: facts.targets.index.filter(|_| foot), ..facts.targets };
    let minutes = match level {
        Level::Hard => five(usual * 1.3),
        Level::Steady => five(usual),
        _ => five(usual * 0.6),
    };
    let (mut workout, mut purpose) = match level {
        _ if sport == Sport::Walk => steady(Kind::Walk, sport, minutes, &targets),
        Level::Hard => {
            let aim = if sport.is_ride() { Aim::RideForty } else { Aim::Five };
            let kind = match (facts.today - NaiveDate::default()).num_days().rem_euclid(3) {
                0 => Kind::Intervals,
                1 if foot => Kind::Hills,
                _ => Kind::Tempo,
            };
            hard(aim, kind, (usual * 0.35).clamp(6.0, 30.0), &targets)
        }
        Level::Steady if facts.focus == Focus::Fitter && sport == Sport::Run && usual >= 25.0 => {
            strides(sport, minutes, &targets)
        }
        _ => steady(Kind::Easy, sport, minutes, &targets),
    };
    if !foot && sport != Sport::Walk {
        workout.about = workout.about.replace(" Walking up a hill is fine.", "");
        if level != Level::Hard {
            purpose = "Builds endurance without making you tired.".into();
        }
    }
    let minutes = crate::plan::sessions::minutes_of(&workout, |_| true);
    Idea::Train { sport, minutes, workout, purpose }
}

pub fn day(facts: &Facts) -> Day {
    let (level, reason) = judge(facts);
    let (sport, usual) = usual(facts);
    let strong = since(facts.entries, facts.today, 4).any(|e| e.sport == Sport::Strength);
    let other = if level <= Level::Easy || strong { Idea::Stretch } else { Idea::Strength };
    let mut ideas = Vec::new();
    if level != Level::Rest {
        ideas.push((Some(level), outing(facts, level, sport, usual)));
    } else {
        ideas.push((None, Idea::Stretch));
    }
    if !facts.status.ill {
        for l in [Level::Easy, Level::Steady, Level::Hard] {
            // Nothing hard is offered to somebody who should rest.
            if l != level && !(level == Level::Rest && l == Level::Hard) {
                ideas.push((Some(l), outing(facts, l, sport, usual)));
            }
        }
        if level != Level::Rest {
            ideas.push((None, other));
        }
    }
    Day { level, reason, ideas }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::day as date;

    /// An outing every second day for ten weeks, today not included.
    fn log(sport: Sport) -> (Vec<Entry>, Loads) {
        let today = date("2026-06-15");
        let entries: Vec<Entry> = (0..35u64)
            .map(|i| Entry {
                id: i.to_string(),
                day: today - Days::new(2 + i * 2),
                sport,
                moving_s: 2400.0,
                effort: Some(50.0),
                ..Entry::default()
            })
            .collect();
        let loads = entries.iter().map(|e| (e.day, 50.0)).collect();
        (entries, loads)
    }

    fn ask(entries: &[Entry], loads: &Loads, status: &Status, focus: Focus) -> (Day, Option<Week>) {
        let today = date("2026-06-15");
        let facts =
            Facts { entries, loads, status, today, week: today, focus, plan: None, targets: Targets::default() };
        (day(&facts), week(&facts))
    }

    #[test]
    fn a_rested_person_gets_something_harder() {
        let (e, l) = log(Sport::Run);
        let (d, w) = ask(&e, &l, &Status::default(), Focus::Fitter);
        assert_eq!(d.level, Level::Hard, "{}", d.reason);
        assert_eq!(d.ideas.len(), 4);
        let w = w.unwrap();
        assert!(w.low > 150.0 && w.high <= 220.0 && w.low < w.high, "{w:?}");
        assert_eq!(ask(&e, &l, &Status::default(), Focus::Recovery).0.level, Level::Easy);
    }

    #[test]
    fn a_tired_person_gets_less() {
        let (e, l) = log(Sport::Ride);
        let well = ask(&e, &l, &Status::default(), Focus::Active).1.unwrap();
        let low = Status { readiness: Some(30.0), ..Status::default() };
        let (d, w) = ask(&e, &l, &low, Focus::Active);
        assert_eq!(d.level, Level::Easy);
        assert!(w.unwrap().high < well.high);
        let ill = Status { ill: true, ..Status::default() };
        let (d, _) = ask(&e, &l, &ill, Focus::Fitter);
        assert_eq!((d.level, d.ideas.len()), (Level::Rest, 1));
    }

    #[test]
    fn the_day_after_a_hard_one_is_easy() {
        let (e, mut l) = log(Sport::Run);
        l.insert(date("2026-06-14"), 110.0);
        assert_eq!(ask(&e, &l, &Status::default(), Focus::Fitter).0.level, Level::Easy);
    }

    #[test]
    fn nobody_is_asked_to_run_who_walks_or_rolls() {
        for sport in [Sport::Walk, Sport::Wheelchair] {
            let (e, l) = log(sport);
            let (d, _) = ask(&e, &l, &Status::default(), Focus::Fitter);
            for (_, idea) in &d.ideas {
                if let Idea::Train { sport: s, workout, .. } = idea {
                    assert_eq!(*s, sport);
                    assert!(
                        !workout.about.contains("Walking") && !workout.about.contains("Walk back"),
                        "{}",
                        workout.about
                    );
                }
            }
        }
        let (d, w) = ask(&[], &Loads::new(), &Status::default(), Focus::Active);
        assert_eq!((d.level, w), (Level::Easy, None));
        assert!(matches!(&d.ideas[0].1, Idea::Train { sport: Sport::Walk, .. }));
    }
}
