// SPDX-License-Identifier: Apache-2.0
//! A made-up athlete with sixteen months of made-up training in a made-up place, for the sample
//! mode of the app, for tests and for demos. The place lies in the open South Atlantic, where
//! nobody lives. The same seed and end day always give the same history.

mod body;
mod world;

pub use world::{height, HOME};

use crate::{
    athlete::Athlete,
    plan::{self, Aim, Kind, Level, Plan, Session, Setup, Targets},
};
use body::{Mover, Pace};
use chrono::{Datelike, Days, NaiveDate, Weekday};
use paceborne_core::{
    splits::{calories, Body},
    sport::Sport,
    track::{summarize, Activity, Point},
    workout::StepKind,
};
use paceborne_words::say;
use world::Route;

pub const NAME: &str = "Robin Vale";
/// What every sample activity names as its source, so that a screen can label it.
pub const SOURCE: &str = "sample";
/// Days of history before the end.
pub const DAYS: u64 = 485;
/// The local time of the place in minutes east of UTC.
pub const OFFSET_MIN: i32 = -60;

/// How the athlete is at the end of the history.
pub fn athlete() -> Athlete {
    Athlete {
        age: Some(41.0),
        male: 1.0,
        weight_kg: Some(76.0),
        rest_heart: Some(54.0),
        max_heart: Some(182.0),
        threshold_heart: None,
        threshold_speed: Some(crate::race::threshold_speed(index(0.0))),
        threshold_power: Some(THRESHOLD_POWER),
        own_heart: None,
        ..Athlete::default()
    }
}

const THRESHOLD_POWER: f64 = 232.0;

/// The running index by days before the end: slow growth, a dip after an illness.
fn index(before: f64) -> f64 {
    const TURNS: &[(f64, f64)] =
        &[(485.0, 35.5), (330.0, 40.0), (262.0, 39.6), (248.0, 36.8), (125.0, 41.8), (65.0, 41.4), (0.0, 43.2)];
    let i = TURNS.partition_point(|t| t.0 > before).clamp(1, TURNS.len() - 1);
    let (a, b) = (TURNS[i - 1], TURNS[i]);
    let part = ((a.0 - before) / (a.0 - b.0)).clamp(0.0, 1.0);
    a.1 + (b.1 - a.1) * part
}

/// A small generator of chance (SplitMix64).
#[derive(Clone)]
pub(crate) struct Chance(u64);

impl Chance {
    fn new(parts: &[u64]) -> Chance {
        let mut c = Chance(0x9e37_79b9);
        for p in parts {
            c.0 = c.0.rotate_left(17) ^ p.wrapping_mul(0xff51_afd7_ed55_8ccd);
            c.next();
        }
        c
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// 0 to 1.
    pub fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.part()
    }

    /// Around zero, mostly within one.
    pub fn bell(&mut self) -> f64 {
        (0..6).map(|_| self.part()).sum::<f64>() - 3.0
    }

    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[(self.next() % list.len() as u64) as usize]
    }
}

/// The plans that made up the history, one after the other. The last one is still going on.
fn plans(end: NaiveDate) -> Vec<Plan> {
    let ago = |days: u64| end - Days::new(days);
    let sunday = |d: NaiveDate| d + Days::new(u64::from(6 - d.weekday().num_days_from_monday()));
    let make = |aim, start, race_day, days_per_week, weekly, longest, before: f64| {
        plan::build(&Setup {
            aim,
            start,
            race_day,
            days_per_week,
            long_day: Weekday::Sun,
            free_days: vec![],
            level: Level { weekly, longest },
            targets: Targets { index: Some(index(before).round()), athlete: athlete() },
        })
    };
    let marathon = end + Days::new(42);
    vec![
        make(Aim::Base, ago(DAYS), None, 3, 75.0, 35.0, 485.0),
        make(Aim::Ten, ago(DAYS - 56), Some(sunday(ago(333))), 4, 130.0, 55.0, 420.0),
        make(Aim::Base, sunday(ago(333)) + Days::new(3), None, 3, 150.0, 60.0, 330.0),
        make(Aim::GetBack, ago(250), None, 3, 170.0, 40.0, 248.0),
        make(Aim::Half, ago(214), Some(sunday(ago(128))), 4, 150.0, 60.0, 210.0),
        make(Aim::RideForty, sunday(ago(128)) + Days::new(5), None, 3, 150.0, 90.0, 125.0),
        make(Aim::Marathon, ago(65), Some(sunday(marathon)), 4, 200.0, 80.0, 65.0),
    ]
}

/// The plan that the athlete follows at the end, not yet compared with the history.
pub fn plan(end: NaiveDate) -> Plan {
    plans(end).pop().unwrap_or_else(|| unreachable!("the list is fixed"))
}

/// One thing that was done.
struct Outing {
    day: NaiveDate,
    what: What,
}

enum What {
    Planned(Box<Session>),
    /// Five kilometres as fast as possible, every few weeks.
    Trial,
    Ride,
    Walk,
    Hike,
    Strength,
    Yoga,
}

fn outings(seed: u64, end: NaiveDate) -> Vec<Outing> {
    let begin = end - Days::new(DAYS);
    let plans = plans(end);
    let ill = (end - Days::new(262))..=(end - Days::new(251));
    let mut out = Vec::new();
    let mut last_trial = begin;
    for day in begin.iter_days().take_while(|d| *d <= end) {
        let mut c = Chance::new(&[seed, day.num_days_from_ce() as u64, 1]);
        if ill.contains(&day) {
            continue;
        }
        let session = plans.iter().enumerate().find_map(|(i, p)| {
            // A plan ends when the next one begins.
            let over = plans.get(i + 1).is_some_and(|n| n.sessions[0].day <= day);
            p.on(day).next().filter(|_| !over).cloned()
        });
        // Dark and wet months cost more sessions.
        let lazy = if (5..=8).contains(&day.month()) { 0.17 } else { 0.07 };
        match session {
            Some(s) if s.kind == Kind::Event || c.part() > lazy => {
                let trial = s.kind.is_hard() && !s.sport.is_ride() && (day - last_trial).num_days() > 38;
                if trial {
                    last_trial = day;
                    out.push(Outing { day, what: What::Trial });
                } else {
                    out.push(Outing { day, what: What::Planned(Box::new(s)) });
                }
            }
            Some(_) => {}
            None => {
                let summer = !(5..=8).contains(&day.month());
                let weekend = matches!(day.weekday(), Weekday::Sat | Weekday::Sun);
                let what = match c.part() {
                    p if weekend && summer && p < 0.42 => Some(What::Ride),
                    p if weekend && p < 0.52 => Some(What::Hike),
                    p if !weekend && p < 0.24 => Some(What::Strength),
                    p if !weekend && p < 0.36 => Some(What::Yoga),
                    p if p < 0.60 => Some(What::Walk),
                    _ => None,
                };
                out.extend(what.map(|what| Outing { day, what }));
            }
        }
    }
    out
}

/// The whole history, oldest first. Points are made while the iterator goes on, so that not all of
/// them have to be in memory.
pub fn history(seed: u64, end: NaiveDate) -> impl Iterator<Item = (Activity, Vec<Point>)> {
    let routes = world::routes();
    outings(seed, end).into_iter().enumerate().map(move |(n, o)| record(seed, end, n, &o, &routes))
}

fn record(seed: u64, end: NaiveDate, n: usize, o: &Outing, routes: &[Route]) -> (Activity, Vec<Point>) {
    let mut c = Chance::new(&[seed, o.day.num_days_from_ce() as u64, 2]);
    let index = index((end - o.day).num_days() as f64) * (1.0 + c.bell() * 0.008);
    let mut a = Activity {
        id: format!("sample-{seed:x}-{n:04}"),
        source: SOURCE.into(),
        origin: "Sample data".into(),
        offset_min: OFFSET_MIN,
        start_ms: start_ms(o, &mut c),
        ..Activity::default()
    };
    let mut points = Vec::new();
    match &o.what {
        What::Planned(s) => planned(&mut a, &mut points, s, index, routes, &mut c),
        What::Trial => {
            let route = world::find(routes, "Harbour 5 km");
            (a.sport, a.name, a.race) = (Sport::Run, route.name.into(), true);
            a.gear = Some("Blue road shoes".into());
            a.felt = Some(9);
            points = Mover::new(index, &mut c).race(route, 5000.0);
        }
        What::Ride => {
            let route = world::pick(routes, Sport::Ride, c.between(24_000.0, 62_000.0));
            (a.sport, a.name) = (Sport::Ride, route.name.into());
            a.gear = Some("Grey road bike".into());
            points = Mover::new(index, &mut c).ride(route, &[(Pace::Easy, route.meters() / 7.0)]);
        }
        What::Walk | What::Hike => {
            let hike = matches!(o.what, What::Hike);
            a.sport = if hike { Sport::Hike } else { Sport::Walk };
            let route = world::pick(routes, a.sport, if hike { 9500.0 } else { c.between(2500.0, 5000.0) });
            a.name = if hike { route.name.into() } else { String::new() };
            points = Mover::new(index, &mut c).walk(route, if hike { 1.25 } else { 1.45 });
        }
        What::Strength | What::Yoga => {
            let strength = matches!(o.what, What::Strength);
            a.sport = if strength { Sport::Strength } else { Sport::Yoga };
            a.felt = Some(if strength { 5 } else { 2 });
            let minutes = c.between(20.0, 42.0).round();
            points = Mover::new(index, &mut c).indoors(minutes * 60.0, if strength { 0.42 } else { 0.18 });
        }
    }
    a.summary = summarize(&points);
    let body = Body { weight_kg: 76.0, age: Some(41.0), male: 1.0 };
    let s = &mut a.summary;
    s.kcal = Some(calories(a.sport, s.moving_s, s.avg_speed, s.avg_heart, body).round());
    if a.sport.has_steps() {
        s.steps = s.avg_cadence.map(|c| (c * s.moving_s / 60.0).round() as u32);
    }
    if a.laps.is_empty() && (a.sport.is_run() || a.sport.is_ride()) {
        a.laps = body::laps_every(&points, if a.sport.is_ride() { 5000.0 } else { 1000.0 });
    }
    (a, points)
}

fn start_ms(o: &Outing, c: &mut Chance) -> i64 {
    let long = matches!(&o.what, What::Planned(s) if s.kind.is_long());
    let early = c.part() < 0.45;
    let hour = match &o.what {
        What::Planned(s) if s.kind == Kind::Event => 9.5,
        What::Trial => 9.0,
        What::Ride | What::Hike => c.between(8.5, 11.0),
        What::Walk => c.between(17.5, 20.0),
        _ if long => c.between(7.8, 9.6),
        _ if early => c.between(6.2, 7.2),
        _ => c.between(17.2, 18.8),
    };
    let local = o.day.and_hms_opt(0, 0, 0).map_or(0, |t| t.and_utc().timestamp());
    (local + (hour * 3600.0) as i64 - i64::from(OFFSET_MIN) * 60) * 1000
}

fn planned(a: &mut Activity, points: &mut Vec<Point>, s: &Session, index: f64, routes: &[Route], c: &mut Chance) {
    a.sport = s.sport;
    a.gear = Some(if s.sport.is_ride() { "Grey road bike" } else { "Blue road shoes" }.into());
    let mut mover = Mover::new(index, c);
    if s.kind == Kind::Event {
        let (name, meters) = match s.minutes {
            m if s.sport.is_ride() => ("Causeway 40 km", if m > 0.0 { 40_000.0 } else { 0.0 }),
            m if m < 70.0 => ("Saltmarsh 10 km", 10_000.0),
            m if m < 150.0 => ("Kelp Bay Half Marathon", crate::race::HALF),
            _ => ("Cape Marathon", crate::race::MARATHON),
        };
        let route = world::find(routes, name);
        (a.name, a.race, a.felt) = (name.into(), true, Some(9));
        *points = if s.sport.is_ride() {
            mover.ride(route, &[(Pace::Brisk, meters / 8.8)])
        } else {
            mover.race(route, meters)
        };
        return;
    }
    let steps: Vec<(Pace, f64, String)> = s
        .workout
        .steps()
        .iter()
        .map(|p| {
            let seconds = match p.step.length {
                paceborne_core::workout::Length::Seconds(s) => s,
                _ => 600.0,
            };
            (Pace::of(s.kind, p.step.kind), seconds, p.label())
        })
        .collect();
    let plain: Vec<(Pace, f64)> = steps.iter().map(|(p, s, _)| (*p, *s)).collect();
    if s.sport.is_ride() {
        let route = world::pick(routes, Sport::Ride, s.minutes * 60.0 * 7.2);
        *points = mover.ride(route, &plain);
        a.name = if s.kind.is_long() { route.name.into() } else { s.workout.name.clone() };
    } else {
        let meters = plain.iter().map(|(p, s)| mover.flat_speed(*p) * s).sum();
        let route = match s.kind {
            Kind::Hills => world::find(routes, "High moor"),
            Kind::Intervals => world::find(routes, "Stadium"),
            _ => world::pick(routes, Sport::Run, meters),
        };
        // A loop is run to its end, a little earlier or later than planned.
        let whole = matches!(s.kind, Kind::Easy | Kind::Long) && (route.meters() / meters - 1.0).abs() < 0.13;
        *points = mover.run(route, &plain, whole);
        a.name = match s.kind {
            Kind::Long => say!("Long run, {}", route.name),
            Kind::Easy | Kind::Strides if whole => route.name.into(),
            Kind::Easy => String::new(),
            _ => s.workout.name.clone(),
        };
    }
    if s.kind.is_hard() {
        a.laps = body::laps_of_steps(points, steps.iter().map(|(_, s, l)| (*s, l.as_str())));
    }
    if c.part() < 0.6 {
        let base = if s.kind.is_hard() { 7 } else { 3 + u8::from(s.kind.is_long()) };
        a.felt = Some(base + (c.part() * 2.0) as u8);
    }
    if c.part() < 0.16 {
        a.note = c
            .pick(&[
                "Windy on the way back.",
                "Legs felt heavy at first, better after 20 minutes.",
                "Lovely light over the water.",
                "Rain, but not cold.",
                "Met two seals at the slipway.",
                "Held back on purpose.",
                "New socks. Good socks.",
            ])
            .into();
    }
}

impl Pace {
    fn of(kind: Kind, step: StepKind) -> Pace {
        match (step, kind) {
            (StepKind::WarmUp, _) => Pace::Easy,
            (StepKind::CoolDown, _) => Pace::Slow,
            (StepKind::Recover | StepKind::Walk, Kind::LongPace) => Pace::Easy,
            (StepKind::Recover | StepKind::Walk, _) => Pace::Slow,
            (StepKind::Work, Kind::Tempo) => Pace::Brisk,
            (StepKind::Work, Kind::EventPace | Kind::LongPace) => Pace::Steady,
            (StepKind::Work, Kind::Intervals | Kind::Hills) => Pace::Hard,
            (StepKind::Work, Kind::Strides) => Pace::Quick,
            (StepKind::Work, _) => Pace::Easy,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        best::{marks, Kind as Record, Records},
        courses, day_of, effort, fitness,
        plan::{adapt, Finished, State, Status},
        race::{predict, Shown},
        tests::day,
        totals::{by_period, week_streak, Entry, Period},
        vo2,
    };

    fn all() -> Vec<(Activity, Vec<Point>)> {
        history(7, day("2026-12-20")).collect()
    }

    #[test]
    fn the_history_is_plausible() {
        let list = all();
        let end = day("2026-12-20");
        assert!((230..420).contains(&list.len()), "{}", list.len());
        assert!(list.windows(2).all(|w| w[0].0.start_ms < w[1].0.start_ms));
        for (a, points) in &list {
            let what = format!("{} {} {}", day_of(a), a.sport.name(), a.name);
            assert!((end - Days::new(DAYS)..=end).contains(&day_of(a)), "{what}");
            assert_eq!(a.source, SOURCE);
            let s = &a.summary;
            assert!(s.moving_s > 600.0 && s.elapsed_s >= s.moving_s - 1.0, "{what} {s:?}");
            assert!((70.0..182.0).contains(&s.avg_heart.unwrap()), "{what} {s:?}");
            if a.sport.is_run() {
                assert!((2.0..4.4).contains(&s.avg_speed.unwrap()), "{what} {:?}", s.avg_speed);
                assert!((150.0..190.0).contains(&s.avg_cadence.unwrap()), "{what} {:?}", s.avg_cadence);
            }
            if a.sport.is_ride() {
                assert!((5.0..11.0).contains(&s.avg_speed.unwrap()), "{what} {:?}", s.avg_speed);
                assert!((90.0..240.0).contains(&s.avg_power.unwrap()), "{what} {:?}", s.avg_power);
            }
            for p in points.iter().filter_map(|p| p.pos) {
                assert!(p.distance(HOME) < 60_000.0, "{what}");
            }
            assert!(points.windows(2).all(|w| w[0].t < w[1].t && w[0].dist <= w[1].dist), "{what}");
        }
        let count = |f: fn(&Activity) -> bool| list.iter().filter(|(a, _)| f(a)).count();
        assert!(count(|a| a.race) >= 5 && count(|a| a.sport.is_ride()) >= 25 && count(|a| a.sport.is_run()) >= 130);
        let gap = list.windows(2).map(|w| (day_of(&w[1].0) - day_of(&w[0].0)).num_days()).max().unwrap();
        assert!((11..=16).contains(&gap), "the illness: {gap}");
    }

    #[test]
    fn the_same_seed_gives_the_same() {
        let end = day("2026-12-20");
        let some = |seed| history(seed, end).take(12).collect::<Vec<_>>();
        assert!(some(3) == some(3));
        assert!(some(3) != some(4));
    }

    #[test]
    fn everything_works_on_it() {
        let end = day("2026-12-20");
        let me = athlete();
        let mut entries = Vec::new();
        let mut records = Records::default();
        let mut shown = Vec::new();
        let mut loads = fitness::Loads::new();
        let mut shapes = Vec::new();
        let mut runs = Vec::new();
        for (a, points) in history(7, end) {
            let on = day_of(&a);
            let e = effort::score(&me, a.sport, a.summary.moving_s, a.felt, &points).unwrap();
            assert!((1.0..320.0).contains(&e.score), "{} {:?}", a.title(), e);
            *loads.entry(on).or_default() += e.score;
            entries.push(Entry::of(&a, Some(e.score), 0.0));
            for m in marks(&a.id, on, a.sport, &points) {
                if let Record::RunTime(d) = m.kind {
                    shown.push(Shown { meters: f64::from(d), seconds: m.value, day: on, race: a.race });
                }
                records.add(m);
            }
            shapes.push(courses::shape(&points));
            runs.extend(vo2::estimate(&me, a.sport, &points).map(|e| (on, e)));
        }
        let five = records.best(&Record::RunTime(5000))[0].value / 60.0;
        assert!((20.5..25.0).contains(&five), "{five}");
        let half = predict(&shown, crate::race::HALF, end).unwrap();
        assert!((95.0..112.0).contains(&(half.likely / 60.0)), "{half:?}");
        let fit = fitness::curve(&loads, &fitness::Loads::new(), end - Days::new(300), end, end);
        assert!((18.0..75.0).contains(&fit[300].fitness), "{:?}", fit[300]);
        let least = fit.iter().min_by(|a, b| a.fitness.total_cmp(&b.fitness)).unwrap();
        assert!((230..=262).contains(&(end - least.day).num_days()), "lowest after the illness: {}", least.day);
        let groups = courses::groups(&shapes);
        assert!(groups.len() >= 5 && groups[0].len() >= 8, "{:?}", groups.iter().map(Vec::len).collect::<Vec<_>>());
        let vo2 = vo2::current(&runs, end).unwrap();
        assert!((40.0..55.0).contains(&vo2), "{vo2}");
        assert_eq!(by_period(&entries, Period::Week, Weekday::Mon, end).len(), 70);
        assert!(week_streak(&entries, Weekday::Mon, end).longest > 20);
    }

    #[test]
    fn the_plan_goes_with_the_history() {
        let end = day("2026-12-20");
        let mut plan = plan(end);
        let done: Vec<Finished> = history(7, end).map(|(a, _)| Finished::from(&Entry::of(&a, None, 0.0))).collect();
        adapt(&mut plan, &done, &Status { today: end, ..Status::default() });
        let (kept, all) = plan.kept(end);
        assert!(kept * 10 >= all * 8 && all > 25, "{kept} of {all}");
        assert!(plan.sessions.iter().any(|s| s.state == State::Missed));
        assert!(plan.next(end).is_some() && plan.end() > end + Days::new(35));
    }
}
