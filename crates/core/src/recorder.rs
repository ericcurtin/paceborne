// SPDX-License-Identifier: Apache-2.0
//! Turns what sensors say into a recorded activity. It only knows what it is told, times
//! included, so a journal of the same inputs always gives the same recording. That is how a
//! recording survives when the system ends the app.

use crate::{
    filter::{Filter, Fix, Verdict},
    geo::{height_from_pressure, Pos},
    sport::Sport,
    track::{Lap, Point, Summary},
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sport: Sport,
    pub auto_pause: bool,
    /// Metres of a lap that ends by itself.
    pub auto_lap: Option<f64>,
    /// Seconds of a lap that ends by itself.
    pub auto_lap_s: Option<f64>,
    /// Positions tell the distance outdoors. Without them the steps or the set pace do.
    pub gps: bool,
    pub height_cm: f32,
    /// How much longer this person's steps are than the usual ones for the height.
    pub stride: f32,
    /// Metres per second as set by hand, where nothing else measures it: the number a treadmill shows.
    pub pace: Option<f64>,
    /// Metres of a pool. `Command::Lap` then counts one length.
    pub pool: Option<f64>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            sport: Sport::Run,
            auto_pause: true,
            auto_lap: Some(1000.0),
            auto_lap_s: None,
            gps: true,
            height_cm: 170.0,
            stride: 1.0,
            pace: None,
            pool: None,
        }
    }
}

impl Settings {
    pub fn by_gps(&self) -> bool {
        self.gps && self.sport.is_outdoor()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Command {
    Start,
    Pause,
    Resume,
    Lap,
    Finish,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Input {
    /// About once a second.
    Tick,
    Fix(Fix),
    /// Steps since the last time.
    Steps(u32),
    /// Air pressure in hPa.
    Pressure(f32),
    Heart(u8),
    HeartLost,
    /// Steps or turns per minute from a sensor.
    Cadence(f32),
    Power(u16),
    /// Metres per second from a foot pod, wheel or treadmill.
    SensorSpeed(f32),
    /// The speed that the runner set by hand, in metres per second.
    Pace(f32),
    Do(Command),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    #[default]
    Ready,
    Running,
    /// Stands still; goes on by itself.
    Resting,
    Paused,
    Finished,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Event {
    Phase(Phase),
    /// The number starts at 1.
    Lap(usize, Lap),
    SignalFound,
    SignalLost,
}

/// What the screen shows during a recording.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    pub phase: Phase,
    pub sport: Sport,
    pub start_ms: i64,
    pub elapsed_s: f64,
    pub moving_s: f64,
    pub meters: f64,
    /// Now, averaged over a few seconds.
    pub speed: Option<f64>,
    pub avg_speed: Option<f64>,
    pub lap_meters: f64,
    pub lap_s: f64,
    pub lap: usize,
    pub heart: Option<u8>,
    pub cadence: Option<u8>,
    pub power: Option<u16>,
    pub alt: Option<f32>,
    pub ascent: f64,
    pub steps: u32,
    pub pos: Option<Pos>,
    /// Metres, or nothing when there is no fresh position.
    pub accuracy: Option<f32>,
    /// The distance comes from steps, because there are no positions.
    pub by_steps: bool,
    /// The speed that was set by hand and is used now.
    pub pace: Option<f64>,
    /// Lengths of the pool.
    pub lengths: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
struct Fresh<T> {
    value: T,
    ms: i64,
}

impl<T: Copy> Fresh<T> {
    fn within(this: &Option<Fresh<T>>, now: i64, ms: i64) -> Option<T> {
        this.as_ref().filter(|f| now - f.ms <= ms).map(|f| f.value)
    }
}

/// Without a position for this long, steps take over.
const LOST: i64 = 9_000;
const STILL: u32 = 6;

/// Metres before an average says something.
pub const ENOUGH: f64 = 50.0;

#[derive(Clone, Debug)]
pub struct Recorder {
    settings: Settings,
    phase: Phase,
    start_ms: i64,
    now: i64,
    last_tick: i64,
    points: Vec<Point>,
    laps: Vec<Lap>,
    lap_from: (u32, f64, f64, f64),
    dist: f64,
    moving_s: f64,
    steps: u32,
    filter: Filter,
    anchor: Option<Pos>,
    /// Metres from steps since positions stopped.
    bridged: f64,
    /// Metres since the anchor by the measured speed.
    rolled: f64,
    last_fix: i64,
    speed: Option<Fresh<f64>>,
    smooth: Option<f64>,
    fix: Option<Fresh<f32>>,
    pos: Option<Pos>,
    had_signal: bool,
    heart: Option<Fresh<u8>>,
    cadence: Option<Fresh<f32>>,
    power: Option<Fresh<u16>>,
    sensor_speed: Option<Fresh<f64>>,
    recent_steps: VecDeque<(i64, u32)>,
    has_steps: bool,
    /// Metres that only steps tell of, without any position.
    stepped: f64,
    pressure: Option<f64>,
    /// Metres to add to the height from pressure.
    offset: Option<(f64, u32)>,
    alt: Option<f64>,
    climb: Climb,
    still: u32,
    going: u32,
    /// Seconds without the app that nothing is known about yet, and when to stop waiting for a position.
    gap: f64,
    gap_ends: i64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Climb {
    anchor: Option<f64>,
    up: f64,
    down: f64,
}

impl Climb {
    fn push(&mut self, h: f64, step: f64) {
        let base = *self.anchor.get_or_insert(h);
        if (h - base).abs() >= step {
            if h > base {
                self.up += h - base;
            } else {
                self.down += base - h;
            }
            self.anchor = Some(h);
        }
    }
}

/// Metres for one step. Walking: 0.414 of the height (Hatano 1993). Running: longer the quicker the
/// steps, a line through common treadmill values. An estimate, corrected by `Settings::stride`.
pub fn step_length(height_cm: f32, per_minute: f32) -> f64 {
    let h = f64::from(height_cm) / 100.0;
    let c = f64::from(per_minute);
    let share = if c < 135.0 {
        (0.414 + (c - 110.0) * 0.0022).clamp(0.33, 0.47)
    } else {
        (0.63 + (c - 165.0) * 0.0155).clamp(0.42, 0.85)
    };
    h * share
}

impl Recorder {
    pub fn new(settings: Settings) -> Recorder {
        Recorder {
            filter: Filter::new(settings.sport.top_speed()),
            settings,
            phase: Phase::Ready,
            start_ms: 0,
            now: 0,
            last_tick: 0,
            points: Vec::new(),
            laps: Vec::new(),
            lap_from: (0, 0.0, 0.0, 0.0),
            dist: 0.0,
            moving_s: 0.0,
            steps: 0,
            anchor: None,
            bridged: 0.0,
            rolled: 0.0,
            last_fix: 0,
            speed: None,
            smooth: None,
            fix: None,
            pos: None,
            had_signal: false,
            heart: None,
            cadence: None,
            power: None,
            sensor_speed: None,
            recent_steps: VecDeque::new(),
            has_steps: false,
            stepped: 0.0,
            pressure: None,
            offset: None,
            alt: None,
            climb: Climb::default(),
            still: 0,
            going: 0,
            gap: 0.0,
            gap_ends: 0,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn laps(&self) -> &[Lap] {
        &self.laps
    }

    pub fn start_ms(&self) -> i64 {
        self.start_ms
    }

    fn is_on(&self) -> bool {
        self.phase == Phase::Running
    }

    /// Milliseconds since the start.
    fn t(&self) -> u32 {
        (self.now - self.start_ms).clamp(0, i64::from(u32::MAX)) as u32
    }

    pub fn input(&mut self, ms: i64, input: &Input) -> Vec<Event> {
        let mut out = Vec::new();
        if self.phase == Phase::Finished {
            return out;
        }
        // A clock that is set back must not make time run backwards.
        self.now = self.now.max(ms);
        let silent = self.now - self.last_tick;
        if self.is_on() && silent > 30_000 {
            // The next position tells whether this was a rest.
            self.gap = silent as f64 / 1000.0;
            self.gap_ends = self.now + 30_000;
            self.last_tick = self.now;
        }
        match input {
            Input::Tick => self.tick(&mut out),
            Input::Fix(fix) => self.on_fix(fix, &mut out),
            Input::Steps(n) => self.on_steps(*n),
            Input::Pressure(hpa) if (300.0..1100.0).contains(hpa) => {
                let hpa = f64::from(*hpa);
                self.pressure = Some(self.pressure.map_or(hpa, |p| p + (hpa - p) * 0.2));
            }
            Input::Pressure(_) => {}
            Input::Heart(bpm) if (25..=240).contains(bpm) => {
                self.heart = Some(Fresh { value: *bpm, ms: self.now });
            }
            Input::Heart(_) | Input::HeartLost => self.heart = None,
            Input::Cadence(c) => self.cadence = Some(Fresh { value: *c, ms: self.now }),
            Input::Power(w) => self.power = Some(Fresh { value: *w, ms: self.now }),
            Input::SensorSpeed(v) => {
                self.sensor_speed = Some(Fresh { value: f64::from(*v).max(0.0), ms: self.now });
            }
            Input::Pace(v) => {
                if let Some(pace) = &mut self.settings.pace {
                    *pace = f64::from(*v).clamp(0.0, f64::from(self.settings.sport.top_speed()));
                }
            }
            Input::Do(command) => self.command(*command, &mut out),
        }
        out
    }

    fn command(&mut self, command: Command, out: &mut Vec<Event>) {
        match (command, self.phase) {
            (Command::Start, Phase::Ready) => {
                self.start_ms = self.now;
                self.last_tick = self.now;
                self.anchor = self.pos;
                self.recent_steps.clear();
                self.set(Phase::Running, out);
                self.sample();
            }
            (Command::Pause, Phase::Running | Phase::Resting) => {
                self.sample();
                self.set(Phase::Paused, out);
            }
            (Command::Resume, Phase::Paused | Phase::Resting) => {
                self.anchor = self.pos.filter(|_| Fresh::within(&self.fix, self.now, LOST).is_some());
                self.bridged = 0.0;
                (self.still, self.going) = (0, 0);
                self.set(Phase::Running, out);
            }
            (Command::Lap, Phase::Running | Phase::Resting) => {
                // Two touches within three seconds are one length.
                if let Some(pool) = self.settings.pool {
                    if self.t().saturating_sub(self.lap_from.0) < 3000 {
                        return;
                    }
                    self.dist += pool;
                    self.sample();
                }
                self.end_lap(true, out);
            }
            (Command::Finish, Phase::Running | Phase::Resting | Phase::Paused) => {
                self.sample();
                if !self.laps.is_empty() && self.dist - self.lap_from.1 > 1.0 {
                    self.end_lap(false, out);
                }
                self.set(Phase::Finished, out);
            }
            _ => {}
        }
    }

    fn set(&mut self, phase: Phase, out: &mut Vec<Event>) {
        self.phase = phase;
        out.push(Event::Phase(phase));
    }

    /// Ends a lap without news, as when the step of a workout is over. A lap that was ended by hand
    /// in the same moment only gets the name.
    pub fn end_step(&mut self, label: &str) {
        self.end_lap(false, &mut Vec::new());
        self.name_lap(label);
    }

    /// Names the last lap, unless it has a name.
    pub fn name_lap(&mut self, label: &str) {
        if let Some(lap) = self.laps.last_mut().filter(|l| l.label.is_empty()) {
            lap.label = label.into();
        }
    }

    fn end_lap(&mut self, by_hand: bool, out: &mut Vec<Event>) {
        let (from, dist, moving, up) = self.lap_from;
        let to = self.t();
        if to <= from {
            return;
        }
        let inside = || self.points.iter().rev().take_while(|p| p.t > from).filter(|p| p.moving);
        let mean = |values: Vec<f32>| {
            let n = values.len();
            (n > 0).then(|| values.iter().sum::<f32>() / n as f32)
        };
        let lap = Lap {
            from,
            to,
            moving_s: self.moving_s - moving,
            meters: self.dist - dist,
            ascent: self.climb.up - up,
            avg_heart: mean(inside().filter_map(|p| p.heart.map(f32::from)).collect()),
            avg_power: mean(inside().filter_map(|p| p.power.map(f32::from)).collect()),
            by_hand,
            label: String::new(),
        };
        self.laps.push(lap.clone());
        self.lap_from = (to, self.dist, self.moving_s, self.climb.up);
        out.push(Event::Lap(self.laps.len(), lap));
    }

    fn on_fix(&mut self, fix: &Fix, out: &mut Vec<Event>) {
        if !self.settings.by_gps() {
            return;
        }
        let Verdict::Good { pos, speed } = self.filter.push(self.now, fix) else { return };
        let was_lost = Fresh::within(&self.fix, self.now, LOST).is_none();
        self.fix = Some(Fresh { value: fix.accuracy, ms: self.now });
        self.speed = Some(Fresh { value: speed, ms: self.now });
        self.pos = Some(pos);
        let since = (self.now - self.last_fix) as f64 / 1000.0;
        self.rolled += speed * since.clamp(0.0, 5.0);
        self.last_fix = self.now;
        if was_lost && !self.had_signal {
            self.had_signal = true;
            out.push(Event::SignalFound);
        }
        if let Some(alt) = fix.alt.map(f64::from).filter(|a| (-450.0..9000.0).contains(a)) {
            match self.pressure {
                Some(p) => {
                    // The height from satellites is right on average, the one from pressure in its changes.
                    let miss = alt - height_from_pressure(p);
                    let (value, n) = self.offset.unwrap_or((miss, 0));
                    let n = (n + 1).min(600);
                    self.offset = Some((value + (miss - value) / f64::from(n), n));
                }
                None => self.alt = Some(self.alt.map_or(alt, |a| a + (alt - a) * 0.12)),
            }
        }
        let Some(anchor) = self.anchor.filter(|_| self.is_on()) else {
            self.anchor = Some(pos);
            self.rolled = 0.0;
            return;
        };
        let mut way = anchor.distance(pos);
        if way > f64::from(self.settings.sport.top_speed()) * since.max(1.0) + 60.0 {
            // The satellites had been wrong for a while, or are now. Nobody ran this.
            (self.anchor, self.bridged, self.rolled, self.gap) = (Some(pos), 0.0, 0.0, 0.0);
            if self.dist < 100.0 {
                // A phone often begins with the place where it last looked. It must not stay on the map.
                self.points.iter_mut().for_each(|p| p.pos = None);
            }
            return;
        }
        if self.gap > 0.0 {
            // The system stopped the app for a while. Somebody who is now where they could have got to
            // kept moving; the straight line is the least they covered.
            let gap = std::mem::take(&mut self.gap);
            let speed = way / gap;
            if speed > 0.5 && speed < f64::from(self.settings.sport.top_speed()) * 0.7 {
                self.dist += way;
                self.moving_s += gap;
            }
            (self.anchor, self.bridged, self.rolled) = (Some(pos), 0.0, 0.0);
            self.sample();
            return;
        }
        if way >= f64::from(fix.accuracy * 0.6).clamp(5.0, 12.0) {
            // Positions that waver to the sides make a way longer, and the measured speed does not.
            if fix.speed.is_some() && self.bridged == 0.0 && (0.7..1.4).contains(&(self.rolled / way)) {
                way = (way + self.rolled) / 2.0;
            }
            // What the steps have added since the last position is not added twice.
            self.dist += (way - self.bridged).max(0.0);
            self.bridged = 0.0;
            self.rolled = 0.0;
            self.anchor = Some(pos);
        }
    }

    fn on_steps(&mut self, n: u32) {
        self.has_steps = true;
        self.recent_steps.push_back((self.now, n));
        if !matches!(self.phase, Phase::Running | Phase::Resting) {
            return;
        }
        self.steps += n;
        let positions = self.settings.by_gps() && Fresh::within(&self.fix, self.now, LOST).is_some();
        if self.is_on()
            && self.settings.sport.has_steps()
            && !positions
            && self.sensor_now().is_none()
            && self.pace().is_none()
        {
            let way = self.step_way(n);
            self.dist += way;
            if self.anchor.is_some() {
                self.bridged += way;
            } else {
                self.stepped += way;
            }
        }
    }

    /// The distance is an estimate from steps, more than anything else.
    pub fn is_by_steps(&self) -> bool {
        self.stepped > self.dist * 0.5
    }

    fn step_way(&self, n: u32) -> f64 {
        let cadence = self.step_rate(10_000).unwrap_or(110.0);
        f64::from(n) * step_length(self.settings.height_cm, cadence) * f64::from(self.settings.stride)
    }

    /// Steps per minute over the last `span` milliseconds.
    fn step_rate(&self, span: i64) -> Option<f32> {
        let from = self.recent_steps.iter().find(|s| self.now - s.0 <= span)?.0;
        let sum: u32 = self.recent_steps.iter().filter(|s| s.0 > from).map(|s| s.1).sum();
        let ms = self.now - from;
        (ms >= 3000 && sum > 0).then_some(sum as f32 * 60_000.0 / ms as f32)
    }

    fn sensor_now(&self) -> Option<f64> {
        Fresh::within(&self.sensor_speed, self.now, 5000)
    }

    /// The speed set by hand counts only where no position and no sensor tells it.
    fn pace(&self) -> Option<f64> {
        self.settings.pace.filter(|_| !self.settings.by_gps() && self.sensor_now().is_none())
    }

    /// How fast it goes now, from the best source there is.
    fn speed_now(&self) -> Option<f64> {
        if let Some(v) = self.sensor_now() {
            return Some(v);
        }
        if let Some(v) = self.pace() {
            return Some(v);
        }
        if self.settings.by_gps() {
            if let Some(v) = Fresh::within(&self.speed, self.now, LOST) {
                return Some(v);
            }
        }
        if !self.settings.sport.has_steps() || !self.has_steps {
            return None;
        }
        let Some(rate) = self.step_rate(10_000) else { return Some(0.0) };
        let length = step_length(self.settings.height_cm, rate) * f64::from(self.settings.stride);
        Some(f64::from(rate) / 60.0 * length)
    }

    fn tick(&mut self, out: &mut Vec<Event>) {
        let ms = (self.now - self.last_tick).max(0);
        self.last_tick = self.now;
        while self.recent_steps.front().is_some_and(|s| self.now - s.0 > 20_000) {
            self.recent_steps.pop_front();
        }
        if self.had_signal && Fresh::within(&self.fix, self.now, 15_000).is_none() {
            self.had_signal = false;
            out.push(Event::SignalLost);
        }
        if let (Some(p), Some((offset, _))) = (self.pressure, self.offset) {
            self.alt = Some(height_from_pressure(p) + offset);
        } else if let (Some(p), false) = (self.pressure, self.settings.by_gps()) {
            self.alt = Some(height_from_pressure(p));
        }
        if matches!(self.phase, Phase::Ready | Phase::Finished) {
            return;
        }
        if self.gap > 0.0 {
            self.gap = if self.now < self.gap_ends { self.gap + ms as f64 / 1000.0 } else { 0.0 };
            return;
        }
        let speed = self.speed_now();
        // From standing it begins with the speed itself, or the first seconds would show a crawl.
        let still = f64::from(self.settings.sport.still_speed());
        self.smooth = match (self.smooth, speed) {
            (Some(old), Some(new)) if old >= still => Some(old + (new - old) * (ms as f64 / 5000.0).clamp(0.05, 1.0)),
            (_, new) => new,
        };
        self.rest_or_go(speed, out);
        if self.is_on() {
            let seconds = ms as f64 / 1000.0;
            self.moving_s += seconds;
            if let Some(v) = self.sensor_now().or(self.pace()).filter(|_| !self.settings.by_gps()) {
                self.dist += v * seconds.min(5.0);
            }
            if let Some(alt) = self.alt {
                self.climb.push(alt, if self.pressure.is_some() { 2.0 } else { 5.0 });
            }
        }
        let sparse = !self.is_on() && self.points.last().is_some_and(|p| self.t() - p.t < 5000);
        if !sparse {
            self.sample();
        }
        let full = self.settings.auto_lap.is_some_and(|m| self.dist - self.lap_from.1 >= m)
            || self.settings.auto_lap_s.is_some_and(|s| self.moving_s - self.lap_from.2 >= s);
        if full && self.is_on() {
            self.end_lap(false, out);
        }
    }

    fn rest_or_go(&mut self, speed: Option<f64>, out: &mut Vec<Event>) {
        if !self.settings.auto_pause {
            return;
        }
        let Some(speed) = speed else {
            // Nothing says how fast it goes, so nothing can say that it stopped.
            if self.phase == Phase::Resting {
                self.set(Phase::Running, out);
            }
            (self.still, self.going) = (0, 0);
            return;
        };
        let steps: u32 = self.recent_steps.iter().filter(|s| self.now - s.0 < 6000).map(|s| s.1).sum();
        let still = f64::from(self.settings.sport.still_speed());
        let walks = self.settings.sport.has_steps() && steps >= 5;
        match self.phase {
            Phase::Running => {
                self.still = if speed < still && !walks { self.still + 1 } else { 0 };
                if self.still >= STILL {
                    // It stood still before that was certain.
                    let from = self.t().saturating_sub(STILL * 1000);
                    for p in self.points.iter_mut().rev().take_while(|p| p.t > from) {
                        p.moving = false;
                    }
                    self.moving_s = (self.moving_s - f64::from(STILL - 1)).max(0.0);
                    (self.still, self.going) = (0, 0);
                    self.set(Phase::Resting, out);
                }
            }
            Phase::Resting => {
                self.going = if speed > still * 1.5 || walks { self.going + 1 } else { 0 };
                if self.going >= 2 {
                    self.going = 0;
                    self.set(Phase::Running, out);
                }
            }
            _ => {}
        }
    }

    fn sample(&mut self) {
        let fresh = Fresh::within(&self.fix, self.now, 2500).is_some();
        let point = Point {
            t: self.t(),
            pos: self.pos.filter(|_| fresh),
            alt: self.alt.map(|a| a as f32),
            dist: self.dist,
            speed: self.smooth.map(|s| s as f32),
            heart: Fresh::within(&self.heart, self.now, 10_000),
            cadence: self.cadence_now(),
            power: Fresh::within(&self.power, self.now, 5000),
            moving: self.is_on(),
        };
        match self.points.last_mut() {
            Some(last) if last.t == point.t => *last = point,
            _ => self.points.push(point),
        }
    }

    fn cadence_now(&self) -> Option<u8> {
        Fresh::within(&self.cadence, self.now, 5000)
            .or_else(|| self.settings.sport.has_steps().then(|| self.step_rate(10_000)).flatten())
            .map(|c| c.round().clamp(0.0, 255.0) as u8)
    }

    pub fn live(&self) -> Live {
        let started = self.phase != Phase::Ready;
        let running = self.is_on();
        Live {
            phase: self.phase,
            sport: self.settings.sport,
            start_ms: self.start_ms,
            elapsed_s: if started { f64::from(self.t()) / 1000.0 } else { 0.0 },
            moving_s: self.moving_s,
            meters: self.dist,
            speed: self.smooth.filter(|_| running),
            avg_speed: (self.moving_s >= 5.0 && self.dist >= ENOUGH).then_some(self.dist / self.moving_s),
            lap_meters: self.dist - self.lap_from.1,
            lap_s: self.moving_s - self.lap_from.2,
            lap: self.laps.len() + 1,
            heart: Fresh::within(&self.heart, self.now, 10_000),
            cadence: self.cadence_now(),
            power: Fresh::within(&self.power, self.now, 5000),
            alt: self.alt.map(|a| a as f32),
            ascent: self.climb.up,
            steps: self.steps,
            pos: self.pos,
            accuracy: Fresh::within(&self.fix, self.now, LOST),
            by_steps: self.settings.sport.is_outdoor()
                && self.settings.pace.is_none()
                && self.settings.sport.has_steps()
                && self.has_steps
                && started
                && Fresh::within(&self.fix, self.now, LOST).is_none(),
            pace: self.pace(),
            lengths: self.settings.pool.map(|m| (self.dist / m).round() as usize),
        }
    }

    pub fn summary(&self) -> Summary {
        let mut s = crate::track::summarize(&self.points);
        s.meters = self.dist;
        s.moving_s = self.moving_s;
        s.avg_speed = (s.moving_s > 0.0 && s.meters > 1.0).then_some(s.meters / s.moving_s);
        (s.ascent, s.descent) = match self.climb.anchor {
            Some(_) => (Some(self.climb.up), Some(self.climb.down)),
            None => (None, None),
        };
        s.steps = (self.has_steps && self.settings.sport.has_steps()).then_some(self.steps);
        s
    }

    /// How this person's steps compare with the usual ones, learned where positions were good.
    pub fn learned_stride(&self) -> Option<f32> {
        let minutes = self.moving_s / 60.0;
        let steady = self.settings.by_gps() && self.steps > 1500 && self.dist > 1000.0;
        let covered = self.points.iter().filter(|p| p.pos.is_some()).count() * 10 >= self.points.len() * 9;
        if !steady || !covered || minutes <= 0.0 {
            return None;
        }
        let cadence = f64::from(self.steps) / minutes;
        let usual = step_length(self.settings.height_cm, cadence as f32) * f64::from(self.steps);
        Some((self.dist / usual) as f32).filter(|s| (0.7..1.4).contains(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Run {
        r: Recorder,
        ms: i64,
        pos: Pos,
        events: Vec<Event>,
        journal: Vec<(i64, Input)>,
    }

    impl Run {
        fn new(settings: Settings) -> Run {
            Run {
                r: Recorder::new(settings),
                ms: 1_700_000_000_000,
                pos: Pos::new(52.0, 5.0),
                events: vec![],
                journal: vec![],
            }
        }

        fn give(&mut self, input: Input) {
            self.events.extend(self.r.input(self.ms, &input));
            self.journal.push((self.ms, input));
        }

        /// Seconds at a speed, with or without positions and steps.
        fn go(&mut self, seconds: u32, speed: f64, gps: bool, steps: bool) {
            for i in 0..seconds {
                self.ms += 1000;
                self.pos = self.pos.moved(70.0, speed);
                if gps {
                    let jitter = f64::from((self.ms / 1000 % 5) as i32 - 2);
                    let pos = self.pos.moved(0.0, jitter);
                    self.give(Input::Fix(Fix { pos, alt: Some(20.0), accuracy: 5.0, speed: Some(speed as f32) }));
                }
                if steps && speed > 0.0 {
                    self.give(Input::Steps(2 + u32::from(i % 4 != 0)));
                }
                self.give(Input::Tick);
            }
        }
    }

    #[test]
    fn a_few_metres_have_no_average() {
        let mut run = Run::new(Settings::default());
        run.go(10, 0.0, true, false);
        run.give(Input::Do(Command::Start));
        run.go(12, 1.5, true, true);
        let live = run.r.live();
        assert!(live.moving_s >= 5.0 && live.meters < ENOUGH, "{} {}", live.moving_s, live.meters);
        assert_eq!(live.avg_speed, None);
        run.go(60, 3.0, true, true);
        assert!((run.r.live().avg_speed.unwrap() - 2.8).abs() < 0.4);
    }

    #[test]
    fn the_pace_is_right_soon_after_standing() {
        let mut run = Run::new(Settings::default());
        run.go(10, 0.0, true, false);
        run.give(Input::Do(Command::Start));
        run.go(6, 3.0, true, true);
        assert!(run.r.live().speed.is_none_or(|v| v > 2.0), "{:?}", run.r.live().speed);
        run.go(60, 3.0, true, true);
        run.give(Input::Do(Command::Pause));
        run.go(40, 0.0, true, false);
        run.give(Input::Do(Command::Resume));
        run.go(6, 3.0, true, true);
        assert!(run.r.live().speed.is_some_and(|v| v > 2.0), "{:?}", run.r.live().speed);
    }

    #[test]
    fn records_distance_time_and_laps() {
        let mut run = Run::new(Settings::default());
        run.go(10, 0.0, true, false);
        run.give(Input::Do(Command::Start));
        run.go(1200, 3.0, true, true);
        run.give(Input::Do(Command::Finish));
        let s = run.r.summary();
        assert!((s.meters - 3600.0).abs() < 40.0, "{}", s.meters);
        assert!((s.moving_s - 1200.0).abs() < 3.0, "{}", s.moving_s);
        assert_eq!(run.r.laps().len(), 4);
        assert!((run.r.laps()[0].meters - 1000.0).abs() < 6.0);
        assert_eq!(run.r.phase(), Phase::Finished);
        assert!((run.r.learned_stride().unwrap() - 1.0).abs() < 0.35);
    }

    #[test]
    fn laps_end_by_time() {
        let mut run = Run::new(Settings { auto_lap: None, auto_lap_s: Some(300.0), ..Settings::default() });
        run.give(Input::Do(Command::Start));
        run.go(1000, 3.0, true, true);
        assert_eq!(run.r.laps().len(), 3);
        assert!(run.r.laps().iter().all(|l| (l.moving_s - 300.0).abs() < 2.0), "{:?}", run.r.laps());
    }

    #[test]
    fn steps_or_a_pace_replace_positions() {
        let mut steps = Run::new(Settings { gps: false, ..Settings::default() });
        steps.give(Input::Do(Command::Start));
        steps.go(600, 2.6, true, true);
        assert!(steps.r.live().by_steps && steps.r.live().pos.is_none());
        assert!((1200.0..2000.0).contains(&steps.r.live().meters), "{}", steps.r.live().meters);

        let mut pace = Run::new(Settings { gps: false, pace: Some(3.0), sport: Sport::Ride, ..Settings::default() });
        pace.give(Input::Do(Command::Start));
        pace.go(600, 5.0, true, false);
        assert!((pace.r.live().meters - 1800.0).abs() < 10.0, "{}", pace.r.live().meters);
    }

    #[test]
    fn rests_at_a_red_light() {
        let mut run = Run::new(Settings::default());
        run.give(Input::Do(Command::Start));
        run.go(300, 3.0, true, true);
        run.go(60, 0.0, true, false);
        assert_eq!(run.r.phase(), Phase::Resting);
        run.go(300, 3.0, true, true);
        run.give(Input::Do(Command::Finish));
        let s = run.r.summary();
        assert!((s.moving_s - 600.0).abs() < 10.0, "{}", s.moving_s);
        assert!((s.elapsed_s - 660.0).abs() < 1.0);
        assert!((s.meters - 1800.0).abs() < 25.0, "{}", s.meters);
    }

    #[test]
    fn steps_carry_through_a_tunnel() {
        let mut run = Run::new(Settings::default());
        run.give(Input::Do(Command::Start));
        run.go(200, 2.6, true, true);
        run.go(120, 2.6, false, true);
        assert!(run.r.live().by_steps && run.events.contains(&Event::SignalLost));
        assert!(run.r.live().meters > 600.0);
        run.go(200, 2.6, true, true);
        let all = 520.0 * 2.6;
        assert!((run.r.live().meters - all).abs() < 60.0, "{} of {all}", run.r.live().meters);
    }

    #[test]
    fn a_treadmill_counts_steps() {
        let mut run = Run::new(Settings { sport: Sport::Treadmill, ..Settings::default() });
        run.give(Input::Do(Command::Start));
        run.go(600, 2.4, false, true);
        let live = run.r.live();
        assert!((1000.0..1900.0).contains(&live.meters), "{}", live.meters);
        assert!(live.speed.is_some() && live.pos.is_none() && !live.by_steps);
        assert!(run.r.is_by_steps());
    }

    #[test]
    fn without_steps_and_positions_only_time_is_recorded() {
        let mut run = Run::new(Settings::default());
        run.give(Input::Do(Command::Start));
        run.go(120, 3.0, false, false);
        let live = run.r.live();
        assert_eq!((live.meters, live.phase, live.speed), (0.0, Phase::Running, None));
        assert!((live.moving_s - 120.0).abs() < 2.0);
    }

    #[test]
    fn the_same_journal_gives_the_same_recording() {
        let mut run = Run::new(Settings::default());
        run.give(Input::Do(Command::Start));
        run.go(100, 3.0, true, true);
        run.give(Input::Heart(141));
        run.give(Input::Do(Command::Lap));
        run.go(100, 3.0, true, true);
        run.give(Input::Do(Command::Pause));
        run.go(30, 1.0, true, true);
        run.give(Input::Do(Command::Resume));
        run.go(50, 3.0, true, true);
        let mut again = Recorder::new(Settings::default());
        for (ms, input) in &run.journal {
            let text = serde_json::to_string(input).unwrap();
            again.input(*ms, &serde_json::from_str(&text).unwrap());
        }
        assert_eq!(again.summary(), run.r.summary());
        assert_eq!(again.live(), run.r.live());
        assert_eq!(again.points(), run.r.points());
    }

    #[test]
    fn a_silence_that_was_run_through_counts_with_its_time() {
        let mut run = Run::new(Settings::default());
        run.give(Input::Do(Command::Start));
        run.go(100, 3.0, true, true);
        let before = run.r.live();
        run.ms += 200_000;
        run.pos = run.pos.moved(0.0, 600.0);
        run.go(100, 3.0, true, true);
        let s = run.r.summary();
        assert!((s.meters - before.meters - 900.0).abs() < 15.0, "{}", s.meters);
        assert!((s.moving_s - 400.0).abs() < 4.0, "{}", s.moving_s);
        assert!(s.max_speed.unwrap() < 4.0, "{:?}", s.max_speed);
        // Somebody who was driven home meanwhile did not run there.
        run.ms += 200_000;
        run.pos = run.pos.moved(0.0, 6000.0);
        run.go(50, 3.0, true, true);
        assert!(run.r.summary().meters < s.meters + 170.0);
        assert!(run.r.summary().moving_s < 460.0);
    }

    #[test]
    fn a_jump_of_the_satellites_is_no_way() {
        let mut run = Run::new(Settings::default());
        run.give(Input::Do(Command::Start));
        run.go(100, 3.0, true, true);
        run.pos = run.pos.moved(0.0, 900.0);
        run.go(60, 3.0, true, true);
        run.pos = run.pos.moved(180.0, 900.0);
        run.go(100, 3.0, true, true);
        let meters = run.r.summary().meters;
        assert!((740.0..800.0).contains(&meters), "{meters}");
    }

    #[test]
    fn an_old_place_at_the_start_is_forgotten() {
        let mut run = Run::new(Settings::default());
        run.give(Input::Do(Command::Start));
        run.go(10, 0.0, true, false);
        run.pos = run.pos.moved(80.0, 900_000.0);
        run.go(120, 3.0, true, true);
        let near = run.r.points().iter().filter_map(|p| p.pos).all(|p| p.distance(run.pos) < 500.0);
        assert!(near && run.r.points().iter().filter(|p| p.pos.is_some()).count() > 80);
        assert!((250.0..400.0).contains(&run.r.summary().meters), "{}", run.r.summary().meters);
    }

    #[test]
    fn a_long_silence_is_not_counted_as_motion() {
        let mut run = Run::new(Settings::default());
        run.give(Input::Do(Command::Start));
        run.go(60, 3.0, true, true);
        run.ms += 600_000;
        run.go(60, 3.0, true, true);
        assert!(run.r.live().moving_s < 130.0);
        assert!(run.r.live().elapsed_s > 700.0);
    }

    #[test]
    fn heart_rate_goes_when_the_sensor_goes() {
        let mut run = Run::new(Settings::default());
        run.give(Input::Do(Command::Start));
        run.give(Input::Heart(150));
        run.go(5, 3.0, true, true);
        assert_eq!(run.r.live().heart, Some(150));
        run.go(15, 3.0, true, true);
        assert_eq!(run.r.live().heart, None);
        run.give(Input::Heart(0));
        assert_eq!(run.r.live().heart, None);
    }

    #[test]
    fn a_speed_set_by_hand_makes_the_way() {
        let mut r = Recorder::new(Settings { sport: Sport::Treadmill, pace: Some(3.0), ..Settings::default() });
        r.input(0, &Input::Do(Command::Start));
        let go = |r: &mut Recorder, from: i64, to: i64| {
            (from..to).for_each(|s| {
                // Steps are counted and add nothing.
                r.input(s * 1000, &Input::Steps(3));
                r.input(s * 1000, &Input::Tick);
            })
        };
        go(&mut r, 1, 101);
        assert!((r.live().meters - 300.0).abs() < 3.0, "{}", r.live().meters);
        r.input(100_500, &Input::Pace(2.0));
        go(&mut r, 101, 201);
        assert!((r.live().meters - 500.0).abs() < 5.0, "{}", r.live().meters);
        assert_eq!((r.live().pace, r.live().phase, r.live().steps), (Some(2.0), Phase::Running, 600));
        // A sensor knows better.
        r.input(201_000, &Input::SensorSpeed(4.0));
        assert_eq!(r.live().pace, None);
        // Outside the hand says nothing.
        let mut r = Recorder::new(Settings { pace: Some(3.0), ..Settings::default() });
        r.input(0, &Input::Do(Command::Start));
        (1..60).for_each(|s| drop(r.input(s * 1000, &Input::Tick)));
        assert_eq!(r.live().meters, 0.0);
    }

    #[test]
    fn counts_the_lengths_of_a_pool() {
        let mut r = Recorder::new(Settings { sport: Sport::PoolSwim, pool: Some(25.0), ..Settings::default() });
        r.input(0, &Input::Do(Command::Start));
        for s in 1..=120 {
            r.input(s * 1000, &Input::Tick);
            if s % 30 == 0 {
                r.input(s * 1000 + 100, &Input::Do(Command::Lap));
                r.input(s * 1000 + 600, &Input::Do(Command::Lap));
            }
        }
        assert_eq!((r.live().meters, r.live().lengths, r.laps().len()), (100.0, Some(4), 4));
        r.input(121_000, &Input::Do(Command::Finish));
        assert_eq!((r.summary().meters, r.laps().len()), (100.0, 4));
        assert!(r.laps().iter().all(|l| l.meters == 25.0 && (29.0..31.5).contains(&l.moving_s)));
    }
}
