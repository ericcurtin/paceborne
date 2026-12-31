// SPDX-License-Identifier: Apache-2.0
//! The listener's own music files, one after another. They are read bit by bit while they play.

use crate::synth::{Noise, RATE};
use std::{
    fs::File,
    path::{Path, PathBuf},
};
use symphonia::core::{
    codecs::audio::{AudioDecoder, AudioDecoderOptions},
    errors::Error,
    formats::{probe::Hint, FormatOptions, FormatReader, TrackType},
    io::{MediaSourceStream, MediaSourceStreamOptions},
    meta::MetadataOptions,
};

pub const FOLDER: &str = "music";
pub const KINDS: [&str; 8] = ["mp3", "m4a", "aac", "flac", "ogg", "oga", "wav", "mp4"];

/// The files in the app's own music folder, by name.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join(FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| KINDS.contains(&e.to_lowercase().as_str())))
        .collect();
    files.sort_by_key(|p| name(p).to_lowercase());
    files
}

pub fn name(file: &Path) -> String {
    file.file_stem().unwrap_or_default().to_string_lossy().into()
}

/// Whether it can be played, and for how many seconds as far as the file says.
pub fn check(file: &Path) -> Option<Option<f64>> {
    let mut song = Song::open(file)?;
    song.more().then_some(song.seconds)
}

struct Song {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    seconds: Option<f64>,
    /// Left and right in turn, at the file's own rate.
    sound: Vec<f32>,
    /// In frames of the file.
    at: f64,
    /// Frames of the file for each frame that is heard.
    step: f64,
}

impl Song {
    fn open(file: &Path) -> Option<Song> {
        let source = MediaSourceStream::new(Box::new(File::open(file).ok()?), MediaSourceStreamOptions::default());
        let mut hint = Hint::new();
        if let Some(kind) = file.extension().and_then(|e| e.to_str()) {
            hint.with_extension(kind);
        }
        let reader = symphonia::default::get_probe()
            .probe(&hint, source, FormatOptions::default(), MetadataOptions::default())
            .ok()?;
        let track = reader.default_track(TrackType::Audio)?;
        let params = track.codec_params.as_ref()?.audio()?;
        let rate = params.sample_rate;
        let decoder =
            symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).ok()?;
        let seconds = track.num_frames.zip(rate).map(|(n, rate)| n as f64 / f64::from(rate.max(1)));
        let track = track.id;
        Some(Song { reader, decoder, track, seconds, sound: Vec::new(), at: 0.0, step: 1.0 })
    }

    /// Reads the next piece. False at the end.
    fn more(&mut self) -> bool {
        // A few frames stay for the curve between two samples.
        let used = (self.at as usize).saturating_sub(1).min(self.sound.len() / 2);
        self.sound.drain(..used * 2);
        self.at -= used as f64;
        let mut errors = 0;
        while errors < 50 {
            let packet = match self.reader.next_packet() {
                Ok(Some(packet)) => packet,
                _ => return false,
            };
            if packet.track_id != self.track {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(piece) if piece.frames() == 0 => {}
                Ok(piece) => {
                    let sides = piece.num_planes().max(1);
                    self.step = f64::from(piece.spec().rate()) / f64::from(RATE);
                    let mut all: Vec<f32> = Vec::new();
                    piece.copy_to_vec_interleaved(&mut all);
                    self.sound.extend(all.chunks_exact(sides).flat_map(|f| [f[0], f[1.min(sides - 1)]]));
                    return true;
                }
                Err(Error::DecodeError(_)) => errors += 1,
                Err(_) => return false,
            }
        }
        false
    }

    fn next(&mut self) -> Option<[f32; 2]> {
        while self.at as usize + 2 >= self.sound.len() / 2 {
            if !self.more() {
                return None;
            }
        }
        let i = self.at as usize;
        let t = (self.at - i as f64) as f32;
        self.at += self.step;
        // A smooth curve through four samples.
        Some([0, 1].map(|side| {
            let x = |k: usize| self.sound[k * 2 + side];
            let (a, b, c, d) = (x(i.saturating_sub(1)), x(i), x(i + 1), x(i + 2));
            b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
        }))
    }
}

pub struct Songs {
    files: Vec<PathBuf>,
    /// The file that comes next.
    next: usize,
    now: Option<Song>,
    /// So many were opened since something was heard.
    silent: usize,
}

impl Songs {
    /// With `mix`, in an order that this number decides.
    pub fn new(mut files: Vec<PathBuf>, mix: Option<u32>) -> Songs {
        if let Some(seed) = mix {
            let mut noise = Noise::new(seed);
            for i in (1..files.len()).rev() {
                files.swap(i, (noise.between(0.0, (i + 1) as f32) as usize).min(i));
            }
        }
        Songs { files, next: 0, now: None, silent: 0 }
    }

    /// Nothing can be played.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() || self.silent > self.files.len()
    }

    pub fn title(&self) -> Option<String> {
        let last = self.files.len().checked_sub(1)?;
        let at = if self.now.is_some() { self.next.checked_sub(1).unwrap_or(last) } else { self.next };
        self.files.get(at).map(|f| name(f))
    }

    pub fn skip(&mut self) {
        self.now = None;
    }

    pub fn frame(&mut self) -> [f32; 2] {
        while !self.is_empty() {
            if let Some(frame) = self.now.as_mut().and_then(Song::next) {
                self.silent = 0;
                return frame;
            }
            self.silent += 1;
            self.now = Song::open(&self.files[self.next]);
            self.next = (self.next + 1) % self.files.len();
        }
        [0.0; 2]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("paceborne-songs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(FOLDER)).unwrap();
        dir
    }

    /// A tone of 440 Hz.
    fn tone(dir: &Path, name: &str, rate: u32, seconds: f32) {
        let n = (seconds * rate as f32) as usize;
        let wave = |i: usize| ((i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 16_000.0) as i16;
        let sound: Vec<i16> = (0..n).map(wave).collect();
        std::fs::write(dir.join(FOLDER).join(name), crate::wav::encode(rate, &sound)).unwrap();
    }

    #[test]
    fn plays_one_after_another_at_the_right_pitch() {
        let dir = folder("row");
        tone(&dir, "b second.wav", 44_100, 1.0);
        tone(&dir, "A first.wav", 22_050, 1.0);
        std::fs::write(dir.join(FOLDER).join("a broken.mp3"), b"no music").unwrap();
        std::fs::write(dir.join(FOLDER).join("list.txt"), b"x").unwrap();
        let files = list(&dir);
        assert_eq!(files.iter().map(|f| name(f)).collect::<Vec<_>>(), ["a broken", "A first", "b second"]);
        assert!(check(&files[0]).is_none());
        assert!((check(&files[1]).unwrap().unwrap() - 1.0).abs() < 0.01);
        let mut songs = Songs::new(files, None);
        let mut titles = Vec::new();
        let (mut last, mut waves, mut loudest) = (0.0, 0, 0.0f32);
        for _ in 0..RATE as usize * 19 / 10 {
            let [l, r] = songs.frame();
            assert_eq!(l, r);
            waves += u32::from(last < 0.0 && l >= 0.0);
            loudest = loudest.max(l.abs());
            last = l;
            let title = songs.title().unwrap();
            if titles.last() != Some(&title) {
                titles.push(title);
            }
        }
        assert_eq!(titles, ["A first", "b second"]);
        assert!((830..=842).contains(&waves), "{waves}");
        assert!((0.45..0.52).contains(&loudest), "{loudest}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ends_when_nothing_can_be_played() {
        let dir = folder("bad");
        for name in ["a.mp3", "b.flac"] {
            std::fs::write(dir.join(FOLDER).join(name), b"no music").unwrap();
        }
        let mut songs = Songs::new(list(&dir), Some(5));
        assert!(!songs.is_empty());
        assert_eq!(songs.frame(), [0.0; 2]);
        assert!(songs.is_empty() && Songs::new(Vec::new(), None).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
