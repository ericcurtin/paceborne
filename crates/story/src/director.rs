// SPDX-License-Identifier: Apache-2.0
//! Plays a mission during a run. It is told about time, distance, speed and heart rate once a
//! second and answers with sounds to play and changes to show. It never waits for a clock itself,
//! so a whole run can be played in a test within a moment.

use crate::{
    chase::{Chase, ChaseEnd, ChaseSettings, HowMany, Signs},
    format::{clip_id, Beat, Effort, Kind, Mission, Scene},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Plan {
    Seconds(f64),
    Meters(f64),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Setup {
    pub plan: Plan,
    pub chase: ChaseSettings,
    /// Marks that earlier missions left.
    pub flags: BTreeSet<String>,
    /// Scenes before this one were heard on an earlier run.
    pub from_scene: usize,
    /// Changes what is found on the way.
    pub seed: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tick {
    /// Seconds in motion since the start.
    pub seconds: f64,
    pub meters: f64,
    pub speed: Option<f32>,
    pub heart: Option<f32>,
    /// Steps in a minute.
    pub steps: Option<f32>,
    /// Metres to the nearest crossing that the runner has marked.
    pub crossing: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Sound {
    Voice { clip: String, who: String, style: String, text: String },
    Sfx(String),
    Music(String),
    Pause(f32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    /// Play these one after the other, then report `Director::played` with the number.
    Play {
        number: u32,
        sounds: Vec<Sound>,
    },
    ChaseStarted {
        name: String,
        seconds: u32,
        target: f32,
    },
    /// Sent every second of a chase.
    ChaseMoved {
        closeness: f32,
        gap: f32,
        left: f32,
    },
    ChaseEnded {
        name: String,
        end: ChaseEnd,
    },
    ChoiceOpened {
        id: String,
        options: [String; 2],
        seconds: u32,
    },
    ChoiceClosed {
        id: String,
        option: usize,
    },
    EffortStarted {
        effort: Effort,
        seconds: u32,
    },
    EffortEnded,
    MoveStarted {
        exercise: String,
        seconds: u32,
    },
    MoveEnded,
    Found {
        item: String,
        count: u32,
    },
    Lost {
        item: String,
    },
    Codex(String),
    SceneStarted(usize),
    Finished,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub mission: String,
    pub finished: bool,
    /// The first scene that was not heard.
    pub next_scene: usize,
    pub items: BTreeMap<String, u32>,
    pub flags: BTreeSet<String>,
    pub codex: BTreeSet<String>,
    pub escaped: u32,
    pub caught: u32,
    pub choices: BTreeMap<String, usize>,
}

impl Outcome {
    /// Adds the marks of this mission. A choice made again replaces the one before.
    pub fn flags_into(&self, flags: &mut BTreeSet<String>) {
        for flag in &self.flags {
            if let Some(name) = flag.strip_suffix("-a") {
                flags.remove(&format!("{name}-b"));
            } else if let Some(name) = flag.strip_suffix("-b") {
                flags.remove(&format!("{name}-a"));
            }
        }
        flags.extend(self.flags.iter().cloned());
    }
}

#[derive(Debug)]
enum Doing {
    Nothing,
    Playing { number: u32, since: f64 },
    Chasing { chase: Chase, name: String, win: Vec<Beat>, lose: Vec<Beat> },
    Choosing { id: String, left: f32, usual: Option<f32>, quick: f32, a: Vec<Beat>, b: Vec<Beat> },
    Effort { left: f32 },
    Moving { left: f32 },
}

/// Seconds of the runner's own music that are left between two scenes.
const REST: f64 = 40.0;
/// Seconds of motion between two finds.
const FIND: f64 = 150.0;
/// Seconds between two chases that belong to no scene, for those who want many.
const STRAY: f64 = 300.0;
/// How long one of them lasts.
const STRAY_LONG: u32 = 45;
/// No chase begins this close to a marked crossing, in metres, and one that is on ends at half of it.
const CROSSING: f32 = 150.0;
/// Seconds between two parts of a mission that has no fixed end, and between its finds.
const SUPPLY_REST: f64 = 240.0;
const SUPPLY_FIND: f64 = 75.0;

pub struct Director {
    mission: Mission,
    setup: Setup,
    queue: VecDeque<Beat>,
    doing: Doing,
    scene: usize,
    quiet_since: f64,
    last: Tick,
    recent: VecDeque<Signs>,
    next_find: f64,
    /// Chases of the mission that have come up.
    met: usize,
    next_stray: f64,
    number: u32,
    random: u64,
    outcome: Outcome,
    /// The last scene has begun.
    ending: bool,
    /// A scene has begun and not ended.
    open: bool,
    /// The run has ended. No more time passes, so nothing may wait for it.
    over: bool,
    /// Seconds of exercises that are behind the runner, in a session for at home.
    worked: f32,
}

/// The seconds of a scene in which somebody does something.
fn work(scene: &Scene) -> f32 {
    let seconds = |b: &Beat| match b {
        Beat::Effort { seconds, .. } | Beat::Move { seconds, .. } => *seconds as f32,
        _ => 0.0,
    };
    scene.beats.iter().map(seconds).sum()
}

fn median(values: impl Iterator<Item = f32>) -> Option<f32> {
    let mut all: Vec<f32> = values.collect();
    all.sort_by(f32::total_cmp);
    all.get(all.len() / 2).copied()
}

impl Director {
    pub fn new(mission: Mission, setup: Setup) -> Director {
        // A mission without a fixed end begins anew each time.
        let from = if mission.kind == Kind::Supply { 0 } else { setup.from_scene };
        let scene = from.min(mission.scenes.len());
        Director {
            worked: mission.scenes[..scene].iter().map(work).sum(),
            outcome: Outcome { mission: mission.id.clone(), next_scene: scene, ..Outcome::default() },
            random: setup.seed | 1,
            mission,
            setup,
            queue: VecDeque::new(),
            doing: Doing::Nothing,
            scene,
            quiet_since: -REST,
            last: Tick::default(),
            recent: VecDeque::new(),
            next_find: FIND * 0.6,
            met: 0,
            next_stray: STRAY * 0.6,
            number: 0,
            ending: false,
            open: false,
            over: false,
        }
    }

    pub fn mission(&self) -> &Mission {
        &self.mission
    }

    pub fn outcome(&self) -> &Outcome {
        &self.outcome
    }

    /// The number of the last sounds that were played.
    pub fn number(&self) -> u32 {
        self.number
    }

    /// The sounds of a mission that follows another one have higher numbers.
    pub fn count_from(&mut self, number: u32) {
        self.number = number;
    }

    /// It goes on until the runner stops.
    pub fn is_open(&self) -> bool {
        self.mission.kind == Kind::Supply
    }

    /// It is done in a room: one scene follows the other, and nobody comes after anybody.
    pub fn is_home(&self) -> bool {
        self.mission.kind == Kind::Home
    }

    /// The runner leaves out the exercise that is on.
    pub fn skip(&mut self) {
        if let Doing::Moving { left } | Doing::Effort { left } = &mut self.doing {
            self.worked += *left;
            *left = 0.0;
        }
    }

    /// The exercise that comes next in a session for at home.
    pub fn coming(&self) -> Option<&str> {
        let later = self.mission.scenes.iter().skip(self.outcome.next_scene).flat_map(|s| &s.beats);
        self.queue.iter().chain(later.filter(|_| self.is_home())).find_map(|b| match b {
            Beat::Move { exercise, .. } => Some(exercise.as_str()),
            _ => None,
        })
    }

    /// The part of the planned run that is done. One without a fixed end is never done.
    pub fn progress(&self) -> f64 {
        if self.is_open() {
            return 0.0;
        }
        if self.is_home() {
            let all: f32 = self.mission.scenes.iter().map(work).sum();
            return if self.outcome.finished { 1.0 } else { f64::from((self.worked / all.max(1.0)).min(1.0)) };
        }
        match self.setup.plan {
            Plan::Seconds(all) => self.last.seconds / all.max(1.0),
            Plan::Meters(all) => self.last.meters / all.max(1.0),
        }
    }

    pub fn is_finished(&self) -> bool {
        self.outcome.finished
    }

    /// True while a scene is playing or waits for the runner.
    pub fn is_busy(&self) -> bool {
        !matches!(self.doing, Doing::Nothing) || !self.queue.is_empty()
    }

    pub fn is_chasing(&self) -> bool {
        matches!(self.doing, Doing::Chasing { .. })
    }

    /// The share of the run at which the next scene begins.
    pub fn next_scene_at(&self) -> Option<f32> {
        self.mission.scenes.get(self.scene).map(|s| s.when.share())
    }

    fn next_random(&mut self, below: usize) -> usize {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random % below.max(1) as u64) as usize
    }

    pub fn tick(&mut self, tick: Tick) -> Vec<Action> {
        let dt = (tick.seconds - self.last.seconds).clamp(0.0, 5.0);
        self.last = tick;
        let mut out = Vec::new();
        if !self.is_chasing() {
            self.recent.push_back(Signs { speed: tick.speed, heart: tick.heart, steps: tick.steps });
            if self.recent.len() > 180 {
                self.recent.pop_front();
            }
        }
        self.go_on(dt as f32, &mut out);
        if matches!(self.doing, Doing::Nothing) && self.queue.is_empty() {
            self.start_scene(false, &mut out);
            if !self.is_busy() && !self.is_home() {
                self.stray();
            }
            if !self.is_busy() && !self.is_home() {
                self.find(&mut out);
            }
        }
        self.advance(&mut out);
        out
    }

    /// The sounds of `Action::Play` with this number have ended, or could not be played.
    pub fn played(&mut self, number: u32) -> Vec<Action> {
        let mut out = Vec::new();
        if matches!(self.doing, Doing::Playing { number: n, .. } if n == number) {
            self.doing = Doing::Nothing;
            self.quiet_since = self.last.seconds;
            self.advance(&mut out);
        }
        out
    }

    /// The runner chose with a button.
    pub fn choose(&mut self, option: usize) -> Vec<Action> {
        let mut out = Vec::new();
        self.close_choice(option, &mut out);
        self.advance(&mut out);
        out
    }

    /// The run ends now. The last scene is still played when most of the mission was heard.
    pub fn finish(&mut self) -> Vec<Action> {
        let mut out = Vec::new();
        // A mission with one long scene is not heard while that scene is still going on.
        let last_is_next = self.scene + 1 >= self.mission.scenes.len();
        let enough = self.is_open() && self.last.seconds >= 60.0;
        let heard = (last_is_next && !self.is_busy()) || self.progress() >= 0.75 || enough;
        if !self.outcome.finished && !self.ending && heard {
            self.queue.clear();
            self.doing = Doing::Nothing;
            self.scene = self.scene.max(self.mission.scenes.len() - 1);
            self.start_scene(true, &mut out);
        }
        self.over = true;
        match &mut self.doing {
            Doing::Chasing { win, .. } => {
                for beat in std::mem::take(win).into_iter().rev() {
                    self.queue.push_front(beat);
                }
                self.doing = Doing::Nothing;
            }
            Doing::Choosing { .. } => self.close_choice(1, &mut out),
            Doing::Effort { .. } | Doing::Moving { .. } => self.doing = Doing::Nothing,
            Doing::Nothing | Doing::Playing { .. } => {}
        }
        // A scene that was not the last is left where it is.
        if self.ending {
            self.advance(&mut out);
        } else {
            self.queue.clear();
            self.doing = Doing::Nothing;
        }
        out
    }

    /// The last scene was cut off. It counts, because everything asked of the runner is done.
    pub fn close(&mut self) {
        if self.ending {
            self.outcome.finished = true;
            self.outcome.next_scene = self.mission.scenes.len();
        }
    }

    fn start_scene(&mut self, now: bool, out: &mut Vec<Action>) {
        let last = self.mission.scenes.len().saturating_sub(1);
        if self.is_open() && !now && self.scene > 0 {
            if self.last.seconds - self.quiet_since < SUPPLY_REST {
                return;
            }
            // The parts between the first and the last go round until the runner has had enough.
            if self.scene >= last {
                self.scene = 1;
            }
            if self.scene >= last {
                return;
            }
        }
        let Some(scene) = self.mission.scenes.get(self.scene) else { return };
        let due = self.is_open() || self.is_home() || self.progress() >= f64::from(scene.when.share());
        let rested = self.is_home() || self.last.seconds - self.quiet_since >= REST;
        if now || (due && rested) {
            self.queue.extend(scene.beats.iter().cloned());
            self.ending = self.scene + 1 == self.mission.scenes.len();
            self.open = true;
            out.push(Action::SceneStarted(self.scene));
            self.scene += 1;
        }
    }

    /// Now and then somebody comes after the runner between two scenes, when many chases are wanted.
    fn stray(&mut self) {
        let wanted = self.setup.chase.on && self.setup.chase.many == HowMany::Many;
        let rested = self.last.seconds - self.quiet_since >= REST;
        // Nobody comes any more once the last scene has begun, however long the run goes on.
        let ended = self.scene >= self.mission.scenes.len();
        let near = self.last.crossing.is_some_and(|m| m < CROSSING);
        if !wanted
            || !rested
            || ended
            || near
            || self.is_open()
            || self.mission.is_quiet()
            || self.last.seconds < self.next_stray
        {
            return;
        }
        self.next_stray = self.last.seconds + STRAY + self.next_random(120) as f64;
        self.queue.extend([
            Beat::Sfx("drift-near".into()),
            Beat::Chase { name: "stray".into(), seconds: STRAY_LONG, win: Vec::new(), lose: Vec::new() },
        ]);
    }

    /// With few chases the second, the fourth and so on do not come.
    fn left_out(&mut self) -> bool {
        self.met += 1;
        self.setup.chase.many == HowMany::Few && self.met % 2 == 0
    }

    fn find(&mut self, out: &mut Vec<Action>) {
        if self.last.seconds < self.next_find || self.ending {
            return;
        }
        let more = self.next_random(60) as f64;
        self.next_find = self.last.seconds + if self.is_open() { SUPPLY_FIND } else { FIND } - 30.0 + more;
        let common = crate::base::ITEMS;
        let wanted = self.mission.want.len();
        // Half of the finds are what the mission is after.
        let item = if wanted > 0 && self.next_random(2) == 0 {
            let n = self.next_random(wanted);
            self.mission.want[n].clone()
        } else {
            common[self.next_random(common.len())].id.to_string()
        };
        *self.outcome.items.entry(item.clone()).or_default() += 1;
        out.push(Action::Found { item, count: 1 });
    }

    /// Time passes for whatever the runner is asked to do.
    fn go_on(&mut self, dt: f32, out: &mut Vec<Action>) {
        match &mut self.doing {
            Doing::Nothing => {}
            Doing::Playing { since, .. } => {
                // Sound that never reports back must not hold up the story for ever.
                if self.last.seconds - *since > 600.0 {
                    self.doing = Doing::Nothing;
                }
            }
            Doing::Chasing { chase, name, win, lose } => {
                let Tick { speed, heart, steps, crossing, .. } = self.last;
                let near = crossing.is_some_and(|m| m < CROSSING / 2.0);
                let end = if near { Some(ChaseEnd::CalledOff) } else { chase.step(dt, Signs { speed, heart, steps }) };
                out.push(Action::ChaseMoved { closeness: chase.closeness(), gap: chase.gap(), left: chase.left() });
                let Some(end) = end else { return };
                let (name, next) = (name.clone(), if end == ChaseEnd::Caught { lose } else { win });
                for beat in std::mem::take(next).into_iter().rev() {
                    self.queue.push_front(beat);
                }
                out.push(Action::ChaseEnded { name, end });
                self.doing = Doing::Nothing;
                if end == ChaseEnd::Caught {
                    self.outcome.caught += 1;
                    let most = self.outcome.items.iter().max_by_key(|(_, n)| **n).map(|(item, _)| item.clone());
                    if let Some(item) = most {
                        let left = self.outcome.items.get_mut(&item).map_or(0, |n| {
                            *n -= 1;
                            *n
                        });
                        if left == 0 {
                            self.outcome.items.remove(&item);
                        }
                        out.push(Action::Lost { item });
                    }
                } else {
                    self.outcome.escaped += 1;
                }
            }
            Doing::Choosing { left, usual, quick, .. } => {
                *left -= dt;
                // Speeding up for a few seconds picks the first option without touching anything.
                if let (Some(now), Some(usual)) = (self.last.speed, *usual) {
                    *quick = if now > usual * 1.12 + 0.05 { *quick + dt } else { 0.0 };
                }
                if *quick >= 4.0 {
                    self.close_choice(0, out);
                } else if *left <= 0.0 {
                    self.close_choice(1, out);
                }
            }
            Doing::Effort { left } => {
                *left -= dt;
                self.worked += dt;
                if *left <= 0.0 {
                    self.doing = Doing::Nothing;
                    out.push(Action::EffortEnded);
                }
            }
            Doing::Moving { left } => {
                *left -= dt;
                self.worked += dt;
                if *left <= 0.0 {
                    self.doing = Doing::Nothing;
                    out.push(Action::MoveEnded);
                    self.find(out);
                }
            }
        }
    }

    fn usual_speed(&self) -> Option<f32> {
        median(self.recent.iter().filter_map(|r| r.speed).filter(|s| *s > 0.3))
    }

    fn close_choice(&mut self, option: usize, out: &mut Vec<Action>) {
        let Doing::Choosing { id, a, b, .. } = &mut self.doing else { return };
        let option = option.min(1);
        let (id, beats) = (std::mem::take(id), std::mem::take(if option == 0 { a } else { b }));
        for beat in beats.into_iter().rev() {
            self.queue.push_front(beat);
        }
        let mark = format!("{id}-{}", ["a", "b"][option]);
        self.setup.flags.insert(mark.clone());
        self.outcome.flags.insert(mark);
        self.outcome.choices.insert(id.clone(), option);
        out.push(Action::ChoiceClosed { id, option });
        self.doing = Doing::Nothing;
    }

    /// Works through the queue until something takes time.
    fn advance(&mut self, out: &mut Vec<Action>) {
        if !matches!(self.doing, Doing::Nothing) {
            return;
        }
        let mut sounds = Vec::new();
        while let Some(beat) = self.queue.pop_front() {
            let sound = match beat {
                Beat::Say { who, style, text } => {
                    let clip = clip_id(&self.mission.id, &who, &style, &text);
                    Some(Sound::Voice { clip, who, style, text })
                }
                Beat::Sfx(name) => Some(Sound::Sfx(name)),
                Beat::Music(name) => Some(Sound::Music(name)),
                Beat::Pause(s) => Some(Sound::Pause(s)),
                Beat::Give { item, count } => {
                    *self.outcome.items.entry(item.clone()).or_default() += count;
                    out.push(Action::Found { item, count });
                    None
                }
                Beat::Set(flag) => {
                    self.setup.flags.insert(flag.clone());
                    self.outcome.flags.insert(flag);
                    None
                }
                Beat::Codex(page) => {
                    self.outcome.codex.insert(page.clone());
                    out.push(Action::Codex(page));
                    None
                }
                Beat::If { flag, yes, no } => {
                    let next = if self.setup.flags.contains(&flag) { yes } else { no };
                    for beat in next.into_iter().rev() {
                        self.queue.push_front(beat);
                    }
                    None
                }
                Beat::Chase { .. } if !self.setup.chase.on => {
                    // Without chases the story goes on as if the runner had got away.
                    if let Beat::Chase { win, .. } = beat {
                        for beat in win.into_iter().rev() {
                            self.queue.push_front(beat);
                        }
                    }
                    None
                }
                Beat::Chase { win, .. }
                    if self.over
                        || (sounds.is_empty() && self.last.crossing.is_some_and(|m| m < CROSSING))
                        || (sounds.is_empty() && self.left_out()) =>
                {
                    for beat in win.into_iter().rev() {
                        self.queue.push_front(beat);
                    }
                    None
                }
                Beat::Choice { id, a, b, .. } if self.over => {
                    self.doing = Doing::Choosing { id, left: 0.0, usual: None, quick: 0.0, a, b };
                    self.close_choice(1, out);
                    None
                }
                Beat::Effort { .. } | Beat::Move { .. } if self.over => None,
                // These take time, so what was said before them is played first.
                timed if !sounds.is_empty() => {
                    self.queue.push_front(timed);
                    break;
                }
                Beat::Chase { name, seconds, win, lose } => {
                    let before = Signs {
                        speed: self.usual_speed(),
                        heart: median(self.recent.iter().filter_map(|r| r.heart)),
                        steps: median(self.recent.iter().filter_map(|r| r.steps)),
                    };
                    let chase = Chase::new(seconds, before, self.setup.chase);
                    out.push(Action::ChaseStarted { name: name.clone(), seconds, target: chase.target() });
                    self.doing = Doing::Chasing { chase, name, win, lose };
                    return;
                }
                Beat::Choice { id, seconds, options, a, b } => {
                    let usual = self.usual_speed();
                    out.push(Action::ChoiceOpened { id: id.clone(), options, seconds });
                    self.doing = Doing::Choosing { id, left: seconds as f32, usual, quick: 0.0, a, b };
                    return;
                }
                Beat::Effort { effort, seconds } => {
                    out.push(Action::EffortStarted { effort, seconds });
                    self.doing = Doing::Effort { left: seconds as f32 };
                    return;
                }
                Beat::Move { exercise, seconds } => {
                    out.push(Action::MoveStarted { exercise, seconds });
                    self.doing = Doing::Moving { left: seconds as f32 };
                    return;
                }
            };
            sounds.extend(sound);
        }
        if !sounds.is_empty() {
            self.number += 1;
            self.doing = Doing::Playing { number: self.number, since: self.last.seconds };
            out.push(Action::Play { number: self.number, sounds });
        } else if self.open {
            self.open = false;
            self.outcome.next_scene = self.scene;
            self.quiet_since = self.last.seconds;
            if self.ending && !self.outcome.finished {
                self.outcome.finished = true;
                self.ending = false;
                out.push(Action::Finished);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::parse;

    fn mission() -> Mission {
        parse(
            r#"mission t
title T
want rope
scene start
  IONA: Hello.
  sfx radio-off
  give rope 3
scene 30%
  IONA: Run!
  chase walkers 60
  win
    IONA: Away.
    set clean
  lose
    IONA: Caught.
  end
  choice road 20 "Bridge" "Tunnel"
  a
    IONA: Bridge.
  b
    IONA: Tunnel.
  end
scene 60%
  if clean
    IONA: Clean.
  else
    IONA: Not clean.
  end
scene end
  IONA: Home.
"#,
        )
        .unwrap()
    }

    #[test]
    fn few_and_many_chases() {
        let chases = |many, scenes: usize| {
            let run =
                "scene 20%\n  IONA: Run!\n  chase walkers 60\n  win\n    IONA: Away.\n  lose\n    IONA: No.\n  end\n";
            let mut text = "mission t\ntitle T\nscene start\n  IONA: Hello.\n".to_string();
            for i in 0..scenes {
                text += &run.replace("20%", &format!("{}%", 20 + i * 20));
            }
            text += "scene end\n  IONA: Home.\n";
            let mut setup = setup(30.0);
            setup.chase.many = many;
            let mut d = Director::new(parse(&text).unwrap(), setup);
            let (said, all) = play(&mut d, 2000, |_, _| 2.5);
            assert!(d.is_finished(), "{many:?}");
            assert_eq!(said.iter().filter(|s| *s == "Run!").count(), scenes);
            let ended = all.iter().position(|a| *a == Action::Finished).unwrap();
            assert!(!all[ended..].iter().any(|a| matches!(a, Action::ChaseStarted { .. })), "a chase after the end");
            all.iter().filter(|a| matches!(a, Action::ChaseStarted { .. })).count()
        };
        assert_eq!((chases(HowMany::Few, 3), chases(HowMany::Normal, 3)), (2, 3));
        assert_eq!((chases(HowMany::Few, 1), chases(HowMany::Normal, 0)), (1, 0));
        assert!((2..=5).contains(&chases(HowMany::Many, 0)));
        assert!(chases(HowMany::Many, 3) > 3);
    }

    #[test]
    fn nobody_comes_while_the_voices_lead() {
        let text = "mission t\ntitle T\nscene start\n  IONA: Run.\n  effort steady 60\n  IONA: Walk.\nscene end\n  IONA: Home.\n";
        let mut setup = setup(30.0);
        setup.chase.many = HowMany::Many;
        let mut d = Director::new(parse(text).unwrap(), setup);
        let (_, all) = play(&mut d, 2000, |_, _| 2.5);
        assert!(d.is_finished() && !all.iter().any(|a| matches!(a, Action::ChaseStarted { .. })));
    }

    fn setup(minutes: f64) -> Setup {
        Setup {
            plan: Plan::Seconds(minutes * 60.0),
            chase: ChaseSettings::default(),
            flags: BTreeSet::new(),
            from_scene: 0,
            seed: 7,
        }
    }

    /// Plays a run. `speed` is told the second and whether a chase is on. Returns what was said.
    fn play(d: &mut Director, seconds: u32, speed: impl Fn(u32, bool) -> f32) -> (Vec<String>, Vec<Action>) {
        let (mut said, mut all, mut meters, mut sounding) = (Vec::new(), Vec::new(), 0.0, None);
        for s in 0..seconds {
            let v = speed(s, d.is_chasing());
            meters += f64::from(v);
            let mut actions = d.tick(Tick { seconds: f64::from(s), meters, speed: Some(v), ..Tick::default() });
            if let Some((number, until)) = sounding {
                if s >= until {
                    sounding = None;
                    actions.extend(d.played(number));
                }
            }
            for a in &actions {
                if let Action::Play { number, sounds } = a {
                    assert!(sounding.is_none(), "two scenes at once");
                    sounding = Some((*number, s + 5));
                    said.extend(sounds.iter().filter_map(|x| match x {
                        Sound::Voice { text, .. } => Some(text.clone()),
                        _ => None,
                    }));
                }
            }
            all.extend(actions);
        }
        (said, all)
    }

    #[test]
    fn plays_the_story_of_somebody_who_speeds_up() {
        let mut d = Director::new(mission(), setup(20.0));
        let (said, all) = play(&mut d, 1300, |_, chase| if chase { 3.2 } else { 2.5 });
        assert_eq!(said, ["Hello.", "Run!", "Away.", "Tunnel.", "Clean.", "Home."]);
        assert!(d.is_finished() && all.contains(&Action::Finished));
        assert_eq!((d.outcome().escaped, d.outcome().caught), (1, 0));
        assert!(d.outcome().items["rope"] >= 3);
        assert_eq!(d.outcome().choices["road"], 1);
        assert_eq!(d.outcome().next_scene, 4);
    }

    #[test]
    fn a_session_at_home_needs_no_steps() {
        let text = "mission h\ntitle H\nkind home\nminutes 5\nscene start\n  IONA: Sit back.\n  move squat 40\n  \
                    IONA: Now the wall.\n  move wall-push-up 40\nscene 50%\n  IONA: Again.\n  move squat 40\n\
                    scene end\n  IONA: Done.\n";
        let run = || Director::new(parse(text).unwrap(), setup(5.0));
        let mut d = run();
        let (said, all) = play(&mut d, 200, |_, _| 0.0);
        assert_eq!(said, ["Sit back.", "Now the wall.", "Again.", "Done."]);
        assert!(d.is_finished() && (d.progress() - 1.0).abs() < 1e-6);
        let begun = |a: &&Action| matches!(a, Action::MoveStarted { .. });
        assert_eq!(all.iter().filter(begun).count(), 3);
        // One thing is found, and only when an exercise is over.
        let found = all.iter().position(|a| matches!(a, Action::Found { .. })).unwrap();
        assert!(matches!(all[found - 1], Action::MoveEnded), "{all:?}");
        assert_eq!(d.outcome().items.values().sum::<u32>(), 1);

        // One that is left out ends at once and counts as done.
        let mut d = run();
        play(&mut d, 10, |_, _| 0.0);
        d.skip();
        assert!((d.progress() - 1.0 / 3.0).abs() < 1e-6, "{}", d.progress());
        assert!(d.finish().is_empty(), "too early for the end");
    }

    #[test]
    fn a_steady_walker_loses_something_and_the_story_goes_on() {
        let mut d = Director::new(mission(), setup(20.0));
        let (said, all) = play(&mut d, 1300, |_, _| 1.3);
        assert_eq!(said, ["Hello.", "Run!", "Caught.", "Tunnel.", "Not clean.", "Home."]);
        assert!(all.iter().any(|a| matches!(a, Action::Lost { .. })));
    }

    #[test]
    fn speeding_up_chooses_the_first_way() {
        let mut d = Director::new(mission(), setup(20.0));
        let (said, _) = play(&mut d, 1300, |s, _| if (400..600).contains(&s) { 3.4 } else { 2.5 });
        assert!(said.contains(&"Bridge.".to_string()), "{said:?}");
    }

    #[test]
    fn a_run_that_ends_early_can_go_on_later() {
        let mut d = Director::new(mission(), setup(20.0));
        play(&mut d, 700, |_, _| 2.5);
        assert!(d.finish().is_empty() && !d.is_finished());
        let from = d.outcome().next_scene;
        assert_eq!(from, 2);
        let mut d = Director::new(mission(), Setup { from_scene: from, ..setup(20.0) });
        let (said, _) = play(&mut d, 1300, |_, _| 2.5);
        assert_eq!(said, ["Not clean.", "Home."]);
    }

    #[test]
    fn stopping_near_the_end_still_plays_the_last_scene() {
        let mut d = Director::new(mission(), setup(20.0));
        play(&mut d, 1000, |_, _| 2.5);
        let last = d.finish();
        assert!(matches!(&last[1], Action::Play { sounds, .. } if sounds.len() == 1), "{last:?}");
        let Action::Play { number, .. } = last[1] else { panic!() };
        assert_eq!(d.played(number), [Action::Finished]);
    }

    #[test]
    fn a_last_scene_that_asks_for_something_ends_without_time() {
        let text = "mission t\ntitle T\nscene start\n  IONA: Go.\nscene end\n  IONA: One.\n  effort easy 60\n  chase x 60\n  win\n    IONA: Two.\n  lose\n    IONA: No.\n  end\n  choice y 20 \"A\" \"B\"\n  a\n    IONA: No.\n  b\n    IONA: Three.\n  end\n";
        for seconds in [700, 725, 760, 800] {
            let mut d = Director::new(parse(text).unwrap(), setup(12.0));
            play(&mut d, seconds, |_, _| 2.0);
            let mut actions = d.finish();
            while !d.is_finished() {
                let Some(Action::Play { number, .. }) = actions.iter().find(|a| matches!(a, Action::Play { .. }))
                else {
                    // What was heard before the end is still playing.
                    actions = d.played(d.number);
                    continue;
                };
                actions = d.played(*number);
            }
            assert_eq!(d.outcome().next_scene, 2);
        }
    }

    #[test]
    fn leaving_a_long_scene_early_does_not_finish_the_mission() {
        let text = "mission t\ntitle T\nscene start\n  IONA: Run.\n  effort steady 600\nscene end\n  IONA: Done.\n";
        let mut d = Director::new(parse(text).unwrap(), setup(12.0));
        play(&mut d, 100, |_, _| 2.0);
        assert!(d.finish().is_empty() && !d.is_finished());
        assert_eq!(d.outcome().next_scene, 0);
        let mut d = Director::new(parse(text).unwrap(), setup(12.0));
        play(&mut d, 640, |_, _| 2.0);
        assert!(matches!(&d.finish()[1], Action::Play { .. }));
    }

    #[test]
    fn nobody_is_chased_over_a_marked_crossing() {
        let run = |far: fn(bool) -> f32| {
            let mut d = Director::new(mission(), setup(20.0));
            let mut all = Vec::new();
            for s in 0..1300 {
                let crossing = Some(far(d.is_chasing()));
                let actions = d.tick(Tick { seconds: f64::from(s), speed: Some(2.5), crossing, ..Tick::default() });
                for a in &actions {
                    if let Action::Play { number, .. } = a {
                        all.extend(d.played(*number));
                    }
                }
                all.extend(actions);
            }
            assert!(d.is_finished() && d.outcome().flags.contains("clean") && d.outcome().caught == 0);
            let ended = all.iter().find_map(|a| match a {
                Action::ChaseEnded { end, .. } => Some(*end),
                _ => None,
            });
            (all.iter().filter(|a| matches!(a, Action::ChaseStarted { .. })).count(), ended)
        };
        assert_eq!(run(|_| 100.0), (0, None));
        assert_eq!(run(|on| if on { 60.0 } else { 900.0 }), (1, Some(ChaseEnd::CalledOff)));
    }

    #[test]
    fn a_supply_mission_goes_on_until_the_runner_stops() {
        let text = "mission t\ntitle T\nkind supply\nscene start\n  IONA: Go.\nscene 30%\n  IONA: One.\nscene 60%\n  IONA: Two.\nscene end\n  IONA: Home.\n";
        let mut d = Director::new(parse(text).unwrap(), setup(20.0));
        let (said, all) = play(&mut d, 1400, |_, _| 1.3);
        assert_eq!(said, ["Go.", "One.", "Two.", "One.", "Two.", "One."]);
        assert!(all.iter().filter(|a| matches!(a, Action::Found { .. })).count() > 14);
        assert!(!d.is_finished() && d.progress() == 0.0);
        let last = d.finish();
        let Some(Action::Play { number, sounds }) = last.last() else { panic!("{last:?}") };
        assert!(matches!(&sounds[..], [Sound::Voice { text, .. }] if text == "Home."));
        assert_eq!(d.played(*number), [Action::Finished]);
    }

    #[test]
    fn works_without_chases_and_without_speed() {
        let mut s = setup(20.0);
        s.chase.on = false;
        let mut d = Director::new(mission(), s);
        let (said, _) = play(&mut d, 1300, |_, _| 1.0);
        assert_eq!(said[2], "Away.");
        let mut d = Director::new(mission(), setup(20.0));
        for s in 0..1300 {
            let actions = d.tick(Tick { seconds: f64::from(s), ..Tick::default() });
            for a in actions {
                if let Action::Play { number, .. } = a {
                    d.played(number);
                }
            }
        }
        assert!(d.is_finished() && d.outcome().escaped == 1);
    }
}
