// SPDX-License-Identifier: Apache-2.0
//! Writes FIT files: activities, courses and workouts.

use super::{checksum, sport_numbers, EPOCH};
use crate::{course::Course, raw::temperature_at, Recording, Turn};
use paceborne_core::{
    geo::Pos,
    sport::Sport,
    track::{Lap, Summary},
    units::Units,
    workout::{Goal, Length, Part, Step, StepKind, Workout},
};

/// A field: its number and what stands in it. `None` is written as "nothing".
#[derive(Clone, Debug)]
enum Cell {
    U8(Option<u8>),
    I8(Option<i8>),
    U16(Option<u16>),
    U32(Option<u32>),
    I32(Option<i32>),
    Enum(Option<u8>),
    Serial(u32),
    Text(String),
}

impl Cell {
    fn base(&self) -> u8 {
        match self {
            Cell::Enum(_) => 0x00,
            Cell::I8(_) => 0x01,
            Cell::U8(_) => 0x02,
            Cell::U16(_) => 0x84,
            Cell::I32(_) => 0x85,
            Cell::U32(_) => 0x86,
            Cell::Serial(_) => 0x8C,
            Cell::Text(_) => 0x07,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        match self {
            Cell::U8(v) | Cell::Enum(v) => vec![v.unwrap_or(0xff)],
            Cell::I8(v) => v.unwrap_or(0x7f).to_le_bytes().to_vec(),
            Cell::U16(v) => v.unwrap_or(0xffff).to_le_bytes().to_vec(),
            Cell::U32(v) => v.unwrap_or(0xffff_ffff).to_le_bytes().to_vec(),
            Cell::I32(v) => v.unwrap_or(0x7fff_ffff).to_le_bytes().to_vec(),
            Cell::Serial(v) => v.to_le_bytes().to_vec(),
            Cell::Text(t) => {
                // At most 63 bytes, cut between letters, with a zero at the end.
                let mut end = t.len().min(63);
                while !t.is_char_boundary(end) {
                    end -= 1;
                }
                let mut out = t.as_bytes()[..end].to_vec();
                out.push(0);
                out
            }
        }
    }
}

#[derive(Default)]
struct Out {
    body: Vec<u8>,
    /// The definition that each kind of message had last.
    kinds: Vec<(u16, Vec<u8>)>,
}

fn scaled(value: f64, scale: f64, most: f64) -> Option<f64> {
    let v = (value * scale).round();
    (v.is_finite() && (0.0..most).contains(&v)).then_some(v)
}

fn u16_of(value: Option<f64>, scale: f64) -> Cell {
    Cell::U16(value.and_then(|v| scaled(v, scale, 65_535.0)).map(|v| v as u16))
}

fn u32_of(value: f64, scale: f64) -> Cell {
    Cell::U32(scaled(value, scale, 4_294_967_295.0).map(|v| v as u32))
}

fn u8_of(value: Option<f64>) -> Cell {
    Cell::U8(value.and_then(|v| scaled(v, 1.0, 255.0)).map(|v| v as u8))
}

fn height(alt: Option<f64>) -> Cell {
    u16_of(alt.map(|a| a + 500.0), 5.0)
}

fn angle(degrees: Option<f64>) -> Cell {
    Cell::I32(degrees.map(|d| (d / 180.0 * 2_147_483_648.0).round() as i32))
}

fn place(pos: Option<Pos>) -> [Cell; 2] {
    [angle(pos.map(|p| p.lat)), angle(pos.map(|p| p.lon))]
}

fn stamp(ms: i64) -> u32 {
    (ms.div_euclid(1000) - EPOCH).clamp(0, 0xffff_fffe) as u32
}

impl Out {
    fn put(&mut self, number: u16, cells: Vec<(u8, Cell)>) {
        let mut shape = vec![0, 0];
        shape.extend(number.to_le_bytes());
        shape.push(cells.len() as u8);
        let data: Vec<Vec<u8>> = cells.iter().map(|(_, c)| c.bytes()).collect();
        for ((n, cell), bytes) in cells.iter().zip(&data) {
            shape.extend([*n, bytes.len() as u8, cell.base()]);
        }
        let kind = match self.kinds.iter().position(|(n, _)| *n == number) {
            Some(i) => i,
            None => {
                self.kinds.push((number, Vec::new()));
                self.kinds.len() - 1
            }
        };
        if self.kinds[kind].1 != shape {
            self.body.push(0x40 | kind as u8);
            self.body.extend(&shape);
            self.kinds[kind].1 = shape;
        }
        self.body.push(kind as u8);
        self.body.extend(data.concat());
    }

    /// `kind` 4 is an activity, 5 a workout and 6 a course. 255 is the maker number for
    /// software in development, because we have none of our own.
    fn begin(kind: u8, ms: i64) -> Out {
        let mut out = Out::default();
        out.put(
            0,
            vec![
                (0, Cell::Enum(Some(kind))),
                (1, Cell::U16(Some(255))),
                (2, Cell::U16(Some(0))),
                (3, Cell::Serial(1)),
                (4, Cell::U32(Some(stamp(ms)))),
                (8, Cell::Text("Paceborne".into())),
            ],
        );
        out
    }

    fn timer(&mut self, ms: i64, kind: u8) {
        self.put(21, vec![(253, Cell::U32(Some(stamp(ms)))), (0, Cell::Enum(Some(0))), (1, Cell::Enum(Some(kind)))]);
    }

    fn finish(self) -> Vec<u8> {
        let mut out = vec![14, 0x10, 0x54, 0x08];
        out.extend((self.body.len() as u32).to_le_bytes());
        out.extend(b".FIT");
        out.extend(checksum(&out).to_le_bytes());
        out.extend(self.body);
        out.extend(checksum(&out).to_le_bytes());
        out
    }
}

const START: u8 = 0;
const STOP_ALL: u8 = 4;

/// Steps are counted for one leg in these files.
fn turns(sport: Sport, cadence: Option<f64>) -> (Cell, Cell) {
    let c = cadence.map(|c| if sport.has_steps() { c / 2.0 } else { c });
    (u8_of(c.map(f64::floor)), Cell::U8(c.map(|c| (c.fract() * 128.0) as u8)))
}

pub fn write(recording: &Recording) -> Vec<u8> {
    let (a, points) = (&recording.activity, &recording.points);
    let s = &a.summary;
    let end = a.end_ms();
    let mut out = Out::begin(4, a.start_ms);
    out.timer(a.start_ms, START);
    let mut second = None;
    let mut running = true;
    for (i, p) in points.iter().enumerate() {
        let ms = a.start_ms + i64::from(p.t);
        // A pause is a stop, then its last sample with a start.
        if i > 0 && !p.moving && running {
            out.timer(a.start_ms + i64::from(points[i - 1].t), STOP_ALL);
            running = false;
        }
        if !p.moving && points.get(i + 1).is_some_and(|n| !n.moving) {
            continue;
        }
        if !running && i + 1 < points.len() {
            out.timer(ms, START);
            running = true;
        }
        // The format counts whole seconds.
        if second == Some(stamp(ms)) {
            continue;
        }
        second = Some(stamp(ms));
        let [lat, lon] = place(p.pos);
        let (cadence, part) = turns(a.sport, p.cadence.map(f64::from));
        let cells = [
            (253, Cell::U32(second)),
            (0, lat),
            (1, lon),
            (2, height(p.alt.map(f64::from))),
            (3, Cell::U8(p.heart)),
            (4, cadence),
            (53, part),
            (5, u32_of(p.dist, 100.0)),
            (6, u16_of(p.speed.map(f64::from), 1000.0)),
            (7, Cell::U16(p.power)),
            (13, Cell::I8(temperature_at(a, p.t).map(|t| t.round() as i8))),
        ];
        out.put(20, cells.into());
    }
    if running {
        out.timer(end, STOP_ALL);
    }
    let whole = Lap { to: (s.elapsed_s * 1000.0) as u32, moving_s: s.moving_s, meters: s.meters, ..Lap::default() };
    let laps = if a.laps.is_empty() { std::slice::from_ref(&whole) } else { &a.laps[..] };
    for (i, l) in laps.iter().enumerate() {
        let cells = [
            (254, Cell::U16(Some(i as u16))),
            (253, Cell::U32(Some(stamp(a.start_ms + i64::from(l.to))))),
            (2, Cell::U32(Some(stamp(a.start_ms + i64::from(l.from))))),
            (7, u32_of(f64::from(l.to - l.from.min(l.to)) / 1000.0, 1000.0)),
            (8, u32_of(l.moving_s, 1000.0)),
            (9, u32_of(l.meters, 100.0)),
            (15, u8_of(l.avg_heart.map(f64::from))),
            (19, u16_of(l.avg_power.map(f64::from), 1.0)),
            (21, u16_of(Some(l.ascent), 1.0)),
            (24, Cell::Enum(Some(if l.by_hand { 0 } else { 2 }))),
        ];
        out.put(19, cells.into());
    }
    session(&mut out, a.sport, a.start_ms, end, s, laps.len());
    let local = stamp(end).wrapping_add_signed(a.offset_min * 60);
    let cells = [
        (253, Cell::U32(Some(stamp(end)))),
        (0, u32_of(s.moving_s, 1000.0)),
        (1, Cell::U16(Some(1))),
        (2, Cell::Enum(Some(0))),
        (3, Cell::Enum(Some(26))),
        (4, Cell::Enum(Some(1))),
        (5, Cell::U32(Some(local))),
    ];
    out.put(34, cells.into());
    out.finish()
}

fn session(out: &mut Out, sport: Sport, start: i64, end: i64, s: &Summary, laps: usize) {
    let (main, sub) = sport_numbers(sport);
    let (cadence, _) = turns(sport, s.avg_cadence);
    let cells = [
        (254, Cell::U16(Some(0))),
        (253, Cell::U32(Some(stamp(end)))),
        (0, Cell::Enum(Some(8))),
        (1, Cell::Enum(Some(1))),
        (2, Cell::U32(Some(stamp(start)))),
        (5, Cell::Enum(Some(main))),
        (6, Cell::Enum(Some(sub))),
        (7, u32_of(s.elapsed_s, 1000.0)),
        (8, u32_of(s.moving_s, 1000.0)),
        (9, u32_of(s.meters, 100.0)),
        (11, u16_of(s.kcal, 1.0)),
        (14, u16_of(s.avg_speed, 1000.0)),
        (15, u16_of(s.max_speed, 1000.0)),
        (16, u8_of(s.avg_heart)),
        (17, u8_of(s.max_heart)),
        (18, cadence),
        (20, u16_of(s.avg_power, 1.0)),
        (21, u16_of(s.max_power, 1.0)),
        (22, u16_of(s.ascent, 1.0)),
        (23, u16_of(s.descent, 1.0)),
        (25, Cell::U16(Some(0))),
        (26, Cell::U16(Some(laps as u16))),
    ];
    out.put(18, cells.into());
}

fn turn_number(turn: Turn) -> u8 {
    match turn {
        Turn::Note => 0,
        Turn::Summit => 1,
        Turn::Valley => 2,
        Turn::Water => 3,
        Turn::Food => 4,
        Turn::Danger => 5,
        Turn::Left => 6,
        Turn::Right => 7,
        Turn::Straight => 8,
        Turn::FirstAid => 9,
        Turn::Sprint => 15,
        Turn::SlightLeft => 19,
        Turn::SharpLeft => 20,
        Turn::SlightRight => 21,
        Turn::SharpRight => 22,
        Turn::UTurn => 23,
    }
}

pub fn write_course(course: &Course) -> Vec<u8> {
    let speed = if course.sport.is_ride() { 6.0 } else { 2.8 };
    // Every place needs a time, so an even pace from a fixed day is used.
    let begin = 1_767_225_600_000;
    let when = |dist: f64| begin + (dist / speed * 1000.0) as i64;
    let mut out = Out::begin(6, begin);
    let (main, sub) = sport_numbers(course.sport);
    let cells = [(4, Cell::Enum(Some(main))), (7, Cell::Enum(Some(sub))), (5, Cell::Text(course.name.clone()))];
    out.put(31, cells.into());
    let all = course.meters();
    let ends = [course.places.first(), course.places.last()].map(|p| place(p.map(|p| p.pos)));
    let [[lat_a, lon_a], [lat_b, lon_b]] = ends;
    let cells = [
        (253, Cell::U32(Some(stamp(when(all))))),
        (2, Cell::U32(Some(stamp(begin)))),
        (3, lat_a),
        (4, lon_a),
        (5, lat_b),
        (6, lon_b),
        (7, u32_of(all / speed, 1000.0)),
        (8, u32_of(all / speed, 1000.0)),
        (9, u32_of(all, 100.0)),
    ];
    out.put(19, cells.into());
    out.timer(begin, START);
    for (i, c) in course.cues.iter().enumerate() {
        let [lat, lon] = place(Some(c.pos));
        let name = if c.name.is_empty() { c.turn.name() } else { &c.name };
        let cells = [
            (254, Cell::U16(Some(i as u16))),
            (1, Cell::U32(Some(stamp(when(c.dist))))),
            (2, lat),
            (3, lon),
            (4, u32_of(c.dist, 100.0)),
            (5, Cell::Enum(Some(turn_number(c.turn)))),
            (6, Cell::Text(name.into())),
        ];
        out.put(32, cells.into());
    }
    for p in &course.places {
        let [lat, lon] = place(Some(p.pos));
        let cells = [
            (253, Cell::U32(Some(stamp(when(p.dist))))),
            (0, lat),
            (1, lon),
            (2, height(p.alt.map(f64::from))),
            (5, u32_of(p.dist, 100.0)),
        ];
        out.put(20, cells.into());
    }
    out.timer(when(all), STOP_ALL);
    out.finish()
}

/// A planned workout for watches and bike computers.
pub fn write_workout(workout: &Workout, sport: Sport, now_ms: i64) -> Vec<u8> {
    let mut steps: Vec<Vec<(u8, Cell)>> = Vec::new();
    for part in &workout.parts {
        match part {
            Part::Once(s) => steps.push(step(s)),
            Part::Repeat { times, steps: inner } => {
                let first = steps.len() as u32;
                steps.extend(inner.iter().map(step));
                // Kind 6: go back to a step until it was done so many times.
                steps.push(vec![
                    (0, Cell::Text(String::new())),
                    (1, Cell::Enum(Some(6))),
                    (2, Cell::U32(Some(first))),
                    (3, Cell::Enum(Some(2))),
                    (4, Cell::U32(Some(*times))),
                    (5, Cell::U32(None)),
                    (6, Cell::U32(None)),
                    (7, Cell::Enum(None)),
                ]);
            }
        }
    }
    let mut out = Out::begin(5, now_ms);
    let (main, sub) = sport_numbers(sport);
    let cells = [
        (4, Cell::Enum(Some(main))),
        (11, Cell::Enum(Some(sub))),
        (6, Cell::U16(Some(steps.len() as u16))),
        (8, Cell::Text(workout.name.clone())),
    ];
    out.put(26, cells.into());
    for (i, mut cells) in steps.into_iter().enumerate() {
        cells.insert(0, (254, Cell::U16(Some(i as u16))));
        out.put(27, cells);
    }
    out.finish()
}

fn step(s: &Step) -> Vec<(u8, Cell)> {
    let (how, long) = match s.length {
        Length::Seconds(v) => (0, u32_of(v, 1000.0)),
        Length::Meters(v) => (1, u32_of(v, 100.0)),
        Length::Open => (5, Cell::U32(None)),
    };
    // Own limits: speed in mm/s, heart rate plus 100, watts plus 1000. 2 means no aim.
    let (what, low, high) = match s.goal {
        Some(Goal::Speed(a, b)) => (0, u32_of(a, 1000.0), u32_of(b, 1000.0)),
        Some(Goal::Heart(a, b)) => (1, Cell::U32(Some(u32::from(a) + 100)), Cell::U32(Some(u32::from(b) + 100))),
        Some(Goal::Power(a, b)) => (4, Cell::U32(Some(u32::from(a) + 1000)), Cell::U32(Some(u32::from(b) + 1000))),
        None => (2, Cell::U32(None), Cell::U32(None)),
    };
    let hard = match s.kind {
        StepKind::Work => 0,
        StepKind::Recover | StepKind::Walk => 1,
        StepKind::WarmUp => 2,
        StepKind::CoolDown => 3,
    };
    let load = s.station.as_ref().map(|s| s.load(Units::Metric)).filter(|l| !l.is_empty());
    let name = load.map_or_else(|| s.name().to_string(), |load| format!("{}, {load}", s.name()));
    vec![
        (0, Cell::Text(name)),
        (1, Cell::Enum(Some(how))),
        (2, long),
        (3, Cell::Enum(Some(what))),
        (4, Cell::U32(Some(0))),
        (5, low),
        (6, high),
        (7, Cell::Enum(Some(hard))),
    ]
}
