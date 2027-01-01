// SPDX-License-Identifier: Apache-2.0
//! One night beside the bed, from the evening to the morning: movement, light, sound and the alarm.
//! What was measured is written down line by line, so that a night goes on after the phone stopped
//! the program. Sound is measured and forgotten, only numbers are kept.

use super::{
    alarm::{Alarm, Minute as Look, Watch, Why},
    phone::{self, Epoch, Meter},
    snore::{self, Frame, FRAME_MS},
};
use crate::{Missing, Sleep};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MIN: i64 = 60_000;
/// A forgotten night ends by itself.
const LONGEST_MS: i64 = 14 * 60 * MIN;
/// The alarm gives up after this time, as other alarm clocks do.
pub const RINGS_MS: i64 = 10 * MIN;
pub const SNOOZE_MS: i64 = 9 * MIN;
/// Without a line for this long a night is over, whatever happened to the phone.
const SILENT_MS: i64 = 30 * MIN;
/// Samples come in bundles, so a minute is closed without them only after this time.
const LATE_MS: i64 = 3 * MIN;
/// Snoring is looked for in blocks of ten minutes.
const BLOCK: usize = 6000;
const PART_MS: i64 = 10 * MIN;
/// The sound pressure of the loudest that a phone takes, in decibels. Android asks of its makers that
/// 90 dB give a value of 2500 of 32768 for speech recognition, give or take 3 dB.
const FULL: f64 = 112.35;

/// What somebody asked for in the evening.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub start_ms: i64,
    pub offset_min: i32,
    pub alarm: Option<Alarm>,
    /// Listen for snoring and noise.
    pub sound: bool,
}

impl Plan {
    /// An alarm that rang early in light sleep and that nobody answered rings once more at the time
    /// that was asked for.
    fn again(self, rang_ms: i64) -> Option<Alarm> {
        let asked = self.alarm?.at_ms;
        (rang_ms < asked).then(|| Alarm { at_ms: asked.max(rang_ms + RINGS_MS), window_min: 0 })
    }

    /// The first line of the file.
    pub fn line(self) -> String {
        Line::Plan(self).text()
    }
}

/// One minute of the night. A sensor that a phone does not have leaves its place empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Minute {
    pub start_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub movement: Option<f32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub screen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lux: Option<f32>,
    /// The mean sound of the minute, and its loudest tenth of a second, in decibels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rang {
    pub at_ms: i64,
    pub why: Why,
}

/// A line of the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Line {
    Plan(Plan),
    Minute(Minute),
    Sound(snore::Night),
    Rang(Rang),
    /// It shall ring again at this time.
    Snooze(i64),
    Done(i64),
}

impl Line {
    fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default() + "\n"
    }
}

/// Everything that a file says.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub plan: Plan,
    pub minutes: Vec<Minute>,
    sounds: Vec<snore::Night>,
    pub rang: Vec<Rang>,
    snooze: Option<i64>,
    pub done: Option<i64>,
}

impl Record {
    /// Nothing without a plan. A line that was cut off is left out.
    pub fn read(text: &str) -> Option<Record> {
        let mut lines = text.lines().filter_map(|l| serde_json::from_str::<Line>(l).ok());
        let plan = lines.find_map(|l| if let Line::Plan(p) = l { Some(p) } else { None })?;
        let mut r =
            Record { plan, minutes: Vec::new(), sounds: Vec::new(), rang: Vec::new(), snooze: None, done: None };
        for line in lines {
            match line {
                Line::Plan(_) => {}
                Line::Minute(m) => r.minutes.push(m),
                Line::Sound(s) => r.sounds.push(s),
                Line::Rang(x) => {
                    r.rang.push(x);
                    r.snooze = None;
                }
                Line::Snooze(at) => r.snooze = Some(at),
                Line::Done(at) => r.done = Some(at),
            }
        }
        r.minutes.sort_by_key(|m| m.start_ms);
        r.minutes.dedup_by_key(|m| m.start_ms);
        Some(r)
    }

    fn last_ms(&self) -> i64 {
        self.minutes.last().map_or(self.plan.start_ms, |m| m.start_ms + MIN)
    }

    /// Nobody writes to it any more.
    pub fn is_over(&self, now_ms: i64) -> bool {
        self.done.is_some() || now_ms - self.last_ms().max(self.plan.start_ms) > SILENT_MS
    }

    /// The time at which it still has to ring.
    pub fn next_alarm(&self) -> Option<i64> {
        match (self.snooze, self.rang.last()) {
            (Some(at), _) => Some(at),
            (None, None) => self.plan.alarm.map(|a| a.at_ms),
            (None, Some(r)) => self.plan.again(r.at_ms).map(|a| a.at_ms),
        }
        .filter(|_| self.done.is_none())
    }

    /// The file has served: nobody writes to it, and no alarm waits for it.
    pub fn may_go(&self, now_ms: i64) -> bool {
        self.is_over(now_ms) && self.next_alarm().is_none_or(|at| at + RINGS_MS < now_ms)
    }

    pub fn is_ringing(&self, now_ms: i64) -> bool {
        self.done.is_none()
            && self.snooze.is_none()
            && self.rang.last().is_some_and(|r| (0..RINGS_MS).contains(&(now_ms - r.at_ms)))
    }

    fn epochs(&self) -> Vec<Epoch> {
        self.minutes
            .iter()
            .filter_map(|m| Some(Epoch { start_ms: m.start_ms, movement: m.movement?, screen: m.screen }))
            .collect()
    }

    pub fn sleep(&self) -> Result<Sleep, Missing> {
        phone::night(&self.epochs(), self.plan.offset_min)
    }

    /// The snoring of all blocks. An episode may reach from one block into the next.
    fn snoring(&self) -> Option<snore::Night> {
        let mut out: Option<snore::Night> = None;
        for block in &self.sounds {
            let all = out.get_or_insert_with(snore::Night::default);
            for e in &block.episodes {
                match all.episodes.last_mut() {
                    Some(l) if e.from_ms - l.to_ms < 120_000 => {
                        l.to_ms = e.to_ms;
                        l.snores += e.snores;
                    }
                    _ => all.episodes.push(*e),
                }
            }
            all.measured_min += block.measured_min;
            all.loudest = all.loudest.max(block.loudest);
            all.other += block.other;
        }
        if let Some(all) = &mut out {
            all.snoring_min = all.episodes.iter().map(|e| (e.to_ms - e.from_ms) as f64 / MIN as f64).sum();
        }
        out
    }

    pub fn room(&self) -> Room {
        let sleep = self.sleep();
        let end_ms = self.done.unwrap_or_else(|| self.last_ms());
        let (from, to) = sleep.as_ref().map_or((self.plan.start_ms, end_ms), |s| (s.start_ms, s.end_ms));
        let mut blocks: BTreeMap<i64, Vec<&Minute>> = BTreeMap::new();
        for m in &self.minutes {
            blocks.entry(m.start_ms.div_euclid(PART_MS)).or_default().push(m);
        }
        let parts = blocks
            .into_iter()
            .map(|(at, all)| Part {
                from_ms: at * PART_MS,
                lux: mean(all.iter().filter_map(|m| m.lux)),
                noise: loud(all.iter().filter_map(|m| m.noise)),
                peak: all.iter().filter_map(|m| m.peak).reduce(f32::max),
            })
            .collect();
        let asleep: Vec<&Minute> = self.minutes.iter().filter(|m| (from..to).contains(&m.start_ms)).collect();
        Room {
            id: format!("night-{}", self.plan.start_ms),
            start_ms: self.plan.start_ms,
            end_ms,
            offset_min: self.plan.offset_min,
            parts,
            lux: mean(asleep.iter().filter_map(|m| m.lux)),
            noise: loud(asleep.iter().filter_map(|m| m.noise)),
            peak: asleep.iter().filter_map(|m| m.peak).reduce(f32::max),
            snoring: self.snoring(),
            wanted_ms: self.plan.alarm.map(|a| a.at_ms),
            rang: self.rang.first().copied(),
            no_sleep: sleep.err().map(|m| m.why),
        }
    }
}

fn mean(values: impl Iterator<Item = f32>) -> Option<f32> {
    let (sum, n) = values.fold((0.0f64, 0u32), |(s, n), v| (s + f64::from(v), n + 1));
    (n > 0).then(|| (sum / f64::from(n)) as f32)
}

/// The mean of loudness goes over the power, so a short loud sound counts for much.
fn loud(values: impl Iterator<Item = f32>) -> Option<f32> {
    let (sum, n) = values.fold((0.0f64, 0u32), |(s, n), v| (s + 10f64.powf(f64::from(v) / 10.0), n + 1));
    (n > 0).then(|| (10.0 * (sum / f64::from(n)).log10()) as f32)
}

/// Ten minutes of the room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub from_ms: i64,
    pub lux: Option<f32>,
    pub noise: Option<f32>,
    pub peak: Option<f32>,
}

/// What stays of a night besides the sleep itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Room {
    pub id: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub offset_min: i32,
    pub parts: Vec<Part>,
    /// Over the time asleep, or over the whole time when no sleep was seen.
    pub lux: Option<f32>,
    pub noise: Option<f32>,
    pub peak: Option<f32>,
    pub snoring: Option<snore::Night>,
    pub wanted_ms: Option<i64>,
    pub rang: Option<Rang>,
    /// Why there is no estimate of the sleep.
    pub no_sleep: Option<String>,
}

/// In lux at the eye, from Brown and others 2022: as dark as can be, at most this.
pub const DARK: f32 = 1.0;
/// Decibels in a bedroom from the guidelines for community noise of the WHO of 1999: the mean of the
/// night, and single sounds.
pub const QUIET: f32 = 30.0;
pub const QUIET_PEAK: f32 = 45.0;

/// What a call of `Session::tick` asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tick {
    /// To be written at the end of the file.
    pub text: String,
    pub ring: Option<Why>,
    /// The time is up, the program can go.
    pub over: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Air {
    lux: f64,
    looks: u32,
    power: f64,
    frames: u32,
    peak: f32,
}

#[derive(Debug)]
pub struct Session {
    plan: Plan,
    meter: Meter,
    epochs: Vec<Epoch>,
    /// The first minute that is not written yet.
    next: i64,
    air: BTreeMap<i64, Air>,
    lux: Option<f32>,
    /// The screen was used from and to. Open while it is on.
    used: Vec<(i64, Option<i64>)>,
    frames: Vec<Frame>,
    frames_from: i64,
    watch: Option<Watch>,
    rang_ms: Option<i64>,
    moved: Option<bool>,
    lines: String,
}

impl Session {
    pub fn begin(plan: Plan) -> Session {
        let mut s = Session::at(plan, plan.start_ms);
        s.watch = plan.alarm.map(Watch::new);
        // The one who begins holds the phone.
        s.used.push((plan.start_ms, None));
        s.lines = Line::Plan(plan).text();
        s
    }

    fn at(plan: Plan, now_ms: i64) -> Session {
        Session {
            plan,
            meter: Meter::default(),
            epochs: Vec::new(),
            next: now_ms.div_euclid(MIN),
            air: BTreeMap::new(),
            lux: None,
            used: Vec::new(),
            frames: Vec::new(),
            frames_from: 0,
            watch: None,
            rang_ms: None,
            moved: None,
            lines: String::new(),
        }
    }

    /// Goes on with a night whose program was stopped. Nothing when it is over.
    pub fn resume(text: &str, now_ms: i64) -> Option<Session> {
        let r = Record::read(text)?;
        // An alarm that was missed still rings, however late.
        let waits = r.next_alarm().is_some_and(|at| now_ms - at < LONGEST_MS);
        if r.done.is_some() || (r.is_over(now_ms) && !waits) {
            return None;
        }
        let mut s = Session::at(r.plan, now_ms);
        s.epochs = r.epochs();
        s.watch = match (r.snooze, r.rang.last()) {
            (Some(at_ms), _) => Some(Alarm { at_ms, window_min: 0 }),
            (None, None) => r.plan.alarm,
            (None, Some(x)) => r.plan.again(x.at_ms),
        }
        .map(Watch::new);
        s.rang_ms = r.rang.last().filter(|_| r.snooze.is_none()).map(|x| x.at_ms);
        // The last line may be cut off in the middle.
        s.lines = if text.ends_with('\n') { String::new() } else { "\n".into() };
        Some(s)
    }

    pub fn plan(&self) -> Plan {
        self.plan
    }

    /// The time for the alarm clock of the phone, which rings even when this program is gone.
    pub fn next_alarm(&self) -> Option<i64> {
        self.watch.as_ref().map(Watch::at_ms)
    }

    pub fn last_ring(&self) -> Option<i64> {
        self.rang_ms
    }

    pub fn is_ringing(&self, now_ms: i64) -> bool {
        self.rang_ms.is_some_and(|at| (0..RINGS_MS).contains(&(now_ms - at)))
    }

    /// The acceleration in g.
    pub fn acceleration(&mut self, ms: i64, g: [f32; 3]) {
        if let Some(e) = self.meter.add(ms, g) {
            self.close(e.start_ms.div_euclid(MIN), Some(e.movement));
        }
    }

    pub fn light(&mut self, ms: i64, lux: f32) {
        if !lux.is_finite() || lux < 0.0 {
            return;
        }
        self.lux = Some(lux);
        let air = self.air.entry(ms.div_euclid(MIN)).or_default();
        air.lux += f64::from(lux);
        air.looks += 1;
    }

    /// Somebody unlocked the phone, or the screen went dark.
    pub fn screen(&mut self, ms: i64, on: bool) {
        match self.used.last_mut() {
            Some(last) if last.1.is_none() => {
                if !on {
                    last.1 = Some(ms);
                }
            }
            _ if on => self.used.push((ms, None)),
            _ => {}
        }
    }

    /// A tenth of a second of sound that ended at `ms`. It is measured here and goes no further.
    pub fn sound(&mut self, ms: i64, samples: &[i16], rate: u32) {
        let waves: Vec<f32> = samples.iter().map(|s| f32::from(*s) / 32_768.0).collect();
        self.frame(ms - FRAME_MS, snore::measure(&waves, rate));
    }

    fn frame(&mut self, from_ms: i64, frame: Frame) {
        let due = self.frames_from + self.frames.len() as i64 * FRAME_MS;
        // Another app had the microphone for a while.
        if self.frames.is_empty() || (from_ms - due).abs() > 2_000 {
            self.snores();
            self.frames_from = from_ms;
        }
        self.frames.push(frame);
        if self.frames.len() >= BLOCK {
            self.snores();
        }
        if !frame.heard() {
            return;
        }
        let level = f64::from(frame.level) + FULL;
        let air = self.air.entry(from_ms.div_euclid(MIN)).or_default();
        air.power += 10f64.powf(level / 10.0);
        air.peak = air.peak.max(level as f32);
        air.frames += 1;
    }

    fn snores(&mut self) {
        let frames = std::mem::take(&mut self.frames);
        if let Ok(night) = snore::find(&frames, self.frames_from) {
            self.lines += &Line::Sound(night).text();
        }
    }

    fn close(&mut self, minute: i64, movement: Option<f32>) {
        if minute < self.next {
            return;
        }
        let start_ms = minute * MIN;
        let screen = self.used.iter().any(|(from, to)| *from < start_ms + MIN && to.is_none_or(|t| t >= start_ms));
        self.used.retain(|(_, to)| to.is_none_or(|t| t >= start_ms));
        let air = self.air.remove(&minute).unwrap_or_default();
        self.air.retain(|m, _| *m > minute);
        let m = Minute {
            start_ms,
            movement,
            screen,
            // The sensor speaks up only when the light changes.
            lux: if air.looks > 0 { Some((air.lux / f64::from(air.looks)) as f32) } else { self.lux },
            noise: (air.frames >= 100).then(|| (10.0 * (air.power / f64::from(air.frames)).log10()) as f32),
            peak: (air.frames >= 100).then_some(air.peak),
        };
        self.lines += &Line::Minute(m).text();
        self.next = minute + 1;
        if let Some(movement) = movement {
            self.epochs.push(Epoch { start_ms, movement, screen });
            self.moved = phone::score(&self.epochs).last().map(|asleep| !asleep);
        }
    }

    /// Asked a few times a minute, and when the alarm clock of the phone goes off.
    pub fn tick(&mut self, now_ms: i64) -> Tick {
        while self.next * MIN + MIN + LATE_MS <= now_ms {
            // After a long stop only the present counts.
            self.next = self.next.max((now_ms - 2 * LATE_MS).div_euclid(MIN));
            self.close(self.next, None);
        }
        let look = Look {
            moved: self.moved.take(),
            stage: None,
            screen: self.used.last().is_some_and(|(_, to)| to.is_none()),
        };
        let ring = self.watch.as_mut().and_then(|w| w.check(now_ms, look));
        if let Some(why) = ring {
            self.watch = self.plan.again(now_ms).map(Watch::new);
            self.rang_ms = Some(now_ms);
            self.lines += &Line::Rang(Rang { at_ms: now_ms, why }).text();
        }
        // A late alarm comes first.
        let over = ring.is_none()
            && self.watch.is_none()
            && !self.is_ringing(now_ms)
            && now_ms - self.plan.start_ms > LONGEST_MS;
        if over {
            self.end(now_ms);
        }
        Tick { text: std::mem::take(&mut self.lines), ring, over }
    }

    /// Rings again in nine minutes.
    pub fn snooze(&mut self, now_ms: i64) -> String {
        let at_ms = now_ms + SNOOZE_MS;
        self.watch = Some(Watch::new(Alarm { at_ms, window_min: 0 }));
        self.rang_ms = None;
        self.lines += &Line::Snooze(at_ms).text();
        std::mem::take(&mut self.lines)
    }

    pub fn stop(&mut self, now_ms: i64) -> String {
        self.end(now_ms);
        std::mem::take(&mut self.lines)
    }

    fn end(&mut self, now_ms: i64) {
        self.snores();
        self.watch = None;
        self.rang_ms = None;
        self.lines += &Line::Done(now_ms).text();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEVEN: i64 = 480 * MIN;

    fn plan(alarm: Option<Alarm>) -> Plan {
        Plan { start_ms: 0, offset_min: 60, alarm, sound: true }
    }

    /// Eight hours in bed, with two samples a second. `busy` are the minutes of moving about.
    fn sleep(s: &mut Session, from: i64, to: i64, busy: impl Fn(i64) -> bool, file: &mut String) -> Vec<(i64, Why)> {
        let mut rang = Vec::new();
        for m in from..to {
            for i in 0..120 {
                let noise = ((m * 7919 + i) % 13) as f32 / 40_000.0;
                let shake = if busy(m) { 0.06 } else { 0.001 };
                s.acceleration(m * MIN + i * 500, [(i % 2) as f32 * (shake + noise), 0.0, 1.0]);
            }
            let t = s.tick(m * MIN + 59_900);
            *file += &t.text;
            rang.extend(t.ring.map(|why| (m, why)));
        }
        rang
    }

    #[test]
    fn a_night_becomes_sleep_and_a_plain_alarm_rings_at_its_time() {
        let mut s = Session::begin(plan(Some(Alarm { at_ms: SEVEN, window_min: 0 })));
        let mut file = String::new();
        s.light(1_000, 40.0);
        sleep(&mut s, 0, 20, |_| true, &mut file);
        s.screen(20 * MIN, false);
        s.light(20 * MIN, 0.0);
        let rang = sleep(&mut s, 20, 480, |_| false, &mut file);
        assert!(rang.is_empty(), "{rang:?}");
        assert_eq!(s.tick(SEVEN).ring, Some(Why::Time));
        assert!(s.is_ringing(SEVEN + MIN) && !s.is_ringing(SEVEN + RINGS_MS));
        file += &s.stop(SEVEN + MIN);
        let r = Record::read(&file).unwrap();
        assert!(r.is_over(SEVEN + 2 * MIN));
        let night = r.sleep().unwrap();
        assert!((20..45).contains(&(night.start_ms / MIN)), "{}", night.start_ms / MIN);
        let room = r.room();
        assert!(room.lux.unwrap() < 0.1 && room.parts[0].lux.unwrap() > 30.0, "{:?}", room.parts[0]);
        assert!(room.noise.is_none() && room.snoring.is_none() && room.no_sleep.is_none());
    }

    #[test]
    fn light_sleep_in_the_window_rings_earlier() {
        let mut s = Session::begin(plan(Some(Alarm { at_ms: SEVEN, window_min: 30 })));
        s.screen(5 * MIN, false);
        let rang = sleep(&mut s, 0, 480, |m| m < 20 || m == 300 || (460..464).contains(&m), &mut String::new());
        assert_eq!(rang.len(), 1);
        assert!((460..467).contains(&rang[0].0) && rang[0].1 == Why::Light, "{rang:?}");
    }

    #[test]
    fn an_early_ring_without_an_answer_comes_back_at_the_time_asked_for() {
        let busy = |m: i64| m < 20 || (460..464).contains(&m);
        let (mut s, mut file) = (Session::begin(plan(Some(Alarm { at_ms: SEVEN, window_min: 30 }))), String::new());
        file += &s.tick(0).text;
        s.screen(5 * MIN, false);
        let first = sleep(&mut s, 0, 479, busy, &mut file)[0].0 * MIN;
        assert_eq!(s.next_alarm(), Some(SEVEN));
        assert!(!s.is_ringing(first + RINGS_MS + MIN));
        assert_eq!(Record::read(&file).unwrap().next_alarm(), Some(SEVEN));
        // Also when the program was stopped in between.
        let mut later = Session::resume(&file, SEVEN - MIN).unwrap();
        for s in [&mut s, &mut later] {
            let t = s.tick(SEVEN);
            assert_eq!((t.ring, s.next_alarm()), (Some(Why::Time), None));
            assert!(s.is_ringing(SEVEN + MIN));
        }
        // Stopped is stopped.
        let mut s = Session::resume(&file, first + MIN).unwrap();
        file += &s.stop(first + MIN);
        assert!(s.next_alarm().is_none() && Record::read(&file).unwrap().next_alarm().is_none());
        assert_eq!(s.tick(SEVEN).ring, None);
    }

    #[test]
    fn a_stopped_program_goes_on_and_still_rings() {
        let mut s = Session::begin(plan(Some(Alarm { at_ms: SEVEN, window_min: 0 })));
        s.screen(5 * MIN, false);
        let mut file = String::new();
        sleep(&mut s, 0, 200, |m| m < 10, &mut file);
        // The last line was not finished.
        file.truncate(file.len() - 9);
        assert!(!Record::read(&file).unwrap().is_over(210 * MIN));
        let mut s = Session::resume(&file, 210 * MIN).unwrap();
        assert!(sleep(&mut s, 210, 480, |_| false, &mut file).is_empty());
        let t = s.tick(SEVEN + 5);
        assert_eq!(t.ring, Some(Why::Time));
        file += &t.text;
        // It was stopped while it rang, and goes on ringing.
        let mut s = Session::resume(&file, SEVEN + 2 * MIN).unwrap();
        assert!(s.is_ringing(SEVEN + 2 * MIN) && s.next_alarm().is_none());
        file += &s.snooze(SEVEN + 3 * MIN);
        let mut s = Session::resume(&file, SEVEN + 4 * MIN).unwrap();
        assert!(!s.is_ringing(SEVEN + 4 * MIN));
        assert_eq!(s.next_alarm(), Some(SEVEN + 12 * MIN));
        assert_eq!(s.tick(SEVEN + 11 * MIN).ring, None);
        let t = s.tick(SEVEN + 12 * MIN);
        assert_eq!(t.ring, Some(Why::Time));
        file += &(t.text + &s.stop(SEVEN + 13 * MIN));
        let r = Record::read(&file).unwrap();
        assert_eq!((r.rang.len(), r.next_alarm()), (2, None));
        assert!(r.sleep().is_ok() && Session::resume(&file, SEVEN + 14 * MIN).is_none());
    }

    #[test]
    fn an_alarm_missed_while_the_phone_was_off_rings_late() {
        let mut s = Session::begin(plan(Some(Alarm { at_ms: SEVEN, window_min: 20 })));
        let mut file = String::new();
        sleep(&mut s, 0, 100, |_| false, &mut file);
        let mut s = Session::resume(&file, SEVEN + 30 * MIN).unwrap();
        let t = s.tick(SEVEN + 30 * MIN);
        assert!(t.ring == Some(Why::Time) && !t.over);
        assert!(t.text.lines().count() < 12, "no minutes are made up for the time in between");
        let mut quiet = Session::begin(plan(None));
        assert!(Session::resume(&quiet.tick(0).text, 31 * MIN).is_none());
        assert!(quiet.tick(LONGEST_MS + MIN).over);
    }

    #[test]
    fn snoring_over_two_blocks_is_one_episode() {
        let mut s = Session::begin(plan(None));
        let mut file = String::new();
        // A quiet room, and a snore every four seconds from minute 5 to minute 15.
        for i in 0..12_000i64 {
            let snores = (3_000..9_000).contains(&i) && i % 40 < 12;
            let frame = if snores {
                Frame { level: -50.0, low: 0.8 }
            } else {
                Frame { level: -80.0 + (i % 5) as f32 * 0.4, low: 0.3 }
            };
            s.frame(i * FRAME_MS, frame);
            file += &s.tick(i * FRAME_MS).text;
        }
        file += &(s.tick(23 * MIN).text + &s.stop(23 * MIN));
        assert!(!file.contains("level"), "no single sounds are written");
        let record = Record::read(&file).unwrap();
        let room = record.room();
        let snoring = room.snoring.unwrap();
        assert_eq!(snoring.episodes.len(), 1, "{snoring:?}");
        assert!((snoring.snoring_min - 10.0).abs() < 0.3 && (snoring.measured_min - 20.0).abs() < 0.1);
        assert!((room.peak.unwrap() - 62.35).abs() < 0.1);
        assert!((32.0..34.5).contains(&record.minutes[0].noise.unwrap()), "{:?}", record.minutes[0]);
        assert!(room.no_sleep.is_some());
    }

    #[test]
    fn sound_is_measured_in_decibels() {
        let mut s = Session::begin(plan(None));
        // 2500 as the mean of the squares is 90 dB on phones that keep to the rules.
        let tone: Vec<i16> = (0..1600)
            .map(|i| (2500.0 * 2f64.sqrt() * (f64::from(i) / 16.0 * std::f64::consts::TAU).sin()) as i16)
            .collect();
        (1..=600).for_each(|i| s.sound(i * FRAME_MS, &tone, 16_000));
        let r = Record::read(&(s.tick(5 * MIN).text + &s.stop(5 * MIN))).unwrap();
        assert!((r.minutes[0].noise.unwrap() - 90.0).abs() < 1.0, "{:?}", r.minutes[0]);
    }
}
