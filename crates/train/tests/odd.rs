// SPDX-License-Identifier: Apache-2.0
//! Odd recordings: gaps, jumps, standing still, two points in a week, and odd histories made of them
//! with wrong clocks and doubles. Whatever comes in, every part of the analysis has an answer with
//! real numbers.

use chrono::{Datelike, Days, NaiveDate, Weekday};
use paceborne_core::{
    edit,
    geo::Pos,
    splits::splits,
    track::{pack, summarize, Activity, Point},
    units::Units,
    Sport,
};
use paceborne_train::{
    ask,
    athlete::Athlete,
    best, courses, drift, effort, facts, fitness, grade,
    insight::{self, Insight},
    plan::{adapt, build, Aim, Finished, Level, Setup, Status, Targets},
    race, race_view, repeats, rest, ride, suggest,
    totals::{self, Entry, Goal, Measure, Period},
    vo2,
};
use std::{
    fmt::Debug,
    panic::{catch_unwind, AssertUnwindSafe},
};

/// SplitMix64, so that a failure can be repeated.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }

    fn part(&mut self) -> f64 {
        self.below(1_000_001) as f64 / 1e6
    }
}

/// Time and distance never go back, as the readers of files see to that. All else is open.
fn track(c: &mut Chance) -> Vec<Point> {
    let count = [0, 1, 2, 3, 40, 900, 4000][c.below(7) as usize];
    let step = [0, 200, 1000, 1000, 5000, 60_000][c.below(6) as usize];
    let fast = [0.0, 1.2, 3.0, 9.0, 60.0][c.below(5) as usize];
    let (has_pos, has_heart, has_power, has_alt) = (!c.one_in(4), c.one_in(2), c.one_in(3), !c.one_in(3));
    let (mut t, mut dist, mut north, mut out) = (0u32, 0.0, 0.0, Vec::new());
    for _ in 0..count {
        let speed = fast * c.part();
        let most = if c.one_in(50) { 65_536 } else { 400 };
        out.push(Point {
            t,
            pos: (has_pos && !c.one_in(30)).then(|| Pos::new(89.0 - north / 111_320.0, 179.999)),
            alt: (has_alt && !c.one_in(20)).then(|| (c.part() * 60.0) as f32 - 5.0),
            dist,
            speed: (!c.one_in(10)).then_some(speed as f32),
            heart: (has_heart && !c.one_in(10)).then(|| c.below(256) as u8),
            cadence: c.one_in(2).then(|| c.below(256) as u8),
            power: has_power.then(|| c.below(most) as u16),
            moving: !c.one_in(6),
        });
        let gap = if c.one_in(300) { 90_000_000 } else { step };
        let jump = if c.one_in(500) { 50_000.0 } else { 0.0 };
        t = t.saturating_add(gap);
        let on = speed * f64::from(gap) / 1000.0 + jump;
        dist += on.min(200_000.0);
        north += on.min(2_000.0);
    }
    out
}

fn sound(what: &str, found: &impl Debug) {
    let text = format!("{found:?}");
    for bad in ["NaN", ": inf", ": -inf", "(inf", "(-inf", "[inf", ", inf"] {
        if let Some(at) = text.find(bad) {
            let before: String = text[..at].chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect();
            panic!("{what} has {bad} after {before}");
        }
    }
}

fn look(sport: Sport, points: &[Point], c: &mut Chance) {
    let who = match c.below(3) {
        0 => Athlete::default(),
        1 => Athlete { max_heart: Some(60.0), rest_heart: Some(60.0), ..Athlete::default() },
        _ => Athlete {
            threshold_power: Some(200.0),
            threshold_speed: Some(3.5),
            weight_kg: Some(70.0),
            ..Athlete::default()
        },
    };
    let activity = Activity { id: "a".into(), sport, summary: summarize(points), ..Activity::default() };
    sound("summary", &activity.summary);
    let insight = Insight::new(&activity, points, &who);
    sound("insight", &insight);
    for units in [Units::Metric, Units::Imperial] {
        sound("facts", &facts::summary(&insight, std::slice::from_ref(&insight), points, units, None));
        sound("splits", &splits(points, units.long()));
    }
    sound("climbs", &best::climbs(points));
    sound("power curve", &best::power_curve(points, &[1, 5, 60, 1200]));
    sound("drift", &drift::drift(sport, points));
    sound("hills", &grade::adjust(sport, points));
    sound("repeats", &repeats::repeats(sport, points));
    sound("rest", &rest::fall(points, who.max_heart));
    sound("ride", &ride::estimate(sport, Some(70.0), points));
    sound("vo2", &vo2::estimate(&who, sport, points));
    sound("shape", &courses::shape(points));
    sound("effort", &(effort::weighted_power(points), effort::weighted_speed(sport, points), effort::work_kj(points)));
    sound("race", &race_view::view(sport, points, 5000.0, None));
    let length = points.last().map_or(0, |p| p.t / 1000);
    if let Some(e) = edit::ends(&activity, points) {
        assert!(e.from < e.to && e.to <= length, "{e:?} of {length}");
        edit::crop(&activity, points, e.from, e.to).expect("what is offered can be cut");
    }
    let (a, b) = (c.below(u64::from(length) + 2) as u32, c.below(u64::from(length) + 2) as u32);
    sound("crop", &edit::crop(&activity, points, a, b).map(|p| p.0.summary));
    sound("split", &edit::split(&activity, points, a).map(|(x, y)| (x.0.summary, y.0.summary)));
    sound("correct", &edit::correct(&activity, points, Some(5000.0), None).0.summary);
    let _ = pack(points);
}

#[test]
fn odd_recordings_have_real_numbers() {
    let mut c = Chance(7);
    for round in 0..200 {
        let points = track(&mut c);
        let sport = [Sport::Run, Sport::Ride, Sport::Walk, Sport::PoolSwim, Sport::Yoga][round % 5];
        let done = catch_unwind(AssertUnwindSafe(|| look(sport, &points, &mut c)));
        assert!(done.is_ok(), "round {round}: {} points of {sport:?}", points.len());
    }
}

const DAY_MS: i64 = 86_400_000;

/// Words of questions, put together by chance.
const WORDS: [&str; 48] = [
    "how",
    "far",
    "long",
    "many",
    "did",
    "i",
    "run",
    "ride",
    "walk",
    "this",
    "last",
    "week",
    "month",
    "year",
    "in",
    "march",
    "2026",
    "2",
    "30",
    "0",
    "99999999",
    "days",
    "weeks",
    "months",
    "ago",
    "best",
    "fastest",
    "longest",
    "5",
    "10",
    "km",
    "k",
    "marathon",
    "half",
    "on",
    "monday",
    "average",
    "heart",
    "rate",
    "pace",
    "climb",
    "most",
    "since",
    "today",
    "yesterday",
    "compared",
    "than",
    "february",
];

fn history(c: &mut Chance, today: NaiveDate) -> Vec<Insight> {
    let noon = today.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp_millis();
    let who = Athlete { threshold_speed: Some(3.5), threshold_power: Some(200.0), ..Athlete::default() };
    let mut out: Vec<Insight> = (0..[0, 1, 2, 12, 40][c.below(5) as usize])
        .map(|i| {
            let points: Vec<Point> = track(c).into_iter().take(900).collect();
            let start_ms = match c.below(12) {
                0 => 0,
                1 => noon + c.below(4000) as i64 * DAY_MS,
                2 => noon,
                _ => noon - c.below(70) as i64 * DAY_MS,
            };
            let sport = [Sport::Run, Sport::Run, Sport::Ride, Sport::Walk, Sport::PoolSwim][c.below(5) as usize];
            let (race, summary) = (c.one_in(5), summarize(&points));
            let a = Activity { id: i.to_string(), sport, start_ms, race, summary, ..Activity::default() };
            Insight::new(&a, &points, &who)
        })
        .collect();
    out.sort_by_key(|i| std::cmp::Reverse(i.entry.day));
    if c.one_in(4) {
        out.extend(out.clone());
    }
    out
}

fn look_back(all: &[Insight], today: NaiveDate, c: &mut Chance) {
    let week = [Weekday::Mon, Weekday::Sun, Weekday::Sat][c.below(3) as usize];
    let entries: Vec<Entry> = all.iter().map(|i| i.entry.clone()).collect();
    for period in [Period::Week, Period::Month, Period::Year] {
        sound("sums", &totals::by_period(&entries, period, week, today));
        for measure in [Measure::Meters, Measure::Count, Measure::Effort, Measure::Intensity, Measure::Kcal] {
            let goal = Goal { measure, target: 10.0, period, sports: vec![] };
            sound("goal", &(goal.progress(&entries, week, today), goal.history(&entries, week, today)));
            sound("new goal", &totals::suggest(&entries, measure, week, today));
        }
    }
    sound("log", &totals::log(&entries, today - Days::new(70), today, week));
    totals::week_streak(&entries, week, today);
    let loads = insight::loads(all);
    let days = fitness::curve(&loads, &loads, today - Days::new(90), today + Days::new(40), today);
    assert_eq!(days.len(), 131);
    sound("fitness", &(days, fitness::balance(&loads, today), fitness::sameness(&loads, today)));
    sound("records", &insight::records(all));
    let index = insight::running_index(all, today);
    sound("index", &index);
    for meters in [1000.0, 5000.0, 42_195.0] {
        sound("race time", &race::predict(&insight::shown(all), meters, today));
    }
    let aim = Aim::ALL[c.below(Aim::ALL.len() as u64) as usize];
    let targets = Targets { index, ..Targets::default() };
    let start = today - Days::new(c.below(60));
    let mut plan = build(&Setup {
        aim,
        start,
        race_day: c.one_in(2).then(|| start + Days::new(c.below(300))),
        days_per_week: c.below(9) as u8,
        long_day: today.weekday(),
        free_days: if c.one_in(3) { vec![Weekday::Tue] } else { vec![] },
        level: Level::from_log(&entries, aim.sport(), today),
        targets,
    });
    let status = Status {
        today,
        soreness: c.below(5) as u8,
        readiness: c.one_in(2).then(|| c.part() * 100.0),
        ill: c.one_in(5),
        ..Status::default()
    };
    let done: Vec<Finished> = entries.iter().map(Finished::from).collect();
    sound("changes", &adapt(&mut plan, &done, &status));
    assert!(adapt(&mut plan, &done, &status).is_empty(), "the second time changes more: {aim:?}");
    sound("plan", &(plan.loads(), plan.kept(today), &plan));
    for focus in [suggest::Focus::Active, suggest::Focus::Event, suggest::Focus::Recovery] {
        let facts = suggest::Facts {
            entries: &entries,
            loads: &loads,
            status: &status,
            today,
            week: Period::Week.start(today, week),
            focus,
            plan: c.one_in(2).then_some(&plan),
            targets,
        };
        sound("advice", &(suggest::week(&facts), suggest::day(&facts)));
    }
    for question in ask::EXAMPLES {
        sound(question, &ask::answer(question, all, today, Units::Metric));
    }
    for _ in 0..60 {
        let count = 2 + c.below(7);
        let question: Vec<&str> = (0..count).map(|_| WORDS[c.below(WORDS.len() as u64) as usize]).collect();
        let question = question.join(" ");
        let told = catch_unwind(AssertUnwindSafe(|| {
            sound(&question, &ask::answer(&question, all, today, Units::Imperial));
        }));
        assert!(told.is_ok(), "asked: {question}");
    }
}

#[test]
fn odd_histories_have_real_numbers() {
    let mut c = Chance(11);
    for round in 0..120 {
        let today = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + Days::new(c.below(1200));
        let all = history(&mut c, today);
        let done = catch_unwind(AssertUnwindSafe(|| look_back(&all, today, &mut c)));
        assert!(done.is_ok(), "round {round}: {} activities, today {today}", all.len());
    }
}
