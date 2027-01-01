// SPDX-License-Identifier: Apache-2.0
use crate::{
    link::{now_ms, MusicAsk},
    wrist::Shown,
};
use paceborne_audio::{songs, Beat, Own, Pack, Player, Playing, Songs, Voices};
use paceborne_core::{geo::Pos, sport::Rate, track::way_live, Command, Input, Phase};
use paceborne_device::{wrist, Load, Reading, Sensors, Wish};
use paceborne_formats::course::Course;
use paceborne_session::{cues, Buzz, Coach, Effect, Journal, Music, Plan, Session, SessionInput, State};
use paceborne_store::{
    profile::{Headset, OtherSound, Sensor},
    Store, StoreError,
};
use paceborne_words::{t, value};
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

const JOURNAL: &str = "run.journal";
/// The folder for lines that the phone speaks.
pub const SPOKEN: &str = "spoken";
/// After this many seconds the last scene is cut off.
const LAST_SCENE: i64 = 240;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Order {
    Buzz(Buzz),
    /// Bytes for a machine that is steered.
    Write {
        address: String,
        number: u16,
        bytes: Vec<u8>,
    },
    /// Everything is saved and said; the host may close.
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeviceState {
    #[default]
    Searching,
    Connected,
    Lost,
}

/// A sensor that belongs to this run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    pub address: String,
    pub name: String,
    pub state: DeviceState,
    pub battery: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub state: State,
    /// The activity, once it is saved.
    pub saved: Option<String>,
    /// The line of `state.mission.lines` that is heard now.
    pub line: Option<usize>,
    /// What the coach says now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// The sound stands still because of a call or pulled headphones.
    pub held: bool,
    pub devices: Vec<Device>,
    /// A machine that can be steered is connected.
    pub steers: bool,
    /// What it was told.
    pub load: Option<Load>,
    /// Only when it was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub way: Option<Way>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<Course>,
    /// Music for the whole run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<Playing>,
}

/// A part of the way so far.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Way {
    /// Nothing between two places means that they are not joined.
    pub places: Vec<Option<Pos>>,
    /// Where the next part begins.
    pub next: usize,
}

/// The text of the notification during a recording.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub title: String,
    pub text: String,
    pub phase: Phase,
    pub moving_s: f64,
}

/// What the screen leaves in the data folder before it starts the service.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launch {
    pub plan: Plan,
    pub devices: Vec<Sensor>,
    pub other_sound: OtherSound,
    pub headset: Headset,
    /// The notification shows no values.
    pub plain: bool,
    /// Gym machines nearby can read the heart rate.
    pub share_heart: bool,
}

const LAUNCH: &str = "launch.json";

impl Launch {
    pub fn write(&self, dir: &Path) -> io::Result<()> {
        std::fs::write(dir.join(LAUNCH), serde_json::to_vec(self)?)
    }

    pub fn read(dir: &Path) -> Option<Launch> {
        serde_json::from_slice(&std::fs::read(dir.join(LAUNCH)).ok()?).ok()
    }
}

struct Inner {
    session: Session,
    journal: Option<Journal>,
    ended_ms: Option<i64>,
    /// The words of the coach, since when and until when they are to be read.
    said: Option<(String, i64, i64)>,
    saved: bool,
    closed: bool,
    orders: Vec<Order>,
    held: bool,
    devices: Vec<Device>,
    /// The address of the machine that agreed to be steered.
    machine: Option<String>,
    load: Option<Load>,
    wrists: Vec<Wrist>,
    shown: Shown,
    /// The watch asked to begin showing the place, or to end it.
    show: Option<bool>,
}

/// A watch with our app on it, and what it was told last.
struct Wrist {
    address: String,
    phase: Phase,
    text: Vec<u8>,
    ms: i64,
}

impl Inner {
    /// Leaves the words up a little longer than it takes to say them.
    fn read_along(&mut self, ms: i64, clips: &[String]) {
        let new = cues::words(clips);
        if new.is_empty() {
            return;
        }
        let (text, since) = match self.said.take() {
            Some((old, since, _)) if old != new && ms - since < 2000 => (format!("{old} {new}"), since),
            _ => (new, ms),
        };
        let long = text.split(' ').count() as i64 * 450 + 3000;
        self.said = Some((text, since, ms + long));
    }

    fn tell(&mut self, bytes: &[u8]) {
        for wrist in &self.wrists {
            let (address, bytes) = (wrist.address.clone(), bytes.to_vec());
            self.orders.push(Order::Write { address, number: wrist::TELL, bytes });
        }
    }

    /// Changes every two seconds, and a sign of life when nothing changes.
    fn tell_wrists(&mut self, ms: i64) {
        if self.wrists.is_empty() {
            return;
        }
        let state = self.session.state();
        let (phase, text) = (state.live.phase, crate::wrist::words(&state, &self.session.title(), self.shown));
        for wrist in &mut self.wrists {
            let since = ms - wrist.ms;
            if wrist.phase != phase || since >= 5000 || since >= 2000 && wrist.text != text {
                (wrist.phase, wrist.ms, wrist.text) = (phase, ms, text.clone());
                let address = wrist.address.clone();
                self.orders.push(Order::Write { address, number: wrist::TELL, bytes: text.clone() });
            }
        }
    }

    fn wish(&mut self, address: &str, wish: Wish) -> Option<Command> {
        // A watch that stayed connected from the page before does not greet again.
        if wish == Wish::Hello || !self.wrists.iter().any(|w| w.address == address) {
            self.wrists.retain(|w| w.address != address);
            self.wrists.push(Wrist { address: address.into(), phase: Phase::Ready, text: Vec::new(), ms: 0 });
        }
        Some(match wish {
            Wish::Hello => return None,
            Wish::Start => Command::Start,
            Wish::Pause => Command::Pause,
            Wish::Resume => Command::Resume,
            Wish::Lap => Command::Lap,
            Wish::Finish => Command::Finish,
            Wish::Show => {
                self.show = self.shown.map(|on| !on);
                return None;
            }
        })
    }

    fn steer(&mut self) {
        let (Some(address), Some(load)) = (self.machine.clone(), self.load) else { return };
        // Only the last word counts.
        self.orders.retain(|o| !matches!(o, Order::Write { number: paceborne_device::CONTROL, .. }));
        self.orders.push(Order::Write { address, number: paceborne_device::CONTROL, bytes: load.bytes() });
    }
}

pub struct Host {
    dir: PathBuf,
    inner: Mutex<Inner>,
    /// Apart from the rest, so that a slow disk never makes the sound stop.
    player: Mutex<Player>,
    sensors: Mutex<Sensors>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Voice packs in the data folder.
pub fn packs(dir: &Path) -> Vec<Pack> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join("voices"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "pack"))
        .collect();
    files.sort();
    files.iter().filter_map(|file| Pack::open(file).ok()).collect()
}

/// Everything that can speak a line.
pub fn voices(dir: &Path) -> Voices {
    let mut voices = Voices::default();
    voices.set_spoken(dir.join(SPOKEN));
    packs(dir).into_iter().for_each(|pack| voices.add(pack));
    voices
}

fn files(dir: &Path, mixed: bool) -> Own {
    Own::Songs(Songs::new(songs::list(dir), mixed.then(|| now_ms() as u32)))
}

impl Host {
    /// A new run. Nothing is recorded before `Command::Start`.
    pub fn begin(dir: &Path, mut plan: Plan, now_ms: i64) -> io::Result<Host> {
        if plan.id.is_empty() {
            plan.id = paceborne_store::new_id(now_ms);
        }
        let journal = Journal::create(&dir.join(JOURNAL), &plan)?;
        Ok(Host::with(dir, Session::new(plan), Some(journal)))
    }

    /// Goes on with a run that was cut off.
    pub fn resume(dir: &Path) -> io::Result<Option<Host>> {
        let Some((session, last, journal)) = Journal::restore(&dir.join(JOURNAL))? else { return Ok(None) };
        if session.phase() == Phase::Ready {
            journal.remove()?;
            return Ok(None);
        }
        let told = session.is_speaking();
        let host = Host::with(dir, session, Some(journal));
        {
            let mut inner = lock(&host.inner);
            if inner.session.phase() == Phase::Finished {
                inner.ended_ms = Some(last);
            }
        }
        if told {
            // The scene that was playing is lost with the old process; the story goes on after it.
            host.skip_speech(last);
        }
        Ok(Some(host))
    }

    /// A run is waiting to be resumed.
    pub fn is_waiting(dir: &Path) -> bool {
        dir.join(JOURNAL).is_file()
    }

    /// Saves a run that was cut off as it is. Returns the activity.
    pub fn save_left(dir: &Path) -> Result<Option<String>, StoreError> {
        let Some(host) = Host::resume(dir)? else { return Ok(None) };
        let last = {
            let inner = lock(&host.inner);
            let live = inner.session.recorder().live();
            live.start_ms + (live.elapsed_s * 1000.0) as i64
        };
        host.command(last, Command::Finish);
        host.close(last)?;
        let saved = host.status().saved;
        Ok(saved)
    }

    pub fn discard_left(dir: &Path) -> io::Result<()> {
        match std::fs::remove_file(dir.join(JOURNAL)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn with(dir: &Path, session: Session, journal: Option<Journal>) -> Host {
        let mut player = Player::new(voices(dir));
        let loud = session.plan().cues.loud;
        let part = |percent: u8| f32::from(percent.min(100)) / 100.0;
        (player.story_gain, player.cue_gain) = (part(loud.story), part(loud.cues));
        (player.effect_gain, player.music_gain) = (part(loud.effects), part(loud.effects));
        player.own_gain = part(loud.music);
        let coach = session.plan().cues.coach;
        player.pitch = coach.pitch();
        player.voices().set_phone(coach == Coach::Phone);
        match session.plan().cues.music {
            Music::None => {}
            Music::Beat { rate } => player.own(Own::Beat(Box::new(Beat::new(rate)))),
            Music::Files { mixed } => player.own(files(dir, mixed)),
        }
        Host {
            dir: dir.into(),
            player: Mutex::new(player),
            sensors: Mutex::default(),
            inner: Mutex::new(Inner {
                session,
                journal,
                ended_ms: None,
                said: None,
                saved: false,
                closed: false,
                orders: Vec::new(),
                held: false,
                devices: Vec::new(),
                machine: None,
                load: None,
                wrists: Vec::new(),
                shown: None,
                show: None,
            }),
        }
    }

    pub fn add_voices(&self, pack: Pack) {
        lock(&self.player).voices().add(pack);
    }

    /// The listener's own files are in another folder than the recording.
    pub fn files_from(&self, dir: &Path) {
        let music = lock(&self.inner).session.plan().cues.music;
        if let Music::Files { mixed } = music {
            lock(&self.player).own(files(dir, mixed));
        }
    }

    pub fn playing(&self) -> Option<Playing> {
        lock(&self.player).playing()
    }

    pub fn music(&self, ask: MusicAsk) {
        let mut player = lock(&self.player);
        match ask {
            MusicAsk::Stop => player.stop_own(true),
            MusicAsk::Go => player.stop_own(false),
            MusicAsk::Next => player.skip_own(),
        }
    }

    /// What the voice packs do not have.
    pub fn unrecorded(&self) -> Vec<crate::speak::Line> {
        let voices = lock(&self.player).voices().clone();
        crate::speak::missing(lock(&self.inner).session.plan(), &voices)
    }

    /// Says how it is, and gets what the watch asked for since the last time.
    pub fn show_place(&self, shown: Shown) -> Option<bool> {
        let mut inner = lock(&self.inner);
        inner.shown = shown;
        inner.show.take()
    }

    /// A line for a few seconds on the watch.
    pub fn tell_watch(&self, line: &str) {
        lock(&self.inner).tell(&wrist::message(&["!short", line]));
    }

    fn skip_speech(&self, ms: i64) {
        let number = lock(&self.inner).session.speech_number();
        if let Some(number) = number {
            self.input(ms, SessionInput::Played(number));
        }
    }

    pub fn sensor(&self, ms: i64, input: Input) {
        self.input(ms, SessionInput::Sensor(input));
    }

    /// The button of the headset has something to do here, and is not left to the music.
    pub fn wants_button(&self, does: Headset) -> bool {
        let inner = lock(&self.inner);
        let on = matches!(inner.session.phase(), Phase::Running | Phase::Paused | Phase::Resting);
        let asks = inner.session.state().mission.is_some_and(|m| m.choice.is_some());
        drop(inner);
        on && (does != Headset::Music || asks || self.playing().is_some())
    }

    /// The button was pressed, once or more in a row. While the story asks, the number of presses
    /// is the answer.
    pub fn pressed(&self, ms: i64, times: usize, does: Headset) {
        let state = lock(&self.inner).session.state();
        let still = state.live.phase == Phase::Paused;
        let pause = if still { Command::Resume } else { Command::Pause };
        match (state.mission.and_then(|m| m.choice), does, times) {
            (_, _, 0) => {}
            (Some(choice), _, n) => {
                self.input(ms, SessionInput::Choose((n - 1).min(choice.options.len().saturating_sub(1))))
            }
            (None, Headset::Music, n) => match self.playing() {
                Some(_) if n > 1 => self.music(MusicAsk::Next),
                Some(own) => self.music(if own.stopped { MusicAsk::Go } else { MusicAsk::Stop }),
                None => {}
            },
            (None, Headset::Lap, 1) | (None, Headset::Pause, 2..) if !still => self.command(ms, Command::Lap),
            _ => self.command(ms, pause),
        }
    }

    /// What a Bluetooth sensor sent.
    pub fn bytes(&self, ms: i64, address: &str, characteristic: u16, bytes: &[u8]) {
        let readings = lock(&self.sensors).value(address, characteristic, bytes);
        let sport = lock(&self.inner).session.sport();
        // Watts are taken from both: pods for runners send theirs like a bicycle does.
        let other = match characteristic {
            0x2A5B | 0x2A63 | 0x2AD2 => sport.rate() == Rate::Pace,
            0x2A53 | 0x2ACD => sport.is_ride(),
            _ => false,
        };
        for reading in readings {
            match reading {
                Reading::Speed(_) | Reading::Cadence(_) if other => {}
                Reading::Heart(bpm) => self.sensor(ms, Input::Heart(bpm)),
                Reading::NoContact => self.sensor(ms, Input::HeartLost),
                Reading::Speed(v) => self.sensor(ms, Input::SensorSpeed(v)),
                Reading::Cadence(c) => self.sensor(ms, Input::Cadence(c)),
                Reading::Watts(w) => self.sensor(ms, Input::Power(w.max(0) as u16)),
                Reading::Battery(b) => self.battery(address, b),
                Reading::Steered(yes) => self.steered(address, yes),
                Reading::Wish(wish) => {
                    let command = lock(&self.inner).wish(address, wish);
                    if let Some(command) = command {
                        self.command(ms, command);
                    }
                }
                Reading::Beat(_) | Reading::Distance(_) | Reading::Incline(_) | Reading::Measured(_) => {}
            }
        }
    }

    fn steered(&self, address: &str, yes: bool) {
        let mut inner = lock(&self.inner);
        if yes {
            inner.machine = Some(address.into());
            // It was away and has forgotten what it was told.
            inner.steer();
        } else if inner.machine.as_deref() == Some(address) {
            inner.machine = None;
        }
    }

    /// Tells the connected trainer how hard to be.
    pub fn load(&self, load: Load) {
        let mut inner = lock(&self.inner);
        inner.load = Some(load.within());
        inner.steer();
    }

    pub fn command(&self, ms: i64, command: Command) {
        self.input(ms, SessionInput::Sensor(Input::Do(command)));
    }

    pub fn input(&self, ms: i64, input: SessionInput) {
        let effects = {
            let mut inner = lock(&self.inner);
            if inner.closed {
                return;
            }
            if let Some(journal) = &mut inner.journal {
                // A full disk must not end the run.
                let _ = journal.add(ms, &input);
            }
            let effects = inner.session.input(ms, &input);
            if inner.session.phase() == Phase::Finished && inner.ended_ms.is_none() {
                inner.ended_ms = Some(ms);
            }
            for effect in &effects {
                match effect {
                    Effect::Buzz(buzz) => {
                        inner.orders.push(Order::Buzz(*buzz));
                        inner.tell(crate::wrist::alert(*buzz));
                    }
                    Effect::Cue(clips) | Effect::Turn(clips) => inner.read_along(ms, clips),
                    _ => {}
                }
            }
            effects
        };
        let mut player = lock(&self.player);
        if matches!(input, SessionInput::Sensor(Input::Do(Command::Finish))) {
            player.cut();
        }
        if matches!(input, SessionInput::Skip) {
            player.skip();
        }
        for effect in effects {
            match effect {
                Effect::Story { number, sounds } => player.story(number, sounds),
                Effect::Cue(clips) => player.cue(&clips),
                Effect::Turn(clips) => player.cue_now(&clips),
                Effect::Near(near) => player.near(near),
                Effect::Buzz(_) => {}
            }
        }
    }

    /// Call it about once a second. Returns what the host has to do.
    pub fn tick(&self, ms: i64) -> Vec<Order> {
        let done = lock(&self.player).take_done();
        for number in done {
            self.input(ms, SessionInput::Played(number));
        }
        self.sensor(ms, Input::Tick);
        let (runs, steps) = {
            let inner = lock(&self.inner);
            let live = &inner.session.state().live;
            let on_foot = live.sport.rate() == Rate::Pace;
            (live.phase == Phase::Running, live.cadence.filter(|_| on_foot))
        };
        lock(&self.player).go(runs, steps);
        let ended = lock(&self.inner).ended_ms;
        if let Some(ended) = ended {
            if !lock(&self.inner).saved && self.save().is_ok() {
                lock(&self.inner).saved = true;
            }
            let quiet = !lock(&self.player).is_active() && lock(&self.inner).session.is_told();
            if quiet || ms - ended > LAST_SCENE * 1000 {
                lock(&self.inner).session.close_story();
                // When it cannot be saved now, the journal stays for the next start.
                let _ = self.close(ms);
                lock(&self.inner).orders.push(Order::Close);
            }
        }
        let mut inner = lock(&self.inner);
        inner.said = inner.said.take().filter(|(.., until)| ms < *until);
        inner.tell_wrists(ms);
        std::mem::take(&mut inner.orders)
    }

    /// Saves the activity alone; the story follows when its last scene was heard.
    fn save(&self) -> Result<(), StoreError> {
        let recording = lock(&self.inner).session.recording();
        Store::open(&self.dir)?.save(&recording.activity, Some(&recording.points))
    }

    /// Saves everything and removes the journal.
    pub fn close(&self, ms: i64) -> Result<(), StoreError> {
        lock(&self.player).stop();
        let mut inner = lock(&self.inner);
        if inner.closed {
            return Ok(());
        }
        let recording = inner.session.recording();
        Store::open(&self.dir)?.save_recording(&recording, ms)?;
        (inner.saved, inner.closed) = (true, true);
        if let Some(journal) = inner.journal.take() {
            journal.remove()?;
        }
        Ok(())
    }

    /// True once the run has ended, also while the last words are still heard.
    pub fn is_over(&self) -> bool {
        let inner = lock(&self.inner);
        inner.closed || inner.session.phase() == Phase::Finished
    }

    /// Everything is saved and said, or thrown away.
    pub fn is_closed(&self) -> bool {
        lock(&self.inner).closed
    }

    /// Lets the next run begin: one that was thrown away is over, one that has ended is saved without
    /// the rest of its last scene. False while a run is on.
    pub fn make_room(&self, ms: i64) -> bool {
        let mut inner = lock(&self.inner);
        if inner.closed {
            return true;
        }
        if inner.ended_ms.is_none() {
            return false;
        }
        inner.session.close_story();
        drop(inner);
        self.close(ms).is_ok()
    }

    /// Throws the run away.
    pub fn discard(&self) {
        lock(&self.player).stop();
        let mut inner = lock(&self.inner);
        inner.closed = true;
        if let Some(journal) = inner.journal.take() {
            let _ = journal.remove();
        }
        inner.orders.push(Order::Close);
    }

    /// Fills the buffer at 48,000 frames a second, left and right in turn. False: close the sound device.
    pub fn fill(&self, out: &mut [i16]) -> bool {
        lock(&self.player).fill(out)
    }

    pub fn wants_sound(&self) -> bool {
        lock(&self.player).is_active()
    }

    pub fn hold(&self, held: bool) {
        lock(&self.player).hold(held);
        lock(&self.inner).held = held;
    }

    pub fn device(&self, device: Device) {
        let mut inner = lock(&self.inner);
        if device.state != DeviceState::Connected && inner.machine.as_ref() == Some(&device.address) {
            inner.machine = None;
        }
        if device.state != DeviceState::Connected {
            inner.wrists.retain(|w| w.address != device.address);
            inner.orders.retain(|o| !matches!(o, Order::Write { address, .. } if *address == device.address));
        }
        match inner.devices.iter_mut().find(|d| d.address == device.address) {
            Some(old) => {
                let battery = device.battery.or(old.battery);
                *old = Device { battery, ..device };
            }
            None => inner.devices.push(device),
        }
    }

    pub fn battery(&self, address: &str, percent: u8) {
        if let Some(device) = lock(&self.inner).devices.iter_mut().find(|d| d.address == address) {
            device.battery = Some(percent);
        }
    }

    pub fn uses_gps(&self) -> bool {
        lock(&self.inner).session.recorder().settings().by_gps()
    }

    pub fn heart(&self) -> Option<u8> {
        lock(&self.inner).session.recorder().live().heart
    }

    pub fn note(&self) -> Note {
        let inner = lock(&self.inner);
        let live = inner.session.recorder().live();
        let units = inner.session.plan().units;
        let title = match live.phase {
            Phase::Ready => t("Ready").into(),
            Phase::Paused | Phase::Resting | Phase::Running if inner.session.stopped_min().is_some_and(|m| m >= 10) => {
                t("Still recording. Finished?").into()
            }
            Phase::Paused => t("Paused").into(),
            Phase::Resting => t("Resting").into(),
            Phase::Finished => t("Saving").into(),
            Phase::Running => value(&inner.session.title()).into_owned(),
        };
        let mut text = value(&units.distance_named(live.meters)).into_owned();
        if let Some(speed) = live.avg_speed {
            let rate = format!("{} {}", units.rate(live.sport, Some(speed)), units.rate_name(live.sport));
            text += &format!("  \u{b7}  {}", value(&rate));
        }
        if let Some(bpm) = live.heart {
            text += &format!("  \u{b7}  {}", value(&format!("{bpm} bpm")));
        }
        Note { title, text, phase: live.phase, moving_s: live.moving_s }
    }

    pub fn recording(&self) -> paceborne_session::Recording {
        lock(&self.inner).session.recording()
    }

    /// The way from this point of the recording on.
    pub fn way(&self, from: usize) -> Way {
        let inner = lock(&self.inner);
        let points = inner.session.recorder().points();
        Way { places: way_live(points.get(from.saturating_sub(1)..).unwrap_or_default()), next: points.len() }
    }

    /// The route that is followed.
    pub fn course(&self) -> Option<Course> {
        lock(&self.inner).session.plan().course.clone()
    }

    pub fn status(&self) -> Status {
        // One lock at a time, always.
        let (line, music) = {
            let player = lock(&self.player);
            (player.now(), player.playing())
        };
        let inner = lock(&self.inner);
        let saved = inner.saved.then(|| inner.session.plan().id.clone());
        Status {
            state: inner.session.state(),
            saved,
            line: line.and_then(|(number, index)| inner.session.line(number, index)),
            said: inner.said.as_ref().map(|(text, ..)| text.clone()),
            held: inner.held,
            devices: inner.devices.clone(),
            steers: inner.machine.is_some(),
            load: inner.load,
            way: None,
            course: None,
            music,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_session::MissionPlan;
    use paceborne_story::director::Plan as Length;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("paceborne-host-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn plan() -> Plan {
        let mission = paceborne_story::library::library().mission("s01m01").unwrap().clone();
        Plan {
            mission: Some(MissionPlan {
                mission,
                length: Length::Seconds(900.0),
                chase: Default::default(),
                flags: Default::default(),
                from_scene: 0,
                seed: 1,
            }),
            ..Plan::default()
        }
    }

    /// Seconds with steps but no positions. Sound is taken as fast as it comes.
    fn go(host: &Host, ms: &mut i64, seconds: u32) -> bool {
        let mut buffer = vec![0; 96_000];
        for _ in 0..seconds {
            *ms += 1000;
            host.sensor(*ms, Input::Steps(2));
            if host.tick(*ms).contains(&Order::Close) {
                return true;
            }
            host.fill(&mut buffer);
        }
        false
    }

    #[test]
    fn a_run_is_saved_once_with_its_story() {
        let dir = folder("run");
        let mut ms = 1_760_000_000_000;
        let host = Host::begin(&dir, plan(), ms).unwrap();
        host.command(ms, Command::Start);
        go(&host, &mut ms, 1000);
        assert!(Host::is_waiting(&dir) && host.status().saved.is_none() && !host.is_closed());
        host.command(ms, Command::Finish);
        assert!(go(&host, &mut ms, 300), "the last scene ends");
        assert!(host.is_closed());
        assert!(!Host::is_waiting(&dir));
        let store = Store::open(&dir).unwrap();
        let all = store.activities().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(Some(&all[0].id), host.status().saved.as_ref());
        assert!(store.story().unwrap().is_done("s01m01"));
        assert_eq!(all[0].extra["mission"]["finished"], true);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_trainer_is_told_again_when_it_comes_back() {
        let dir = folder("trainer");
        let mut ms = 1_760_000_000_000;
        let host = Host::begin(&dir, Plan::default(), ms).unwrap();
        let device = |state| Device { address: "bike".into(), state, ..Device::default() };
        let mut written = |host: &Host| {
            ms += 1000;
            let orders = host.tick(ms).into_iter();
            orders
                .filter_map(|o| if let Order::Write { bytes, .. } = o { Some(bytes) } else { None })
                .collect::<Vec<_>>()
        };
        host.load(Load::Watts(150));
        assert!(written(&host).is_empty() && !host.status().steers);
        host.device(device(DeviceState::Connected));
        host.bytes(1, "bike", paceborne_device::CONTROL, &[0x80, 0, 1]);
        assert_eq!(written(&host), [Load::Watts(150).bytes()]);
        host.load(Load::Watts(160));
        host.load(Load::Watts(170));
        assert_eq!(written(&host), [Load::Watts(170).bytes()]);
        host.device(device(DeviceState::Lost));
        assert!(!host.status().steers);
        host.device(device(DeviceState::Connected));
        host.bytes(2, "bike", paceborne_device::CONTROL, &[0x80, 0, 1]);
        assert_eq!(written(&host), [Load::Watts(170).bytes()]);
        assert_eq!(host.status().load, Some(Load::Watts(170)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_bicycle_says_nothing_about_a_run() {
        let dir = folder("turns");
        let host = Host::begin(&dir, Plan::default(), 1_760_000_000_000).unwrap();
        let live = || host.status().state.live;
        host.bytes(1, "bike", 0x2A63, &[0x20, 0, 0xfa, 0, 1, 0, 0, 0]);
        host.bytes(2, "bike", 0x2A63, &[0x20, 0, 0x04, 1, 2, 0, 0, 3]);
        assert_eq!((live().power, live().cadence), (Some(260), None));
        host.bytes(3, "pod", 0x2A53, &[0x00, 0x00, 0x03, 170]);
        assert_eq!(live().cadence, Some(170));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_watch_shows_the_run_and_steers_it() {
        let dir = folder("wrist");
        let mut ms = 1_760_000_000_000;
        let host = Host::begin(&dir, Plan::default(), ms).unwrap();
        let mut told = |host: &Host, seconds: i64| {
            let mut all = Vec::new();
            for _ in 0..seconds {
                ms += 1000;
                host.sensor(ms, Input::Steps(3));
                all.extend(host.tick(ms).into_iter().filter_map(|o| match o {
                    Order::Write { number: wrist::TELL, bytes, .. } => String::from_utf8(bytes).ok(),
                    _ => None,
                }));
            }
            all
        };
        assert!(told(&host, 3).is_empty(), "there is no watch");
        let device = |state| Device { address: "watch".into(), state, ..Device::default() };
        host.device(device(DeviceState::Connected));
        host.bytes(1, "watch", wrist::WISH, &[0]);
        assert!(told(&host, 1)[0].starts_with("ready\n0\n"));
        host.bytes(2, "watch", wrist::WISH, &[1]);
        assert!(told(&host, 1).iter().any(|t| t.starts_with("running\n")));
        let run = told(&host, 20);
        assert!((9..=11).contains(&run.iter().filter(|t| !t.starts_with('!')).count()), "{run:?}");
        host.bytes(3, "watch", wrist::WISH, &[2]);
        assert!(told(&host, 1).iter().any(|t| t.starts_with("paused\n")));
        assert_eq!(told(&host, 10).len(), 2, "signs of life");
        host.bytes(4, "watch", wrist::WISH, &[3]);
        assert_eq!(host.status().state.live.phase, Phase::Running);
        host.bytes(5, "watch", wrist::WISH, &[6]);
        assert_eq!(host.show_place(Some(false)), None, "it could not be asked for before");
        assert!(told(&host, 3).iter().any(|t| t.contains("\n@off")));
        host.bytes(6, "watch", wrist::WISH, &[6]);
        assert_eq!((host.show_place(Some(true)), host.show_place(Some(true))), (Some(true), None));
        host.tell_watch("Shown");
        assert_eq!(told(&host, 1)[0], "!short\nShown");
        host.device(device(DeviceState::Lost));
        assert!(told(&host, 10).is_empty());
        host.discard();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_button_of_a_headset_ends_laps_pauses_and_answers() {
        let dir = folder("button");
        let mut ms = 1_760_000_000_000;
        let text = "mission t\ntitle T\nscene start\n  IONA: Well?\n  choice way 60 \"Left\" \"Right\"\n  a\n    IONA: Left.\n  b\n    IONA: Right.\n  end\nscene end\n  IONA: Home.\n";
        let mut plan = plan();
        plan.mission.as_mut().unwrap().mission = paceborne_story::format::parse(text).unwrap();
        let host = Host::begin(&dir, plan, ms).unwrap();
        assert!(!host.wants_button(Headset::Lap));
        host.command(ms, Command::Start);
        let asks = || host.status().state.mission.is_some_and(|m| m.choice.is_some());
        while !asks() {
            assert!(!host.wants_button(Headset::Music));
            go(&host, &mut ms, 1);
        }
        assert!(host.wants_button(Headset::Music));
        host.pressed(ms, 2, Headset::Music);
        assert!(!asks() && !host.wants_button(Headset::Music));
        go(&host, &mut ms, 30);
        let lap = || host.status().state.live.lap;
        let phase = || host.status().state.live.phase;
        let first = lap();
        host.pressed(ms, 1, Headset::Lap);
        assert_eq!(lap(), first + 1);
        go(&host, &mut ms, 30);
        host.pressed(ms, 2, Headset::Pause);
        assert_eq!(lap(), first + 2);
        host.pressed(ms, 2, Headset::Lap);
        assert_eq!(phase(), Phase::Paused);
        host.pressed(ms, 1, Headset::Pause);
        assert_eq!(phase(), Phase::Running);
        host.pressed(ms, 1, Headset::Music);
        assert_eq!((lap(), phase()), (first + 2, Phase::Running));
        host.discard();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_button_of_a_headset_is_for_the_music_of_the_app() {
        let dir = folder("button-music");
        let mut ms = 1_760_000_000_000;
        let mut plan = plan();
        plan.cues.music = paceborne_session::Music::Beat { rate: Some(170) };
        let host = Host::begin(&dir, plan, ms).unwrap();
        host.command(ms, Command::Start);
        go(&host, &mut ms, 5);
        assert!(host.wants_button(Headset::Music));
        let stopped = || host.playing().map(|p| p.stopped);
        assert_eq!(stopped(), Some(false));
        host.pressed(ms, 1, Headset::Music);
        assert_eq!(stopped(), Some(true));
        assert!(host.wants_button(Headset::Music));
        host.pressed(ms, 1, Headset::Music);
        assert_eq!(stopped(), Some(false));
        host.pressed(ms, 2, Headset::Music);
        assert_eq!(stopped(), Some(false));
        host.discard();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_run_that_is_over_makes_room() {
        let dir = folder("room");
        let mut ms = 1_760_000_000_000;
        let host = Host::begin(&dir, plan(), ms).unwrap();
        host.command(ms, Command::Start);
        go(&host, &mut ms, 200);
        assert!(!host.make_room(ms), "it is on");
        host.command(ms, Command::Finish);
        assert!(host.make_room(ms) && !Host::is_waiting(&dir));
        assert_eq!(Store::open(&dir).unwrap().activities().unwrap().len(), 1);
        let host = Host::begin(&dir, Plan::default(), ms).unwrap();
        host.command(ms, Command::Start);
        host.discard();
        assert!(host.make_room(ms) && !Host::is_waiting(&dir));
        assert_eq!(Store::open(&dir).unwrap().activities().unwrap().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_killed_run_is_resumed_or_saved() {
        let dir = folder("kill");
        let mut ms = 1_760_000_000_000;
        let host = Host::begin(&dir, plan(), ms).unwrap();
        host.command(ms, Command::Start);
        go(&host, &mut ms, 200);
        let before = host.status().state.live;
        drop(host);
        let host = Host::resume(&dir).unwrap().unwrap();
        assert_eq!(host.status().state.live, before);
        go(&host, &mut ms, 100);
        assert!(host.status().state.live.meters > before.meters);
        drop(host);
        let id = Host::save_left(&dir).unwrap().unwrap();
        let store = Store::open(&dir).unwrap();
        assert!(store.activity(&id).unwrap().unwrap().summary.moving_s > 290.0);
        assert!(!store.story().unwrap().is_done("s01m01"));
        assert!(Host::save_left(&dir).unwrap().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_run_that_never_began_leaves_nothing() {
        let dir = folder("none");
        let host = Host::begin(&dir, plan(), 5).unwrap();
        drop(host);
        assert!(Host::resume(&dir).unwrap().is_none() && !Host::is_waiting(&dir));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
