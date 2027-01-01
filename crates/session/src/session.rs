// SPDX-License-Identifier: Apache-2.0
use crate::cues::{self, Clips, CueSettings, Every};
use paceborne_core::{
    edit::BY_STEPS,
    floors::{Climbed, Counter},
    geo::Pos,
    recorder::{Command, Event, Input, Live, Phase, Recorder, Settings},
    splits::{calories, Body},
    sport::Sport,
    track::{Activity, Point},
    units::Units,
    workout::{Goal, Guide, Hold, Position, Say, Workout},
};
use paceborne_formats::course::{Course, Cue};
use paceborne_route::{
    follow::{Follower, News},
    segment::{Effort, Live as Pass, Racer},
    Segment,
};
use paceborne_train::{
    athlete::Athlete,
    pacing::{Against, Pacer},
    zones::{self, Intensity},
};
use serde::{Deserialize, Serialize};

/// What a recording works towards. It goes on when that is reached.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Target {
    Seconds(f64),
    Meters(f64),
    Kcal(f64),
    /// Intensity minutes, by the zones of this person.
    Minutes(f64, Athlete),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    /// The name of the activity that comes of it.
    pub id: String,
    pub settings: Settings,
    pub units: Units,
    pub cues: CueSettings,
    pub body: Body,
    pub offset_min: i32,
    pub workout: Option<Workout>,
    /// What the runner wants to reach.
    pub goal: Option<Target>,
    /// The same way back, from half of the goal on.
    pub and_back: bool,
    /// A range to stay in all the way. A workout has ranges of its own.
    pub hold: Option<Goal>,
    pub gear: Option<String>,
    /// The route to follow.
    pub course: Option<Course>,
    /// Seconds in which the whole route is to be done, by a plan that knows its hills.
    pub course_s: Option<f64>,
    /// The segments that count when the runner comes over them.
    pub races: Vec<Race>,
}

/// A segment, the best time on it so far, and the one to race when that is another.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Race {
    pub segment: Segment,
    pub best: Option<Effort>,
    pub rival: Option<Effort>,
    /// The name, when the one to race is another person.
    pub who: Option<String>,
}

impl Default for Plan {
    fn default() -> Self {
        Plan {
            id: String::new(),
            settings: Settings::default(),
            units: Units::Metric,
            cues: CueSettings::default(),
            body: Body { weight_kg: 70.0, age: None, male: 0.5 },
            offset_min: 0,
            workout: None,
            goal: None,
            and_back: false,
            hold: None,
            gear: None,
            course: None,
            course_s: None,
            races: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SessionInput {
    #[serde(rename = "s")]
    Sensor(Input),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Buzz {
    Short,
    Long,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Effect {
    /// Clips of the coach, by their names in `cues.txt`.
    Cue(Clips),
    /// The same for a turn, which cannot wait for the end of what is being said.
    Turn(Clips),
    Buzz(Buzz),
}

/// Where the runner is on the route.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WayState {
    pub name: String,
    pub done: f64,
    pub left: f64,
    /// Metres of climb to the end, if the heights are known.
    pub up: Option<f64>,
    pub is_off: bool,
    /// Metres to the route, and degrees to the nearest place of it.
    pub back: (f64, f64),
    /// The next cue and the metres to it.
    pub next: Option<(Cue, f64)>,
    pub finished: bool,
    /// How it goes against the plan for the time.
    pub plan: Option<Against>,
}

/// The present pass over a segment, or the last one for a short time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RaceState {
    pub id: String,
    pub name: String,
    /// Metres.
    pub done: f64,
    pub left: f64,
    pub seconds: f64,
    /// Seconds ahead of the time that is raced, below 0 behind it. Nothing without one.
    /// At the end it is always the best time.
    pub ahead: Option<f64>,
    /// It is not the best time that is raced.
    pub other: bool,
    /// The other person that is raced.
    pub who: Option<String>,
    /// At the end, the seconds ahead of that person.
    pub beat: Option<f64>,
    pub finished: bool,
}

/// How long the result of a segment is shown.
const RESULT_S: f64 = 30.0;

/// A stop of this many seconds may be a forgotten recording.
const REMIND_S: [f64; 3] = [600.0, 1800.0, 3600.0];

struct Runner {
    racer: Racer,
    best: Option<f64>,
    other: bool,
    who: Option<(String, f64)>,
    half_said: bool,
    /// What is shown, and when it came.
    now: Option<(f64, RaceState)>,
}

impl Runner {
    fn new(race: &Race) -> Runner {
        Runner {
            racer: Racer::new(race.segment.clone(), race.rival.clone().or_else(|| race.best.clone())),
            best: race.best.as_ref().map(|b| b.seconds),
            other: race.rival.is_some(),
            who: race.who.clone().zip(race.rival.as_ref().map(|r| r.seconds)),
            half_said: false,
            now: None,
        }
    }

    /// Goes on to a position. The clips to say, if any, and true when something began or ended.
    fn update(&mut self, t: f64, pos: Pos) -> (Clips, bool) {
        let whole = self.racer.segment().meters;
        let state = |done: f64, seconds, ahead, finished| {
            let s = self.racer.segment();
            let (id, name, other) = (s.id.clone(), s.name.clone(), self.other && !finished);
            let who = self.who.as_ref().map(|w| w.0.clone());
            RaceState { id, name, done, left: whole - done, seconds, ahead, other, who, beat: None, finished }
        };
        let (started, ended) = (state(0.0, 0.0, None, false), state(whole, 0.0, None, true));
        match self.racer.update(t, pos) {
            Some(Pass::Started) => {
                self.half_said = false;
                self.now = Some((t, started));
                // One that means nothing yet only makes a short buzz.
                let known = self.best.is_some() || self.racer.segment().starred;
                (if known { cues::one("go") } else { Clips::new() }, true)
            }
            Some(Pass::On { done, left, seconds, ahead }) => {
                self.now = Some((t, RaceState { done, left, seconds, ahead, ..started }));
                // Short ones are over before it is said.
                let half = !self.half_said && whole >= 400.0 && done >= whole / 2.0;
                self.half_said |= half;
                (if half { cues::half_of_segment(ahead) } else { Clips::new() }, false)
            }
            Some(Pass::Finished { seconds, .. }) => {
                let ahead = self.best.map(|b| b - seconds);
                let beat = self.who.as_ref().map(|w| w.1 - seconds);
                self.now = Some((t, RaceState { seconds, ahead, beat, ..ended }));
                if self.best.is_none_or(|b| seconds < b) {
                    self.best = Some(seconds);
                }
                (cues::segment(seconds, ahead), true)
            }
            Some(Pass::Left) => {
                self.now = None;
                (Clips::new(), false)
            }
            Some(Pass::Near { .. }) | None => {
                if self.now.as_ref().is_some_and(|(since, s)| s.finished && t - since > RESULT_S) {
                    self.now = None;
                }
                (Clips::new(), false)
            }
        }
    }
}

/// Something small to show for a while.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Notice {
    Lap(usize, f64, f64),
    /// Half of a way there and back.
    TurnRound,
    Drink,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub live: Live,
    pub units: Units,
    pub kcal: f64,
    pub workout: Option<Position>,
    pub workout_done: bool,
    /// The newest notices with the second of motion they came at.
    pub notices: Vec<(f64, Notice)>,
    /// What is wanted, and how much of it is done in its own unit.
    pub goal: Option<(Target, f64)>,
    /// The range to stay in, and whether the runner is below (-1), in or above (1) it.
    pub hold: Option<(Goal, i8)>,
    pub way: Option<WayState>,
    pub race: Option<RaceState>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recording {
    pub activity: Activity,
    pub points: Vec<Point>,
    pub learned_stride: Option<f32>,
    /// Empty without a pressure sensor.
    pub floors: Vec<Climbed>,
}

/// Floors on foot, from the air pressure and the steps together.
#[derive(Default)]
struct Stairs {
    counter: Counter,
    steps: u32,
    climbed: Vec<Climbed>,
}

impl Stairs {
    fn input(&mut self, ms: i64, input: &Input) {
        match input {
            Input::Steps(n) => self.steps += n,
            Input::Pressure(hpa) => {
                self.climbed.extend(self.counter.add(ms, f64::from(*hpa), f64::from(self.steps)));
            }
            _ => {}
        }
    }
}

pub struct Session {
    plan: Plan,
    recorder: Recorder,
    stairs: Stairs,
    guide: Option<Guide>,
    hold: Option<Hold>,
    notices: Vec<(f64, Notice)>,
    /// Clips to say at the end of this input.
    waiting: Clips,
    next_cue: f64,
    /// The reminders to drink so far.
    drinks: u32,
    last_cue: (f64, f64),
    had_heart: bool,
    goal_said: (bool, bool),
    /// The second of motion up to which intensity minutes are counted, and their number.
    intense: (f64, f64),
    follower: Option<Follower>,
    pacer: Option<Pacer>,
    runners: Vec<Runner>,
    arrived: bool,
    /// Since when nobody moves, in seconds of the recording, and how often that was said.
    still: Option<(f64, usize)>,
    /// The last place that was clearly further on: metres, and seconds since the start.
    far: (f64, f64),
}

impl Session {
    pub fn new(plan: Plan) -> Session {
        Session {
            // The steps of a workout are its laps.
            stairs: Stairs::default(),
            recorder: Recorder::new(Settings {
                auto_lap: plan.settings.auto_lap.filter(|_| plan.workout.is_none()),
                auto_lap_s: plan.settings.auto_lap_s.filter(|_| plan.workout.is_none()),
                ..plan.settings.clone()
            }),
            guide: plan.workout.as_ref().map(Guide::new),
            hold: plan.hold.filter(|_| plan.workout.is_none()).map(Hold::new),
            notices: Vec::new(),
            waiting: Clips::new(),
            next_cue: match plan.cues.every {
                Every::Never => f64::INFINITY,
                Every::Long(n) => n.max(0.1),
                Every::Minutes(n) => n.max(0.5),
            },
            drinks: 0,
            last_cue: (0.0, 0.0),
            had_heart: false,
            goal_said: (false, false),
            intense: (0.0, 0.0),
            follower: plan.course.clone().filter(|c| c.places.len() > 1).map(Follower::new),
            pacer: plan.course.as_ref().zip(plan.course_s).and_then(|(c, seconds)| {
                let way: Vec<_> = c.places.iter().map(|p| (p.dist, p.alt.map(f64::from))).collect();
                Pacer::new(plan.settings.sport, &way, seconds)
            }),
            runners: plan.races.iter().map(Runner::new).collect(),
            arrived: false,
            still: None,
            far: (0.0, 0.0),
            plan,
        }
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    pub fn recorder(&self) -> &Recorder {
        &self.recorder
    }

    pub fn phase(&self) -> Phase {
        self.recorder.phase()
    }

    /// The workout or the sport.
    pub fn title(&self) -> String {
        let workout = self.plan.workout.as_ref().map(|w| w.name.clone()).filter(|n| !n.is_empty());
        workout.unwrap_or_else(|| self.plan.settings.sport.name().into())
    }

    pub fn sport(&self) -> Sport {
        self.plan.settings.sport
    }

    pub fn state(&self) -> State {
        let live = self.recorder.live();
        let kcal = self.kcal(&live);
        let goal = self.plan.goal.map(|g| (g, self.done(g, &live).0));
        State {
            units: self.plan.units,
            kcal,
            workout: self.guide.as_ref().and_then(Guide::position),
            workout_done: self.guide.as_ref().is_some_and(Guide::is_done),
            notices: self.notices.iter().rev().take(4).cloned().collect(),
            goal,
            hold: self.hold.as_ref().map(|h| {
                let side = h.goal().side(live.speed, live.heart, live.power);
                (h.goal(), side.unwrap_or(0))
            }),
            way: self.way(live.pos),
            race: self.race(),
            live,
        }
    }

    fn way(&self, pos: Option<Pos>) -> Option<WayState> {
        let follower = self.follower.as_ref()?;
        let now = follower.progress();
        let back = pos.filter(|_| now.is_off).and_then(|p| Some((p, follower.rejoin(p)?)));
        Some(WayState {
            name: follower.course().name.clone(),
            done: now.done,
            left: now.left,
            up: now.up,
            is_off: now.is_off,
            back: back.map_or((0.0, 0.0), |(p, b)| (p.distance(b), p.bearing(b))),
            next: now.next.and_then(|(i, meters)| Some((follower.cue(i)?.clone(), meters))),
            finished: self.arrived,
            plan: self.pacer.as_ref().and_then(Pacer::against),
        })
    }

    /// A starred segment, then the one that ends first, or else the last result.
    fn race(&self) -> Option<RaceState> {
        let all = self.runners.iter().filter_map(|r| Some((!r.racer.segment().starred, r.now.as_ref()?)));
        let on = all.clone().filter(|(_, (_, s))| !s.finished);
        let on = on.min_by(|(s, (_, a)), (t, (_, b))| s.cmp(t).then(a.left.total_cmp(&b.left)));
        on.or_else(|| all.max_by(|(_, (a, _)), (_, (b, _))| a.total_cmp(b))).map(|(_, (_, s))| s.clone())
    }

    /// Compares the runner with the best times on the segments.
    fn race_on(&mut self, live: &Live, out: &mut Vec<Effect>) {
        let (Some(pos), Some(accuracy)) = (live.pos, live.accuracy) else { return };
        if accuracy > 35.0 {
            return;
        }
        for i in 0..self.runners.len() {
            let (clips, buzz) = self.runners[i].update(live.elapsed_s, pos);
            if buzz {
                out.push(Effect::Buzz(Buzz::Short));
            }
            if !clips.is_empty() && self.plan.cues.events {
                self.wait(clips);
            }
        }
    }

    /// Goes along the route with a fresh position.
    fn guide_along(&mut self, live: &Live, out: &mut Vec<Effect>) {
        let (Some(pos), Some(accuracy)) = (live.pos, live.accuracy) else { return };
        let Some(follower) = &mut self.follower else { return };
        let heard = follower.update(live.elapsed_s, pos, f64::from(accuracy));
        let now = follower.progress();
        if let Some(pacer) = self.pacer.as_mut().filter(|_| !now.is_off && !self.arrived) {
            pacer.update(live.elapsed_s, now.done);
        }
        for news in heard {
            let turn = |i| follower.cue(i).map(|c| c.turn).unwrap_or_default();
            let (clips, buzz) = match news {
                News::Soon { cue, meters } => (cues::turn_soon(turn(cue), meters, self.plan.units), None),
                News::Now { cue } => {
                    let place = follower.cue(cue).and_then(cues::place);
                    (place.map_or_else(|| cues::turn_now(turn(cue)), |p| vec![p.0]), Some(Buzz::Short))
                }
                News::Off { .. } => (cues::one("off-route"), Some(Buzz::Long)),
                News::Back => (cues::one("back-on-route"), Some(Buzz::Short)),
                News::Finished => {
                    self.arrived = true;
                    let mut clips = cues::one("arrived");
                    clips.extend(
                        self.pacer.as_ref().and_then(Pacer::against).map(|p| cues::gap(p.ahead)).unwrap_or_default(),
                    );
                    (clips, Some(Buzz::Long))
                }
            };
            out.extend(buzz.map(Effect::Buzz));
            if !clips.is_empty() {
                out.push(Effect::Turn(clips));
            }
        }
    }

    fn kcal(&self, live: &Live) -> f64 {
        calories(live.sport, live.moving_s, live.avg_speed, None, self.plan.body)
    }

    pub fn input(&mut self, ms: i64, input: &SessionInput) -> Vec<Effect> {
        let mut out = Vec::new();
        match input {
            SessionInput::Sensor(input) => self.sensor(ms, input, &mut out),
        }
        let clips = std::mem::take(&mut self.waiting);
        if !clips.is_empty() {
            out.push(Effect::Cue(clips));
        }
        out
    }

    /// The name of the step that is on, where steps are laps. In a pool the laps are lengths.
    fn step_name(&self) -> Option<String> {
        let guide = self.guide.as_ref().filter(|_| self.plan.settings.pool.is_none())?;
        guide.position().map(|p| p.label)
    }

    fn next_step(&mut self) {
        let name = self.step_name();
        let said = self.guide.as_mut().and_then(Guide::skip);
        if let Some(name) = name {
            self.recorder.end_step(&name);
        }
        self.guide_said(said.into_iter().collect());
    }

    fn sensor(&mut self, ms: i64, input: &Input, out: &mut Vec<Effect>) {
        let laps = self.recorder.laps().len();
        self.stairs.input(ms, input);
        let events = self.recorder.input(ms, input);
        for event in events {
            self.on_event(&event, out);
        }
        if matches!(input, Input::Tick) {
            self.forgotten(out);
        }
        match input {
            Input::Do(Command::Finish) if self.phase() == Phase::Finished => {
                if let Some(name) = self.step_name().filter(|_| self.recorder.laps().len() > laps) {
                    self.recorder.name_lap(&name);
                }
            }
            Input::Do(Command::Lap) => self.next_step(),
            Input::Tick if self.phase() == Phase::Running => self.tick(out),
            _ => {}
        }
    }

    /// Minutes of the present stop.
    pub fn stopped_min(&self) -> Option<u32> {
        let (since, _) = self.still?;
        Some(((self.recorder.live().elapsed_s - since) / 60.0) as u32)
    }

    /// Reminds somebody who has forgotten the recording.
    fn forgotten(&mut self, out: &mut Vec<Effect>) {
        let (now, meters) = (self.recorder.live().elapsed_s, self.recorder.live().meters);
        let stands = matches!(self.phase(), Phase::Paused | Phase::Resting);
        if stands || meters - self.far.0 >= 20.0 {
            self.far = (meters, now);
        }
        // Indoors after a run no place arrives any more, so it does not rest by itself.
        if !stands && (meters <= 0.0 || now - self.far.1 < 60.0) {
            self.still = None;
            return;
        }
        let (since, said) = self.still.get_or_insert((self.far.1, 0));
        if REMIND_S.get(*said).is_some_and(|s| now - *since >= *s) {
            *said += 1;
            out.push(Effect::Buzz(Buzz::Long));
        }
    }

    fn on_event(&mut self, event: &Event, out: &mut Vec<Effect>) {
        let on = self.plan.cues.events;
        let started = !matches!(self.phase(), Phase::Ready | Phase::Finished);
        match event {
            Event::Phase(phase) => {
                let clip = match phase {
                    // Coming back from a rest and the first start both lead here.
                    Phase::Running if self.recorder.live().moving_s < 0.5 => cues::began(self.recorder.live().sport),
                    Phase::Running => "resumed",
                    Phase::Resting | Phase::Paused => "paused",
                    Phase::Finished => cues::ended(self.recorder.live().sport),
                    Phase::Ready => return,
                };
                out.push(Effect::Buzz(Buzz::Short));
                if on {
                    self.wait(cues::one(clip));
                }
                if *phase == Phase::Running && clip != "resumed" {
                    let said = self.guide.as_ref().and_then(Guide::start);
                    self.guide_said(said.into_iter().collect());
                }
            }
            Event::Lap(n, lap) => {
                if lap.by_hand {
                    out.push(Effect::Buzz(Buzz::Short));
                }
                self.notice(Notice::Lap(*n, lap.meters, lap.moving_s));
            }
            Event::SignalFound if on && started => self.wait(cues::one("gps-found")),
            Event::SignalLost if on && started => self.wait(cues::one("gps-lost")),
            _ => {}
        }
    }

    fn notice(&mut self, notice: Notice) {
        self.notices.push((self.recorder.live().moving_s, notice));
    }

    fn wait(&mut self, clips: Clips) {
        self.waiting.extend(clips);
    }

    fn tick(&mut self, out: &mut Vec<Effect>) {
        let live = self.recorder.live();
        if live.heart.is_some() != self.had_heart {
            self.had_heart = live.heart.is_some();
            if self.plan.cues.events {
                self.wait(cues::one(if self.had_heart { "heart-rate-connected" } else { "heart-rate-lost" }));
            }
        }
        let name = self.step_name();
        if let Some(guide) = &mut self.guide {
            let said = guide.tick(live.moving_s, live.meters, live.speed, live.heart, live.power);
            if said.iter().any(|s| matches!(s, Say::Step(_) | Say::Done)) {
                out.push(Effect::Buzz(Buzz::Long));
                if let Some(name) = name {
                    self.recorder.end_step(&name);
                }
            }
            self.guide_said(said);
        }
        if let Some(said) = self.hold.as_mut().and_then(|h| h.tick(live.moving_s, live.speed, live.heart, live.power)) {
            out.push(Effect::Buzz(if said == Say::TooFast { Buzz::Long } else { Buzz::Short }));
            self.guide_said(vec![said]);
        }
        self.guide_along(&live, out);
        self.race_on(&live, out);
        self.goal(&live, out);
        self.regular(&live);
        self.drink(&live, out);
    }

    /// How much of a goal is done, and all of it.
    fn done(&self, goal: Target, live: &Live) -> (f64, f64) {
        match goal {
            Target::Seconds(s) => (live.moving_s, s),
            Target::Meters(m) => (live.meters, m),
            Target::Kcal(kcal) => (self.kcal(live), kcal),
            Target::Minutes(minutes, _) => (self.intense.1, minutes),
        }
    }

    fn goal(&mut self, live: &Live, out: &mut Vec<Effect>) {
        let Some(goal) = self.plan.goal else { return };
        if let Target::Minutes(_, who) = goal {
            let minutes = (live.moving_s - self.intense.0).max(0.0) / 60.0;
            let heart = live.heart.map(f64::from);
            self.intense.1 += match zones::intensity(&who, live.sport, heart, live.speed) {
                Intensity::Light => 0.0,
                Intensity::Moderate => minutes,
                Intensity::Vigorous => 2.0 * minutes,
            };
            self.intense.0 = live.moving_s;
        }
        let (done, all) = self.done(goal, live);
        let done = done / all.max(1.0);
        if done >= 1.0 && !self.goal_said.1 {
            self.goal_said = (true, true);
            self.wait(cues::one("goal-reached"));
        } else if done >= 0.5 && !self.goal_said.0 {
            self.goal_said.0 = true;
            self.wait(cues::one("halfway"));
            if self.plan.and_back {
                self.wait(cues::one("turn-around"));
                self.notice(Notice::TurnRound);
                out.push(Effect::Buzz(Buzz::Long));
            }
        }
    }

    /// The numbers that are read out after every kilometre or a few minutes.
    fn regular(&mut self, live: &Live) {
        let (now, every) = match self.plan.cues.every {
            Every::Never => return,
            Every::Long(n) => (live.meters / self.plan.units.long(), n.max(0.1)),
            Every::Minutes(n) => (live.moving_s / 60.0, n.max(0.5)),
        };
        if now < self.next_cue {
            return;
        }
        while self.next_cue <= now {
            self.next_cue += every;
        }
        let (seconds, meters) = (live.moving_s - self.last_cue.0, live.meters - self.last_cue.1);
        self.last_cue = (live.moving_s, live.meters);
        let split = (seconds > 0.0 && meters > 0.0).then_some(meters / seconds);
        let mut clips = cues::progress(live, split, self.plan.units, &self.plan.cues);
        if !self.arrived {
            clips.extend(self.pacer.as_ref().and_then(Pacer::against).map(|p| cues::gap(p.ahead)).unwrap_or_default());
        }
        self.wait(clips);
    }

    /// Thirst goes on while the runner stands, so this counts the breaks too. A long break is one reminder.
    fn drink(&mut self, live: &Live, out: &mut Vec<Effect>) {
        let Some(minutes) = self.plan.cues.drink.filter(|m| *m > 0) else { return };
        let due = (live.elapsed_s / 60.0 / f64::from(minutes)) as u32;
        if due > self.drinks {
            self.drinks = due;
            self.notice(Notice::Drink);
            self.wait(cues::one("drink"));
            out.push(Effect::Buzz(Buzz::Short));
        }
    }

    fn guide_said(&mut self, said: Vec<Say>) {
        for say in said {
            match say {
                Say::Step(placed) => self.wait(cues::step(&placed)),
                Say::Soon(_) => self.wait(cues::one("ten-seconds")),
                Say::TooSlow => self.wait(cues::one("speed-up")),
                Say::TooFast => self.wait(cues::one("slow-down")),
                Say::Back => {
                    let pace = matches!(self.hold.as_ref().map(Hold::goal), Some(Goal::Speed(..)));
                    self.wait(cues::one(if pace { "good-pace" } else { "keep-going" }));
                }
                Say::Done => self.wait(cues::one("goal-reached")),
            }
        }
    }

    /// The recording so far.
    pub fn recording(&self) -> Recording {
        let mut summary = self.recorder.summary();
        summary.kcal = Some(calories(
            self.plan.settings.sport,
            summary.moving_s,
            summary.avg_speed,
            summary.avg_heart,
            self.plan.body,
        ));
        let mut activity = Activity {
            id: self.plan.id.clone(),
            sport: self.plan.settings.sport,
            start_ms: self.recorder.start_ms(),
            offset_min: self.plan.offset_min,
            source: "paceborne".into(),
            gear: self.plan.gear.clone(),
            laps: self.recorder.laps().to_vec(),
            summary,
            ..Activity::default()
        };
        if let Some(workout) = &self.plan.workout {
            activity.name = workout.name.clone();
            activity.extra.insert("workout".into(), serde_json::to_value(workout).unwrap_or_default());
        }
        if let Some(pool) = self.plan.settings.pool {
            activity.extra.insert("pool_m".into(), pool.into());
        }
        if self.recorder.settings().pace.is_some() && !self.recorder.settings().by_gps() {
            activity.extra.insert("pace_by_hand".into(), true.into());
        }
        if self.recorder.is_by_steps() {
            activity.extra.insert(BY_STEPS.into(), true.into());
        }
        Recording {
            activity,
            points: self.recorder.points().to_vec(),
            learned_stride: self.recorder.learned_stride(),
            floors: self.stairs.climbed.clone(),
        }
    }
}
