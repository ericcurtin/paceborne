// SPDX-License-Identifier: Apache-2.0
//! FIT files of watches and bike computers. The decoder and encoder are our own, made from public
//! descriptions of the protocol. They know the messages and fields that are used here.

mod decode;
mod encode;

pub use decode::{checksum, is_fit, messages, Message, Value};
pub use encode::{write, write_course, write_workout};

use crate::{
    course::{Course, Cue, Turn},
    damaged,
    raw::{Build, Raw, RawLap},
    reading::{Kind, Reading, Sleep, Stage, StageKind},
    time, Error, Found, Result,
};
use paceborne_core::{geo::Pos, sport::Sport, track::Summary};

/// Seconds from 1970 to the last day of 1989, where the times of these files begin.
pub(crate) const EPOCH: i64 = 631_065_600;
const SOURCE: &str = "fit";

/// Main and sub number of a sport.
const SPORTS: &[(Sport, u8, u8)] = &[
    (Sport::Run, 1, 0),
    (Sport::Walk, 11, 0),
    (Sport::Hike, 17, 0),
    (Sport::Ride, 2, 0),
    (Sport::Treadmill, 1, 1),
    (Sport::TreadmillWalk, 11, 27),
    (Sport::TrailRun, 1, 3),
    (Sport::TrackRun, 1, 4),
    (Sport::IndoorRide, 2, 6),
    (Sport::GravelRide, 2, 46),
    (Sport::MountainBike, 2, 8),
    (Sport::EBike, 21, 28),
    (Sport::Handcycle, 2, 12),
    (Sport::PoolSwim, 5, 17),
    (Sport::OpenSwim, 5, 18),
    (Sport::Row, 15, 0),
    (Sport::IndoorRow, 15, 14),
    (Sport::Kayak, 41, 0),
    (Sport::Paddleboard, 37, 0),
    (Sport::Surf, 38, 0),
    (Sport::Windsurf, 43, 0),
    (Sport::Kitesurf, 44, 0),
    (Sport::Sail, 32, 0),
    (Sport::AlpineSki, 13, 0),
    (Sport::TourSki, 13, 37),
    (Sport::NordicSki, 12, 0),
    (Sport::Snowboard, 14, 0),
    (Sport::Snowshoe, 35, 0),
    (Sport::IceSkate, 33, 0),
    (Sport::InlineSkate, 30, 0),
    (Sport::Elliptical, 4, 15),
    (Sport::Stairs, 4, 16),
    (Sport::Strength, 10, 20),
    (Sport::Yoga, 10, 43),
    (Sport::Pilates, 10, 44),
    (Sport::Stretch, 10, 19),
    (Sport::Boxing, 47, 0),
    (Sport::Climb, 31, 0),
    (Sport::Football, 7, 0),
    (Sport::Basketball, 6, 0),
    (Sport::Tennis, 8, 0),
    (Sport::Golf, 25, 0),
    (Sport::Hiit, 62, 0),
    (Sport::Hybrid, 62, 0),
    (Sport::Other, 0, 0),
];

pub(crate) fn sport_numbers(sport: Sport) -> (u8, u8) {
    SPORTS.iter().find(|(s, ..)| *s == sport).map_or((0, 0), |(_, a, b)| (*a, *b))
}

pub(crate) fn sport_of(main: Option<i64>, sub: Option<i64>) -> Sport {
    let (main, sub) = (main.unwrap_or(0), sub.unwrap_or(0));
    let find = |a: i64, b: i64| SPORTS.iter().find(|(_, x, y)| (i64::from(*x), i64::from(*y)) == (a, b)).map(|s| s.0);
    match (main, sub) {
        (1, 45) => Sport::Treadmill,
        (2, 5 | 58) => Sport::IndoorRide,
        (2, 28 | 47) => Sport::EBike,
        (2, 9 | 29) => Sport::MountainBike,
        (1, 58) => Sport::Treadmill,
        (4, 1) => Sport::Treadmill,
        (4, 14) => Sport::IndoorRow,
        (4, 6 | 5) => Sport::IndoorRide,
        (10 | 4, 26) => Sport::Hiit,
        (19, _) => Sport::Kayak,
        (16, _) => Sport::Hike,
        (9, _) => Sport::Football,
        (5, _) if sub != 18 => Sport::PoolSwim,
        _ => find(main, sub).or_else(|| find(main, 0)).unwrap_or(Sport::Other),
    }
}

fn maker(number: i64) -> &'static str {
    match number {
        1 => "Garmin",
        15 => "Dynastream",
        23 => "Suunto",
        32 => "Wahoo",
        69 => "Stages",
        70 => "Sigma",
        89 => "Tacx",
        107 => "Magene",
        123 => "Polar",
        258 => "Lezyne",
        260 => "Zwift",
        265 => "Another app",
        267 => "Bryton",
        289 => "Hammerhead",
        _ => "",
    }
}

fn when(m: &Message, field: u8) -> Option<i64> {
    // Small numbers are seconds since the device was switched on and no real time.
    m.whole(field).filter(|t| *t >= 0x1000_0000).map(|t| (t + EPOCH) * 1000)
}

fn pos(m: &Message, lat: u8, lon: u8) -> Option<Pos> {
    let turn = 180.0 / 2_147_483_648.0;
    let p = Pos::new(m.number(lat, 1.0)? * turn, m.number(lon, 1.0)? * turn);
    p.is_valid().then_some(p)
}

fn first(m: &Message, fields: &[(u8, f64)]) -> Option<f64> {
    fields.iter().find_map(|(f, scale)| m.number(*f, *scale))
}

pub fn read(data: &[u8]) -> Result<Found> {
    let (list, problem) = messages(data)?;
    let mut found = Found::default();
    let of = |n: u16| list.iter().filter(move |m| m.number == n);
    let head = of(0).next();
    let kind = head.and_then(|m| m.whole(0));
    let origin = head.map_or("", |m| m.text(8).unwrap_or(maker(m.whole(1).unwrap_or(0))));
    match kind {
        Some(6) => found.courses.extend(course(&list)),
        // A planned workout holds nothing that happened.
        Some(5) => return Err(Error::Empty),
        _ => activities(&list, origin, &mut found),
    }
    readings(&list, origin, &mut found);
    found.problems.extend(problem.clone());
    if found.is_empty() {
        return Err(problem.map_or(Error::Empty, damaged_text));
    }
    Ok(found)
}

fn damaged_text(why: String) -> Error {
    damaged(why.trim_start_matches("the file is damaged: "))
}

fn record(m: &Message) -> Option<Raw> {
    let cadence = m.number(4, 1.0).map(|c| c + m.number(53, 128.0).unwrap_or(0.0));
    Some(Raw {
        ms: when(m, 253)?,
        pos: pos(m, 0, 1),
        alt: first(m, &[(78, 5.0), (2, 5.0)]).map(|a| a - 500.0),
        dist: m.number(5, 100.0),
        speed: first(m, &[(73, 1000.0), (6, 1000.0)]),
        heart: m.number(3, 1.0),
        cadence,
        power: m.number(7, 1.0),
        temp: m.number(13, 1.0),
        gap: false,
    })
}

fn lap(m: &Message) -> Option<RawLap> {
    let from_ms = when(m, 2)?;
    let long = m.number(7, 1000.0).map(|s| (s * 1000.0) as i64);
    Some(RawLap {
        from_ms,
        to_ms: long.map(|l| from_ms + l),
        by_hand: m.whole(24) == Some(0),
        label: String::new(),
        moving_s: m.number(8, 1000.0),
        meters: m.number(9, 100.0),
        ascent: m.number(21, 1.0),
        avg_heart: m.number(15, 1.0),
        avg_power: m.number(19, 1.0),
    })
}

fn said(m: &Message) -> Summary {
    Summary {
        meters: m.number(9, 100.0).unwrap_or(0.0),
        moving_s: first(m, &[(59, 1000.0), (8, 1000.0)]).unwrap_or(0.0),
        elapsed_s: m.number(7, 1000.0).unwrap_or(0.0),
        ascent: m.number(22, 1.0),
        descent: m.number(23, 1.0),
        max_speed: first(m, &[(125, 1000.0), (15, 1000.0)]),
        avg_heart: m.number(16, 1.0),
        max_heart: m.number(17, 1.0),
        avg_power: m.number(20, 1.0),
        max_power: m.number(21, 1.0),
        kcal: m.number(11, 1.0),
        ..Summary::default()
    }
}

fn activities(list: &[Message], origin: &str, found: &mut Found) {
    // Whether the timer stands still changes with events, and the order in the file counts.
    let mut raws = Vec::new();
    let mut stopped: Option<i64> = None;
    let mut again = false;
    for m in list {
        match m.number {
            21 if m.whole(0) == Some(0) => match m.whole(1) {
                Some(0) => (again, stopped) = (again || stopped.is_some(), None),
                Some(1 | 4 | 8 | 9) => stopped = when(m, 253).or(stopped),
                _ => {}
            },
            20 => {
                if let Some(mut r) = record(m) {
                    // The last sample before a stop may stand after it.
                    r.gap = (again || stopped.is_some_and(|t| r.ms > t)) && !raws.is_empty();
                    again = false;
                    raws.push(r);
                }
            }
            _ => {}
        }
    }
    let offset = list.iter().find(|m| m.number == 34).and_then(|m| {
        let minutes = (m.whole(5)? - m.whole(253)?) as f64 / 60.0;
        (minutes.abs() <= 900.0).then(|| (minutes / 15.0).round() as i32 * 15)
    });
    let laps: Vec<RawLap> = list.iter().filter(|m| m.number == 19).filter_map(lap).collect();
    let sessions: Vec<&Message> = list.iter().filter(|m| m.number == 18 && when(m, 2).is_some()).collect();
    let common = |sport, start: Option<i64>| Build {
        sport,
        origin: origin.into(),
        start_ms: start,
        offset_min: offset,
        ..Build::default()
    };
    if sessions.is_empty() {
        // The file was not finished, so the kind of sport may stand alone.
        let named = list.iter().find(|m| m.number == 12);
        let sport = named.map_or(Sport::Other, |m| sport_of(m.whole(0), m.whole(1)));
        if raws.len() > 1 {
            found.recordings.extend(Build { raws, laps, ..common(sport, None) }.finish());
        }
        return;
    }
    let only = sessions.len() == 1;
    for m in sessions {
        let start = when(m, 2).unwrap_or(0);
        let end = start + (m.number(7, 1000.0).unwrap_or(0.0) * 1000.0) as i64;
        let inside = |ms: i64| only || (start..end).contains(&ms);
        // Parts of a triathlon have number 3 for the change between them.
        if m.whole(5) == Some(3) {
            continue;
        }
        let mut mine: Vec<Raw> = raws.iter().copied().filter(|r| inside(r.ms)).collect();
        if let (false, Some(before)) = (only, mine.first().and_then(|r| r.dist)) {
            mine.iter_mut().for_each(|r| r.dist = r.dist.map(|d| d - before));
        }
        if mine.iter().all(|r| r.dist.is_none_or(|d| d == 0.0) && r.pos.is_none()) {
            mine.extend(lengths(list, m, &inside));
        }
        let build = Build {
            raws: mine,
            laps: laps.iter().filter(|l| inside(l.from_ms)).cloned().collect(),
            said: said(m),
            ..common(sport_of(m.whole(5), m.whole(6)), Some(start))
        };
        found.recordings.extend(build.finish());
    }
}

/// The lengths of a pool swim, each as one sample at its end.
fn lengths(list: &[Message], session: &Message, inside: &impl Fn(i64) -> bool) -> Vec<Raw> {
    let Some(pool) = session.number(44, 100.0).filter(|p| (5.0..200.0).contains(p)) else { return Vec::new() };
    let mut dist = 0.0;
    let mut out = Vec::new();
    for m in list.iter().filter(|m| m.number == 101) {
        let Some(start) = when(m, 2).filter(|ms| inside(*ms)) else { continue };
        let ms = start + (m.number(3, 1000.0).unwrap_or(0.0) * 1000.0) as i64;
        // Kind 1 is swimming, 0 is a rest at the wall.
        if m.whole(12) == Some(1) {
            dist += pool;
        }
        if out.is_empty() {
            out.push(Raw { ms: start, dist: Some(0.0), ..Raw::default() });
        }
        out.push(Raw {
            ms,
            dist: Some(dist),
            cadence: m.number(9, 1.0),
            gap: m.whole(12) == Some(0),
            ..Raw::default()
        });
    }
    out
}

fn turn_of(number: i64) -> Turn {
    match number {
        1 | 10..=14 => Turn::Summit,
        2 => Turn::Valley,
        3 => Turn::Water,
        4 => Turn::Food,
        5 => Turn::Danger,
        6 | 16 => Turn::Left,
        7 | 17 => Turn::Right,
        8 | 18 => Turn::Straight,
        9 => Turn::FirstAid,
        15 => Turn::Sprint,
        19 => Turn::SlightLeft,
        20 => Turn::SharpLeft,
        21 => Turn::SlightRight,
        22 => Turn::SharpRight,
        23 => Turn::UTurn,
        _ => Turn::Note,
    }
}

fn course(list: &[Message]) -> Option<Course> {
    let head = list.iter().find(|m| m.number == 31);
    let ways = list.iter().filter(|m| m.number == 20).filter_map(|m| {
        let alt = first(m, &[(78, 5.0), (2, 5.0)]).map(|a| (a - 500.0) as f32);
        Some((pos(m, 0, 1)?, alt))
    });
    let name = head.and_then(|m| m.text(5)).unwrap_or("");
    let sport = head.map_or(Sport::Ride, |m| sport_of(m.whole(4), m.whole(7)));
    let mut course = Course::new(name, sport, ways);
    for m in list.iter().filter(|m| m.number == 32) {
        if let Some(pos) = pos(m, 2, 3) {
            let turn = turn_of(m.whole(5).unwrap_or(0));
            course.add_cue(Cue { pos, turn, name: m.text(6).unwrap_or("").into(), ..Cue::default() });
        }
    }
    (course.places.len() > 1).then_some(course)
}

/// Daily values from the monitoring files of watches and from scales.
fn readings(list: &[Message], origin: &str, found: &mut Found) {
    let mut clock = 0i64;
    let mut stages: Vec<(i64, StageKind)> = Vec::new();
    let mut steps = Vec::new();
    let mut counts = [(0i64, 0i64); 2];
    let mut add = |kind, ms: i64, value: Option<f64>| {
        let r = value.and_then(|v| Reading::new(kind, ms, ms, v, SOURCE));
        found.readings.extend(r.map(|r| r.from(origin)));
    };
    for m in list {
        clock = m.whole(253).unwrap_or(clock);
        let ms = (clock + EPOCH) * 1000;
        match m.number {
            30 => {
                add(Kind::Weight, ms, m.number(0, 100.0));
                add(Kind::BodyFat, ms, m.number(1, 100.0));
            }
            55 => {
                // The time is given by its last sixteen bits.
                let short = m.whole(26).map(|low| clock + ((low - (clock & 0xffff)) & 0xffff));
                let ms = short.map_or(ms, |t| (t + EPOCH) * 1000);
                add(Kind::HeartRate, ms, m.number(27, 1.0));
                // Walking is kind 6, running 1, also in the low bits of field 24. Both count up from midnight. Sums of a whole day
                // have a length in field 29 and come on top.
                let named = m.whole(5).or(m.whole(24).map(|v| v & 0x1f));
                let kind = named.and_then(|k| [6, 1].iter().position(|n| *n == k));
                if let (Some(k), Some(count), None) = (kind, m.whole(3), m.whole(29)) {
                    let (last, before) = counts[k];
                    let from = if last == 0 || ms - last > 3_600_000 { ms - 60_000 } else { last };
                    let new = if count >= before { count - before } else { count };
                    if new > 0 {
                        steps.extend(Reading::new(Kind::Steps, from.min(ms), ms, new as f64, SOURCE));
                    }
                    counts[k] = (ms, count);
                }
            }
            211 => add(Kind::RestingHeart, ms, first(m, &[(1, 1.0), (0, 1.0)])),
            227 => {
                let at = when(m, 1).unwrap_or(ms);
                add(Kind::Stress, at, m.number(0, 1.0));
            }
            269 => add(Kind::Oxygen, ms, m.number(0, 1.0)),
            297 => add(Kind::Breathing, ms, m.number(0, 100.0)),
            370 => add(Kind::HeartVariability, ms, m.number(1, 128.0)),
            275 => {
                let kind = match m.whole(0) {
                    Some(1) => Some(StageKind::Awake),
                    Some(2) => Some(StageKind::Light),
                    Some(3) => Some(StageKind::Deep),
                    Some(4) => Some(StageKind::Rem),
                    _ => None,
                };
                stages.extend(kind.map(|k| (ms, k)));
            }
            _ => {}
        }
    }
    found.readings.extend(steps.into_iter().map(|r| r.from(origin)));
    found.sleeps.extend(night(&stages, origin));
}

/// Each entry names the stage of the minute that ends with it.
fn night(stages: &[(i64, StageKind)], origin: &str) -> Option<Sleep> {
    let (first, last) = (stages.first()?, stages.last()?);
    let mut out: Vec<Stage> = Vec::new();
    let mut from = first.0 - 60_000;
    for (ms, kind) in stages {
        match out.last_mut() {
            Some(s) if s.kind == *kind => s.end_ms = *ms,
            _ => out.push(Stage { kind: *kind, start_ms: from, end_ms: *ms }),
        }
        from = *ms;
    }
    let mut sleep = Sleep::new(first.0 - 60_000, last.0, out, SOURCE)?;
    sleep.origin = origin.into();
    time::is_sane(sleep.start_ms).then_some(sleep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{course, raw};
    use paceborne_core::workout::{Goal, Length, Part, Step, StepKind, Workout};

    #[test]
    fn an_activity_comes_back() {
        let mut r = raw::tests::sample();
        r.activity.offset_min = 330;
        r.activity.laps[1].by_hand = true;
        let found = read(&write(&r)).unwrap();
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        let back = &found.recordings[0];
        let (a, b) = (&r.activity, &back.activity);
        assert_eq!((a.sport, a.start_ms, a.offset_min), (b.sport, b.start_ms, b.offset_min));
        assert_eq!((b.summary.meters, b.summary.elapsed_s, b.summary.moving_s), (2700.0, 960.0, 899.0));
        assert_eq!(b.origin, "Paceborne");
        assert_eq!(a.laps.len(), b.laps.len());
        for (x, y) in a.laps.iter().zip(&b.laps) {
            assert_eq!((x.from, x.to, x.meters, x.by_hand), (y.from, y.to, y.meters, y.by_hand));
        }
        assert_eq!(back.points.len(), r.points.len());
        for (p, q) in r.points.iter().zip(&back.points) {
            assert_eq!((p.t, p.heart, p.cadence, p.power, p.moving), (q.t, q.heart, q.cadence, q.power, q.moving));
            assert!(p.pos.unwrap().distance(q.pos.unwrap()) < 0.05 && (p.dist - q.dist).abs() < 0.01);
            assert!((p.alt.unwrap() - q.alt.unwrap()).abs() <= 0.11);
        }
        assert_eq!(a.extra, b.extra);
    }

    #[test]
    fn a_long_pause_with_samples_comes_back() {
        let mut r = raw::tests::sample();
        r.points[100..200].iter_mut().for_each(|p| p.moving = false);
        let s = paceborne_core::track::summarize(&r.points);
        r.activity.summary = s.clone();
        let back = &read(&write(&r)).unwrap().recordings[0];
        assert_eq!(paceborne_core::track::summarize(&back.points).moving_s, s.moving_s);
    }

    #[test]
    fn every_sport_has_its_number() {
        // The format has no number for a hybrid race, it comes back as intervals.
        for (sport, ..) in SPORTS.iter().filter(|s| s.0 != Sport::Hybrid) {
            let (a, b) = sport_numbers(*sport);
            assert_eq!(sport_of(Some(a.into()), Some(b.into())), *sport, "{sport:?}");
        }
        assert_eq!(sport_of(Some(2), Some(7)), Sport::Ride);
        assert_eq!(sport_of(Some(200), None), Sport::Other);
    }

    #[test]
    fn a_course_comes_back() {
        let c = course::tests::sample();
        let found = read(&write_course(&c)).unwrap();
        let back = &found.courses[0];
        assert_eq!((&back.name, back.sport, back.places.len(), back.cues.len()), (&c.name, c.sport, 20, 2));
        assert_eq!((back.cues[0].turn, back.cues[0].name.as_str()), (Turn::Right, "Mill Lane"));
        assert!((back.meters() - c.meters()).abs() < 1.0 && found.recordings.is_empty());
        for t in Turn::ALL {
            let mut c = c.clone();
            c.cues[0].turn = t;
            assert_eq!(read(&write_course(&c)).unwrap().courses[0].cues[0].turn, t);
        }
    }

    #[test]
    fn a_workout_has_its_steps_and_repeats() {
        let hard = Step {
            kind: StepKind::Work,
            length: Length::Seconds(180.0),
            goal: Some(Goal::Speed(3.5, 3.8)),
            station: None,
        };
        let easy = Step {
            kind: StepKind::Recover,
            length: Length::Meters(400.0),
            goal: Some(Goal::Heart(110, 140)),
            station: None,
        };
        let warm =
            Step { kind: StepKind::WarmUp, length: Length::Open, goal: Some(Goal::Power(100, 150)), station: None };
        let parts = vec![Part::Once(warm), Part::Repeat { times: 5, steps: vec![hard, easy] }];
        let data = write_workout(
            &Workout { name: "5 × 3 min".into(), about: String::new(), parts },
            Sport::Run,
            raw::tests::START,
        );
        let (list, problem) = messages(&data).unwrap();
        assert_eq!(problem, None);
        let head = list.iter().find(|m| m.number == 26).unwrap();
        assert_eq!((head.whole(4), head.whole(6), head.text(8)), (Some(1), Some(4), Some("5 × 3 min")));
        let steps: Vec<_> = list.iter().filter(|m| m.number == 27).collect();
        assert_eq!((steps[1].whole(1), steps[1].whole(2), steps[1].whole(5)), (Some(0), Some(180_000), Some(3500)));
        assert_eq!((steps[2].whole(1), steps[2].whole(2), steps[2].whole(6)), (Some(1), Some(40_000), Some(240)));
        assert_eq!((steps[3].whole(1), steps[3].whole(2), steps[3].whole(4)), (Some(6), Some(1), Some(5)));
        assert_eq!((steps[0].whole(1), steps[0].whole(2), steps[0].whole(5)), (Some(5), None, Some(1100)));
        assert!(matches!(read(&data), Err(Error::Empty)));
    }

    #[test]
    fn a_file_without_its_end_gives_its_first_part() {
        let data = write(&raw::tests::sample());
        let found = read(&data[..data.len() / 2]).unwrap();
        assert_eq!(found.problems.len(), 1);
        assert!(found.recordings[0].points.len() > 300);
        let mut wrong = data.clone();
        *wrong.last_mut().unwrap() ^= 1;
        assert!(read(&wrong).unwrap().problems[0].contains("checksum"));
        assert!(matches!(read(b"not a fit file"), Err(Error::NotA("FIT"))));
        assert!(read(&data[..20]).is_err());
    }
}
