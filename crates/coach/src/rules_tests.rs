// SPDX-License-Identifier: Apache-2.0
use crate::advice::*;
use chrono::{Days, NaiveDate};
use paceborne_core::Sport;
use paceborne_drive::facts::{Facts, What};
use paceborne_health::{readiness::Together, Figure, Numbers, Part, Score};
use paceborne_train::{fitness::Loads, totals::Entry};

fn day(n: i64) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 5, 31).unwrap() - chrono::Duration::days(n)
}

fn run(ago: i64, km: f64) -> Entry {
    Entry {
        id: ago.to_string(),
        day: day(ago),
        sport: Sport::Run,
        meters: km * 1000.0,
        moving_s: km * 360.0,
        ..Entry::default()
    }
}

fn ready(value: f64) -> Score {
    let parts = vec![Part::new("sleep", "Sleep", value / 100.0, 40.0, "5 h of 8 h".into())];
    Score { figure: Figure::new("readiness", value, "of 100").estimate(), word: "", parts }
}

fn known<'a>(facts: &'a Facts, loads: &'a Loads) -> Known<'a> {
    Known {
        today: day(0),
        minute: 15 * 60,
        facts,
        loads,
        readiness: None,
        together: None,
        sleep_debt: None,
        bed_spread: None,
        tension: None,
        low_mood: false,
        hard_today: None,
        water_goal: None,
    }
}

fn keys(k: &Known) -> Vec<&'static str> {
    advise(k, &Muted::new(), 9).iter().map(|a| a.key).collect()
}

fn loads(week: f64, before: f64) -> Loads {
    (0..42).map(|n| (day(n), if n < 7 { week } else { before })).collect()
}

#[test]
fn quiet_when_nothing_is_known() {
    let (facts, none) = (Facts::new(vec![]), Loads::new());
    assert!(keys(&known(&facts, &none)).is_empty());
}

#[test]
fn low_values_move_the_hard_day() {
    let (facts, usual) = (Facts::new(vec![]), loads(40.0, 40.0));
    let (low, high) = (ready(30.0), ready(90.0));
    let mut k = known(&facts, &usual);
    k.readiness = Some(&low);
    assert!(keys(&k).is_empty());
    k.hard_today = Some("intervals");
    let a = advise(&k, &Muted::new(), 9);
    assert_eq!((a[0].key, a[0].action), ("low-ready", Action::ChangePlan));
    assert_eq!(a[0].because, ["Readiness 30 of 100", "Sleep: 5 h of 8 h"]);
    k.readiness = Some(&high);
    assert!(keys(&k).is_empty());
    let lighter = loads(20.0, 40.0);
    k = known(&facts, &lighter);
    k.readiness = Some(&high);
    assert_eq!(keys(&k), ["good-day"]);
}

#[test]
fn rest_wins_over_a_push() {
    let facts = Facts::new((1..6).map(|n| run(n * 2, 5.0)).collect());
    let hard = loads(100.0, 40.0);
    let quiet = loads(40.0, 40.0);
    assert_eq!(keys(&known(&facts, &quiet)), ["strength"]);
    assert_eq!(keys(&known(&facts, &hard)), ["jump"]);
    let signs = Together { what: vec!["Resting heart rate"], text: "Two values".into() };
    let mut k = known(&facts, &hard);
    k.together = Some(&signs);
    assert_eq!(keys(&k), ["signs", "jump"]);
    let muted = Muted::from([("signs".to_string(), day(-3)), ("jump".to_string(), day(1))]);
    assert_eq!(advise(&k, &muted, 9)[0].key, "jump");
    assert_eq!(advise(&k, &Muted::new(), 1).len(), 1);
}

#[test]
fn looks_at_the_runs() {
    let none = Loads::new();
    let mut list: Vec<Entry> = (1..7).map(|n| run(n * 4, 8.0)).collect();
    list.push(run(1, 12.0));
    let long = Facts::new(list).with(What::Sets, Numbers::from([(day(3), 6.0)]));
    assert_eq!(keys(&known(&long, &none)), ["longest"]);
    let daily = Facts::new((1..12).map(|n| run(n, 6.0)).collect()).with(What::Sets, Numbers::from([(day(3), 6.0)]));
    assert_eq!(keys(&known(&daily, &none)), ["no-rest"]);
    let old = Facts::new((20..30).map(|n| run(n, 6.0)).collect());
    assert_eq!(keys(&known(&old, &none)), ["comeback"]);
}

/// Runs every other day, and the effort of each of them.
fn training(days: impl Iterator<Item = i64>, effort: impl Fn(i64) -> f64) -> (Facts, Loads) {
    let days: Vec<i64> = days.filter(|n| n % 2 == 0).collect();
    let loads = days.iter().map(|n| (day(*n), effort(*n))).collect();
    let sets = Numbers::from([(day(3), 6.0)]);
    (Facts::new(days.into_iter().map(|n| run(n, 6.0)).collect()).with(What::Sets, sets), loads)
}

#[test]
fn a_break_and_too_much_are_never_said_together() {
    let said = |(facts, loads): (Facts, Loads)| {
        let all = advise(&known(&facts, &loads), &Muted::new(), 9);
        all.iter().map(|a| (a.key, a.because[0].clone())).collect::<Vec<_>>()
    };
    let only = |key, because: &str| vec![(key, because.to_string())];
    // The break goes on.
    assert_eq!(said(training(20..60, |_| 50.0)), only("comeback", "The last training was 20 days ago"));
    // A careful return is no jump, although four weeks with a break in them make a small mean.
    let back = |n: i64| !(5..24).contains(&n);
    let careful = training((0..60).filter(|n| back(*n)), |n| if n < 5 { 25.0 } else { 50.0 });
    assert_eq!(said(careful), only("comeback", "There were 20 days without training before"));
    // Somebody who does at once more than before the break hears that, and no welcome.
    let wild = training((0..60).filter(|n| back(*n)), |n| if n < 5 { 90.0 } else { 50.0 });
    assert_eq!(said(wild), only("jump", "Effort of 7 days 270, usual are 175"));
    // Two weeks later the break is forgotten.
    let long_ago = training((0..80).filter(|n| *n < 15 || *n > 40), |_| 50.0);
    assert!(said(long_ago).iter().all(|(key, _)| *key != "comeback"));
}

#[test]
fn a_break_without_a_usual_week_before_it_is_a_welcome() {
    let (facts, loads) = training((0..40).filter(|n| *n < 3 || *n > 25), |_| 60.0);
    assert_eq!(keys(&known(&facts, &loads)), ["comeback"]);
}

#[test]
fn sleep_movement_mood_and_water() {
    let none = Loads::new();
    let active: Numbers = (0..7).map(|n| (day(0) - Days::new(n), 10.0)).collect();
    let facts = Facts::new(vec![]).with(What::Active, active).with(What::Water, Numbers::from([(day(0), 250.0)]));
    let mut k = known(&facts, &none);
    (k.sleep_debt, k.bed_spread, k.water_goal, k.low_mood) = (Some(240.0), Some(90.0), Some(2000.0), true);
    assert_eq!(keys(&k), ["low-mood", "sleep-debt", "bed-times", "water"]);
    k.low_mood = false;
    let all = advise(&k, &Muted::new(), 9);
    assert!(all.iter().any(|a| a.key == "active-week" && a.text.starts_with("15 more minutes")));
    assert!(all.iter().all(|a| !a.because.is_empty() && !a.rule.is_empty()));
    k.minute = 9 * 60;
    assert!(!keys(&k).contains(&"water"));
}
