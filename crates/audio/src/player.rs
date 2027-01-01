// SPDX-License-Identifier: Apache-2.0
//! Mixes the story, the coach and the sounds of a chase. The host asks for samples when it is
//! ready to play them and keeps its sound device closed while there are none.

use crate::{effects, music, pitch::shift, synth::RATE, Beat, Songs, Voices};
use paceborne_story::director::Sound;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

type Shared = Arc<Vec<f32>>;

struct Layer {
    sound: Shared,
    /// Place of the next sample.
    at: usize,
    gain: f32,
    /// What `gain` moves to.
    to: f32,
}

enum Voice {
    /// One channel.
    Clip {
        sound: Vec<f32>,
        at: usize,
        gain: f32,
    },
    Wait(usize),
}

struct Batch {
    /// Nothing for the coach.
    number: Option<u32>,
    sounds: VecDeque<Sound>,
    index: usize,
}

/// Music that goes on for the whole run.
pub enum Own {
    Beat(Box<Beat>),
    Songs(Songs),
}

impl Own {
    fn is_empty(&self) -> bool {
        matches!(self, Own::Songs(songs) if songs.is_empty())
    }

    fn frame(&mut self) -> [f32; 2] {
        match self {
            Own::Beat(beat) => beat.frame(),
            Own::Songs(songs) => songs.frame().map(|x| x * FILES),
        }
    }
}

/// What the screen can say about it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Playing {
    /// The name of the file.
    pub title: Option<String>,
    /// Steps a minute of the beat.
    pub rate: Option<u8>,
    /// Stopped by the listener.
    pub stopped: bool,
}

struct Band {
    own: Own,
    /// The recording runs.
    on: bool,
    stopped: bool,
    gain: f32,
}

impl Band {
    fn plays(&self) -> bool {
        !self.own.is_empty() && ((self.on && !self.stopped) || self.gain > 0.001)
    }
}

pub struct Player {
    voices: Voices,
    batches: VecDeque<Batch>,
    voice: Option<Voice>,
    layers: Vec<Layer>,
    effects: HashMap<String, (Shared, f32)>,
    pieces: HashMap<String, Shared>,
    pursuit: Option<Shared>,
    near: Option<f32>,
    near_gain: f32,
    near_at: usize,
    band: Option<Band>,
    done: Vec<u32>,
    held: bool,
    /// How many more samples the story may wait for lines that the phone is still making.
    patience: usize,
    pub story_gain: f32,
    pub cue_gain: f32,
    /// How much higher than its recording the coach speaks.
    pub pitch: f32,
    pub effect_gain: f32,
    pub music_gain: f32,
    pub own_gain: f32,
}

/// The voice of the phone needs some seconds to start; without one the lines are only on the screen.
const PATIENCE: f32 = 8.0;

/// Files are mostly as loud as they can be; this leaves room for the voices.
const FILES: f32 = 0.5;

/// Quiet between two lines of a talk.
const GAP: f32 = 0.22;
/// Clips of the coach follow each other almost at once.
const CUE_GAP: f32 = 0.05;
/// Words that are said in a second.
const WORDS: f32 = 2.6;
/// How fast volumes move, for each frame.
const EASE: f32 = 1.0 / (0.25 * RATE);

fn frames(seconds: f32) -> usize {
    (seconds * RATE) as usize
}

/// The longest piece that is made in one go.
const LONGEST: usize = 20 * 60;

/// A scene as a WAV file, for whoever listens without a run. Nothing when `go_on` says no.
pub fn record(voices: Voices, sounds: Vec<Sound>, go_on: impl Fn() -> bool) -> Option<Vec<u8>> {
    let mut player = Player::new(voices);
    player.story(1, sounds);
    take(player, go_on)
}

/// Some cues of the coach as a WAV file, to hear what a voice is like.
pub fn record_coach(voices: Voices, clips: &[&str], pitch: f32) -> Option<Vec<u8>> {
    let mut player = Player::new(voices);
    player.pitch = pitch;
    player.cue(&clips.iter().map(|c| c.to_string()).collect::<Vec<_>>());
    take(player, || true)
}

fn take(mut player: Player, go_on: impl Fn() -> bool) -> Option<Vec<u8>> {
    const HALF: u32 = crate::RATE / 2;
    let (mut samples, mut second) = (Vec::new(), vec![0; crate::RATE as usize * 2]);
    while player.is_active() && samples.len() < LONGEST * HALF as usize {
        if !go_on() {
            return None;
        }
        player.fill(&mut second);
        // Two frames of two channels become one sample.
        samples.extend(
            second.as_chunks::<4>().0.iter().map(|c| (c.iter().map(|x| i32::from(*x)).sum::<i32>() / 4) as i16),
        );
    }
    Some(crate::wav::encode(HALF, &samples))
}

impl Player {
    pub fn new(voices: Voices) -> Player {
        Player {
            voices,
            batches: VecDeque::new(),
            voice: None,
            layers: Vec::new(),
            effects: HashMap::new(),
            pieces: HashMap::new(),
            pursuit: None,
            near: None,
            near_gain: 0.0,
            near_at: 0,
            band: None,
            done: Vec::new(),
            held: false,
            patience: frames(PATIENCE),
            story_gain: 1.0,
            cue_gain: 1.0,
            pitch: 1.0,
            effect_gain: 1.0,
            music_gain: 1.0,
            own_gain: 1.0,
        }
    }

    pub fn voices(&mut self) -> &mut Voices {
        &mut self.voices
    }

    /// Plays these after what is already waiting. The number is given back by `take_done`.
    pub fn story(&mut self, number: u32, sounds: Vec<Sound>) {
        self.batches.push_back(Batch { number: Some(number), sounds: sounds.into(), index: 0 });
    }

    pub fn cue(&mut self, clips: &[String]) {
        let batch = Player::coach(clips);
        self.batches.push_back(batch);
    }

    /// Plays these as soon as the line that is heard now has ended. The rest goes on after them.
    /// The coach finishes the last words of a sentence first, so no number loses its unit.
    pub fn cue_now(&mut self, clips: &[String]) {
        let batch = Player::coach(clips);
        let ends = self.batches.front().is_some_and(|b| b.number.is_none() && b.index > 0 && b.sounds.len() <= 2);
        self.batches.insert(usize::from(ends), batch);
    }

    fn coach(clips: &[String]) -> Batch {
        let voice = |id: &String| Sound::Voice {
            clip: format!("cue-{id}"),
            who: "coach".into(),
            style: String::new(),
            text: String::new(),
        };
        Batch { number: None, sounds: clips.iter().map(voice).collect(), index: 0 }
    }

    /// The nearness of pursuers, 0 to 1.
    pub fn near(&mut self, near: Option<f32>) {
        self.near = near;
    }

    /// The music for the whole run. It waits for `go`.
    pub fn own(&mut self, own: Own) {
        self.band = Some(Band { own, on: false, stopped: false, gain: 0.0 });
    }

    /// Whether the recording runs, and the runner's steps a minute.
    pub fn go(&mut self, on: bool, steps: Option<u8>) {
        if let Some(band) = &mut self.band {
            band.on = on;
            if let Own::Beat(beat) = &mut band.own {
                beat.follow(steps);
            }
        }
    }

    pub fn stop_own(&mut self, stopped: bool) {
        self.band.iter_mut().for_each(|b| b.stopped = stopped);
    }

    pub fn skip_own(&mut self) {
        if let Some(Band { own: Own::Songs(songs), stopped, .. }) = &mut self.band {
            songs.skip();
            *stopped = false;
        }
    }

    pub fn playing(&self) -> Option<Playing> {
        let band = self.band.as_ref().filter(|b| !b.own.is_empty())?;
        let (title, rate) = match &band.own {
            Own::Beat(beat) => (None, Some(beat.rate())),
            Own::Songs(songs) => (songs.title(), None),
        };
        Some(Playing { title, rate, stopped: band.stopped })
    }

    /// Stands still, for a phone call or pulled headphones.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    /// Ends the talk after the line that is heard now.
    pub fn cut(&mut self) {
        self.batches.iter_mut().filter(|b| b.number.is_some()).for_each(|b| b.sounds.clear());
    }

    /// Ends the talk at once. It counts as played.
    pub fn skip(&mut self) {
        self.cut();
        let heard = self.batches.iter().find(|b| b.index > 0);
        if heard.is_some_and(|b| b.number.is_none()) {
            return;
        }
        match &mut self.voice {
            Some(Voice::Clip { sound, at, .. }) => {
                sound.truncate(*at + frames(0.03));
                let left = (sound.len() - *at) as f32;
                sound[*at..].iter_mut().enumerate().for_each(|(i, s)| *s *= 1.0 - i as f32 / left);
            }
            Some(Voice::Wait(left)) => *left = 1,
            None => {}
        }
    }

    /// Forgets everything. What was waiting counts as played.
    pub fn stop(&mut self) {
        self.done.extend(self.batches.drain(..).filter_map(|b| b.number));
        self.voice = None;
        self.layers.clear();
        self.near = None;
        self.near_gain = 0.0;
        self.band = None;
    }

    pub fn take_done(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.done)
    }

    /// The story batch and the place in it that is heard now.
    pub fn now(&self) -> Option<(u32, usize)> {
        let batch = self.batches.front()?;
        Some((batch.number?, batch.index.saturating_sub(1)))
    }

    /// True when `fill` has something to give.
    pub fn is_active(&self) -> bool {
        !self.held
            && (!self.batches.is_empty()
                || self.voice.is_some()
                || !self.layers.is_empty()
                || self.near.is_some()
                || self.near_gain > 0.001
                || self.band.as_ref().is_some_and(Band::plays))
    }

    fn effect(&mut self, name: &str) -> Option<(Shared, f32)> {
        if !self.effects.contains_key(name) {
            let made = effects::make(name)?;
            self.effects.insert(name.into(), (Arc::new(made.sound), made.then));
        }
        self.effects.get(name).cloned()
    }

    fn piece(&mut self, name: &str) -> Option<Shared> {
        if !self.pieces.contains_key(name) {
            self.pieces.insert(name.into(), Arc::new(music::make(name)?));
        }
        self.pieces.get(name).cloned()
    }

    /// Takes the next sound of the first batch.
    fn next(&mut self) {
        while self.voice.is_none() {
            let Some(batch) = self.batches.front_mut() else { return };
            let is_story = batch.number.is_some();
            batch.index += 1;
            let Some(sound) = batch.sounds.pop_front() else {
                self.done.extend(batch.number);
                self.batches.pop_front();
                if !is_story {
                    continue;
                }
                // Music ends with its scene.
                self.layers.iter_mut().for_each(|l| l.to = if l.sound.len() > frames(9.0) * 2 { 0.0 } else { l.to });
                continue;
            };
            match sound {
                Sound::Voice { clip, who, style, text } => {
                    let gap = if is_story { GAP } else { CUE_GAP };
                    let loaded = self.voices.load(&clip);
                    if loaded.is_none() && is_story && self.patience > 0 && self.voices.may_come(&clip) {
                        let step = frames(0.1);
                        self.patience = self.patience.saturating_sub(step);
                        batch.index -= 1;
                        batch.sounds.push_front(Sound::Voice { clip, who, style, text });
                        self.voice = Some(Voice::Wait(step));
                        return;
                    }
                    if let Some(mut sound) = loaded {
                        if is_story {
                            self.patience = frames(PATIENCE);
                        } else {
                            sound = shift(&sound, self.pitch);
                        }
                        sound.resize(sound.len() + frames(gap), 0.0);
                        self.voice = Some(Voice::Clip {
                            sound,
                            at: 0,
                            gain: if is_story { self.story_gain } else { self.cue_gain },
                        });
                    } else if is_story {
                        // Without a voice the line stays on the screen for as long as it takes to say.
                        let words = text.split_whitespace().count() as f32;
                        self.voice = Some(Voice::Wait(frames(0.6 + words / WORDS)));
                    }
                }
                Sound::Pause(seconds) => self.voice = Some(Voice::Wait(frames(seconds.clamp(0.0, 30.0)))),
                Sound::Sfx(name) => {
                    if let Some((sound, then)) = self.effect(&name) {
                        self.layers.push(Layer { sound, at: 0, gain: self.effect_gain, to: self.effect_gain });
                        self.voice = Some(Voice::Wait(frames(then)));
                    }
                }
                Sound::Music(name) => {
                    if let Some(sound) = self.piece(&name) {
                        self.layers.push(Layer { sound, at: 0, gain: self.music_gain, to: self.music_gain });
                        self.voice = Some(Voice::Wait(frames(1.6)));
                    }
                }
            }
        }
    }

    /// Fills the buffer, left and right in turn. False when it is all silence and nothing follows.
    pub fn fill(&mut self, out: &mut [i16]) -> bool {
        out.fill(0);
        if !self.is_active() {
            return false;
        }
        if self.near.is_some() && self.pursuit.is_none() {
            self.pursuit = Some(Arc::new(effects::pursuit()));
        }
        for frame in out.as_chunks_mut::<2>().0 {
            if self.voice.is_none() {
                self.next();
            }
            let mut talk = 0.0;
            match &mut self.voice {
                Some(Voice::Clip { sound, at, gain }) => {
                    talk = sound.get(*at).copied().unwrap_or(0.0) * *gain;
                    *at += 1;
                    if *at >= sound.len() {
                        self.voice = None;
                    }
                }
                Some(Voice::Wait(left)) => {
                    *left = left.saturating_sub(1);
                    if *left == 0 {
                        self.voice = None;
                    }
                }
                None => {}
            }
            let (mut l, mut r) = (talk, talk);
            // Effects and music step back while somebody speaks.
            let under = if matches!(self.voice, Some(Voice::Clip { .. })) { 0.45 } else { 1.0 };
            for layer in &mut self.layers {
                let want = layer.to * under;
                layer.gain += (want - layer.gain).clamp(-EASE * 1.5, EASE);
                if let Some(pair) = layer.sound.get(layer.at..layer.at + 2) {
                    l += pair[0] * layer.gain;
                    r += pair[1] * layer.gain;
                }
                layer.at += 2;
            }
            let near = self.near.map_or(0.0, |n| (0.08 + 0.92 * n * n) * self.effect_gain) * under;
            self.near_gain += (near - self.near_gain).clamp(-EASE, EASE);
            if let Some(sound) = self.pursuit.as_ref().filter(|_| self.near_gain > 0.001) {
                l += sound[self.near_at] * self.near_gain;
                r += sound[self.near_at + 1] * self.near_gain;
                self.near_at = (self.near_at + 2) % sound.len();
            }
            if let Some(band) = self.band.as_mut().filter(|b| b.plays()) {
                // It stays low for a whole scene and comes back slowly.
                let under = if self.voice.is_some() || !self.batches.is_empty() { 0.22 } else { 1.0 };
                let want = if band.on && !band.stopped { self.own_gain * under } else { 0.0 };
                band.gain += (want - band.gain).clamp(-EASE, EASE * 0.3);
                let pair = band.own.frame();
                l += pair[0] * band.gain;
                r += pair[1] * band.gain;
            }
            // Soft at the top, so that several sounds at once never crackle.
            let soft =
                |x: f32| if x.abs() < 0.7 { x } else { x.signum() * (0.7 + 0.3 * ((x.abs() - 0.7) / 0.3).tanh()) };
            frame[0] = (soft(l) * 32_000.0) as i16;
            frame[1] = (soft(r) * 32_000.0) as i16;
        }
        self.layers.retain(|l| l.at < l.sound.len() && !(l.to == 0.0 && l.gain <= 0.0));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(player: &mut Player, seconds: f32) -> Vec<i16> {
        let mut all = Vec::new();
        let mut buffer = vec![0; 1920];
        for _ in 0..(seconds * RATE / 960.0) as usize {
            player.fill(&mut buffer);
            all.extend(&buffer);
        }
        all
    }

    #[test]
    fn plays_a_scene_and_reports_its_end() {
        let mut p = Player::new(Voices::default());
        assert!(!p.is_active() && !p.fill(&mut [0; 64]));
        let line = Sound::Voice { clip: "x".into(), who: "iona".into(), style: String::new(), text: "Hi".into() };
        // A clip that is missing is quiet for a moment, and the scene still ends.
        p.story(4, vec![Sound::Sfx("radio-on".into()), line, Sound::Pause(1.0), Sound::Music("calm".into())]);
        assert!(p.is_active());
        play(&mut p, 0.2);
        assert_eq!((p.now(), p.take_done()), (Some((4, 0)), vec![]));
        let sound = play(&mut p, 4.7);
        assert_eq!(p.take_done(), [4]);
        assert!(sound.iter().any(|x| x.abs() > 1500));
        play(&mut p, 1.0);
        assert!(!p.is_active(), "music fades out with the scene");
    }

    #[test]
    fn the_story_waits_for_the_voice_of_the_phone() {
        let dir = std::env::temp_dir().join(format!("paceborne-wait-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let line = |clip: &str| Sound::Voice {
            clip: clip.into(),
            who: "iona".into(),
            style: String::new(),
            text: "Hi".into(),
        };
        let mut voices = Voices::default();
        voices.set_spoken(dir.clone());
        let mut p = Player::new(voices);
        p.story(1, vec![line("x")]);
        assert!(play(&mut p, 3.0).iter().all(|x| *x == 0));
        assert!(p.take_done().is_empty());
        std::fs::write(dir.join("x.wav"), crate::wav::encode(48_000, &vec![16_000; frames(1.0)])).unwrap();
        assert!(play(&mut p, 2.0).iter().any(|x| *x > 9000));
        assert_eq!(p.take_done(), [1]);
        // A phone without a voice holds the story up only once.
        p.story(2, vec![line("y"), line("z")]);
        play(&mut p, 11.0);
        assert_eq!(p.take_done(), [2]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_scene_becomes_a_file() {
        let sounds = vec![Sound::Sfx("radio-on".into()), Sound::Pause(2.0), Sound::Music("calm".into())];
        let file = record(Voices::default(), sounds.clone(), || true).unwrap();
        let sound = crate::wav::decode(&file).unwrap();
        let seconds = sound.len() as f32 / RATE;
        assert!((3.0..9.0).contains(&seconds), "{seconds}");
        assert!(sound.iter().any(|x| x.abs() > 0.05));
        assert!(record(Voices::default(), sounds, || false).is_none());
    }

    #[test]
    fn effects_can_be_quieter() {
        let loudest = |gain: f32| {
            let mut p = Player::new(Voices::default());
            (p.effect_gain, p.music_gain) = (gain, gain);
            p.story(1, vec![Sound::Sfx("radio-on".into()), Sound::Music("calm".into())]);
            play(&mut p, 1.5).iter().map(|x| x.unsigned_abs()).max().unwrap()
        };
        let (full, half) = (loudest(1.0), loudest(0.5));
        assert!(half > 0 && half < full * 2 / 3, "{full} {half}");
        assert_eq!(loudest(0.0), 0);
    }

    #[test]
    fn pursuers_get_louder_and_go() {
        let mut p = Player::new(Voices::default());
        let power = |s: &[i16]| s.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / s.len() as f64;
        p.near(Some(0.1));
        let far = power(&play(&mut p, 3.0));
        p.near(Some(1.0));
        let close = power(&play(&mut p, 3.0));
        assert!(close > far * 8.0, "{far} {close}");
        p.near(None);
        play(&mut p, 1.0);
        assert!(!p.is_active());
    }

    #[test]
    fn a_turn_comes_between_two_lines() {
        let mut p = Player::new(Voices::default());
        p.story(1, vec![Sound::Pause(1.0), Sound::Pause(1.0)]);
        play(&mut p, 0.5);
        p.cue_now(&["turn-left".into()]);
        assert_eq!(p.now(), None);
        // There is no clip for it here, so the story goes on at once.
        play(&mut p, 0.7);
        assert_eq!((p.now(), p.take_done()), (Some((1, 1)), vec![]));
        play(&mut p, 1.0);
        assert_eq!(p.take_done(), [1]);
    }

    #[test]
    fn a_turn_waits_for_the_last_word_of_the_coach() {
        let order = |index: usize, left: usize| {
            let mut p = Player::new(Voices::default());
            let words: Vec<String> = vec!["x".into(); left];
            p.batches.push_back(Batch { index, ..Player::coach(&words) });
            p.cue_now(&["turn-left".into()]);
            p.batches.iter().position(|b| b.index == 0).unwrap_or(0)
        };
        assert_eq!(order(5, 1), 1, "\"Behind by 10\" keeps its \"seconds\"");
        assert_eq!(order(2, 6), 0);
    }

    #[test]
    fn a_scene_can_be_left() {
        let mut p = Player::new(Voices::default());
        let line =
            |text: &str| Sound::Voice { clip: "x".into(), who: "iona".into(), style: String::new(), text: text.into() };
        p.story(7, vec![line("A long line that takes some time to say"), line("And one more of them")]);
        play(&mut p, 0.2);
        p.skip();
        play(&mut p, 0.2);
        assert_eq!((p.take_done(), p.is_active()), (vec![7], false));
    }

    #[test]
    fn own_music_steps_back_for_a_voice() {
        let power = |s: &[i16]| s.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / s.len() as f64;
        let mut p = Player::new(Voices::default());
        p.own(Own::Beat(Box::new(Beat::new(None))));
        assert!(!p.is_active(), "nothing is heard before the start");
        p.go(true, Some(180));
        play(&mut p, 4.0);
        let alone = power(&play(&mut p, 4.0));
        p.story(1, vec![Sound::Pause(6.0)]);
        play(&mut p, 1.0);
        let under = power(&play(&mut p, 4.0));
        assert!(under > 0.0 && alone > under * 8.0, "{alone} {under}");
        assert_eq!(p.playing(), Some(Playing { title: None, rate: Some(180), stopped: false }));
        p.stop_own(true);
        play(&mut p, 5.0);
        assert!(!p.is_active() && p.playing().unwrap().stopped);
        p.stop_own(false);
        assert!(p.is_active());
        p.go(false, None);
        play(&mut p, 5.0);
        assert!(!p.is_active(), "a pause stops it");
    }

    #[test]
    fn holds_and_goes_on() {
        let mut p = Player::new(Voices::default());
        p.story(1, vec![Sound::Pause(1.0)]);
        p.hold(true);
        play(&mut p, 5.0);
        assert!(p.take_done().is_empty() && !p.is_active());
        p.hold(false);
        play(&mut p, 1.2);
        assert_eq!(p.take_done(), [1]);
        p.story(2, vec![Sound::Pause(9.0)]);
        p.stop();
        assert_eq!(p.take_done(), [2]);
    }
}
