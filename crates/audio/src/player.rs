// SPDX-License-Identifier: Apache-2.0
//! Mixes the coach and the runner's music. The host asks for samples when it is ready to play
//! them and keeps its sound device closed while there are none.

use crate::{pitch::shift, synth::RATE, Beat, Songs, Voices};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// One channel.
struct Clip {
    sound: Vec<f32>,
    at: usize,
}

/// What the coach says in one go.
struct Batch {
    clips: VecDeque<String>,
    begun: bool,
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
    clip: Option<Clip>,
    band: Option<Band>,
    held: bool,
    pub cue_gain: f32,
    /// How much higher than its recording the coach speaks.
    pub pitch: f32,
    pub own_gain: f32,
}

/// Files are mostly as loud as they can be; this leaves room for the voices.
const FILES: f32 = 0.5;

/// Clips of the coach follow each other almost at once.
const CUE_GAP: f32 = 0.05;
/// How fast volumes move, for each frame.
const EASE: f32 = 1.0 / (0.25 * RATE);

fn frames(seconds: f32) -> usize {
    (seconds * RATE) as usize
}

/// Some cues of the coach as a WAV file, to hear what a voice is like.
pub fn record_coach(voices: Voices, clips: &[&str], pitch: f32) -> Vec<u8> {
    const HALF: u32 = crate::RATE / 2;
    let mut player = Player::new(voices);
    player.pitch = pitch;
    player.cue(&clips.iter().map(|c| c.to_string()).collect::<Vec<_>>());
    let (mut samples, mut second) = (Vec::new(), vec![0; crate::RATE as usize * 2]);
    while player.fill(&mut second) {
        // Two frames of two channels become one sample.
        samples.extend(
            second.as_chunks::<4>().0.iter().map(|c| (c.iter().map(|x| i32::from(*x)).sum::<i32>() / 4) as i16),
        );
    }
    crate::wav::encode(HALF, &samples)
}

impl Player {
    pub fn new(voices: Voices) -> Player {
        Player {
            voices,
            batches: VecDeque::new(),
            clip: None,
            band: None,
            held: false,
            cue_gain: 1.0,
            pitch: 1.0,
            own_gain: 1.0,
        }
    }

    pub fn voices(&mut self) -> &mut Voices {
        &mut self.voices
    }

    /// Says these after what is already waiting.
    pub fn cue(&mut self, clips: &[String]) {
        self.batches.push_back(Player::batch(clips));
    }

    /// Says these as soon as the clip that is heard now has ended. The rest goes on after them.
    /// The last words of a sentence come first, so no number loses its unit.
    pub fn cue_now(&mut self, clips: &[String]) {
        let ends = self.batches.front().is_some_and(|b| b.begun && b.clips.len() <= 2);
        self.batches.insert(usize::from(ends), Player::batch(clips));
    }

    fn batch(clips: &[String]) -> Batch {
        Batch { clips: clips.iter().map(|id| format!("cue-{id}")).collect(), begun: false }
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

    /// Forgets everything.
    pub fn stop(&mut self) {
        self.batches.clear();
        self.clip = None;
        self.band = None;
    }

    /// True when `fill` has something to give.
    pub fn is_active(&self) -> bool {
        !self.held && (self.talks() || self.band.as_ref().is_some_and(Band::plays))
    }

    fn talks(&self) -> bool {
        self.clip.is_some() || !self.batches.is_empty()
    }

    /// Takes the next clip that there is a sound for.
    fn next(&mut self) {
        while let Some(batch) = self.batches.front_mut().filter(|_| self.clip.is_none()) {
            batch.begun = true;
            let Some(clip) = batch.clips.pop_front() else {
                self.batches.pop_front();
                continue;
            };
            self.clip = self.voices.load(&clip).map(|sound| {
                let mut sound = shift(&sound, self.pitch);
                sound.resize(sound.len() + frames(CUE_GAP), 0.0);
                Clip { sound, at: 0 }
            });
        }
    }

    /// Fills the buffer, left and right in turn. False when it is all silence and nothing follows.
    pub fn fill(&mut self, out: &mut [i16]) -> bool {
        out.fill(0);
        if !self.is_active() {
            return false;
        }
        for frame in out.as_chunks_mut::<2>().0 {
            if self.clip.is_none() {
                self.next();
            }
            let mut talk = 0.0;
            if let Some(Clip { sound, at }) = &mut self.clip {
                talk = sound.get(*at).copied().unwrap_or(0.0) * self.cue_gain;
                *at += 1;
                if *at >= sound.len() {
                    self.clip = None;
                }
            }
            let (mut l, mut r) = (talk, talk);
            let talks = self.talks();
            if let Some(band) = self.band.as_mut().filter(|b| b.plays()) {
                // It stays low until all is said and comes back slowly.
                let under = if talks { 0.22 } else { 1.0 };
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

    fn power(sound: &[i16]) -> f64 {
        sound.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / sound.len() as f64
    }

    /// A voice that hums every word for a second, and the folder that it is in.
    fn hums(name: &str, words: &[&str]) -> (Voices, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("paceborne-player-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let hum: Vec<i16> = (0..48_000).map(|i| ((i as f32 * 0.03).sin() * 16_000.0) as i16).collect();
        for word in words {
            std::fs::write(dir.join(format!("cue-{word}.wav")), crate::wav::encode(crate::RATE, &hum)).unwrap();
        }
        let mut voices = Voices::default();
        voices.set_spoken(dir.clone());
        (voices, dir)
    }

    #[test]
    fn says_what_it_can_and_ends() {
        let (voices, dir) = hums("says", &["a"]);
        let mut p = Player::new(voices);
        assert!(!p.is_active() && !p.fill(&mut [0; 64]));
        p.cue(&["a".into(), "missing".into(), "a".into()]);
        assert!(p.is_active());
        assert!(power(&play(&mut p, 2.0)) > 1e6);
        play(&mut p, 0.2);
        assert!(!p.is_active());
        p.cue_gain = 0.5;
        p.cue(&["a".into()]);
        let loudest = play(&mut p, 1.0).iter().map(|x| x.unsigned_abs()).max().unwrap();
        assert!((6_000..9_000).contains(&loudest), "{loudest}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_sample_becomes_a_file() {
        let (voices, dir) = hums("sample", &["a", "b"]);
        let sound = crate::wav::decode(&record_coach(voices, &["a", "b"], 1.1)).unwrap();
        let seconds = sound.len() as f32 / RATE;
        assert!((2.0..=3.1).contains(&seconds), "{seconds}");
        assert!(sound.iter().any(|x| x.abs() > 0.05));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_turn_waits_for_the_last_word_of_the_coach() {
        let order = |begun: bool, left: usize| {
            let mut p = Player::new(Voices::default());
            let words: Vec<String> = vec!["x".into(); left];
            p.batches.push_back(Batch { begun, ..Player::batch(&words) });
            p.cue_now(&["turn-left".into()]);
            p.batches.iter().position(|b| b.clips.front().is_some_and(|c| c == "cue-turn-left")).unwrap()
        };
        assert_eq!(order(true, 1), 1, "\"Behind by 10\" keeps its \"seconds\"");
        assert_eq!(order(true, 6), 0);
        assert_eq!(order(false, 1), 0);
    }

    #[test]
    fn own_music_steps_back_for_a_voice() {
        let (voices, dir) = hums("band", &["quiet"]);
        std::fs::write(dir.join("cue-quiet.wav"), crate::wav::encode(crate::RATE, &[0; 48_000 * 6])).unwrap();
        let mut p = Player::new(voices);
        p.own(Own::Beat(Box::new(Beat::new(None))));
        assert!(!p.is_active(), "nothing is heard before the start");
        p.go(true, Some(180));
        play(&mut p, 4.0);
        let alone = power(&play(&mut p, 4.0));
        p.cue(&["quiet".into()]);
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
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn holds_and_goes_on() {
        let (voices, dir) = hums("hold", &["a"]);
        let mut p = Player::new(voices);
        p.cue(&["a".into()]);
        p.hold(true);
        assert!(play(&mut p, 5.0).iter().all(|x| *x == 0) && !p.is_active());
        p.hold(false);
        assert!(power(&play(&mut p, 1.2)) > 1e6 && !p.is_active());
        p.cue(&vec!["a".into(); 9]);
        p.stop();
        assert!(!p.is_active());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
