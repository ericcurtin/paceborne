// SPDX-License-Identifier: Apache-2.0
//! Voice packs: many short Opus clips in one file. `tools/voice/README.md` describes the format.

use std::{
    collections::HashMap,
    fs::File,
    io::{Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const MAGIC: &[u8; 8] = b"PBPACK1\n";

#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("this is not a voice pack, or it is damaged")]
    Damaged,
}

enum Source {
    Memory(Vec<u8>),
    File(Mutex<File>),
}

pub struct Pack {
    index: HashMap<String, (u64, u32)>,
    start: u64,
    source: Source,
}

fn index(head: &[u8]) -> Result<HashMap<String, (u64, u32)>, PackError> {
    serde_json::from_slice(head).map_err(|_| PackError::Damaged)
}

impl Pack {
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Pack, PackError> {
        let size = bytes.get(8..12).filter(|_| bytes.starts_with(MAGIC)).ok_or(PackError::Damaged)?;
        let start = 12 + u32::from_le_bytes(size.try_into().unwrap()) as usize;
        let index = index(bytes.get(12..start).ok_or(PackError::Damaged)?)?;
        let end = (bytes.len() - start) as u64;
        if index.values().any(|(at, n)| at + u64::from(*n) > end) {
            return Err(PackError::Damaged);
        }
        Ok(Pack { index, start: start as u64, source: Source::Memory(bytes) })
    }

    /// Only the index stays in memory.
    pub fn open(path: &Path) -> Result<Pack, PackError> {
        let mut file = File::open(path)?;
        let all = file.metadata()?.len();
        let mut head = [0; 12];
        file.read_exact(&mut head)?;
        let size = u64::from(u32::from_le_bytes(head[8..].try_into().unwrap()));
        if &head[..8] != MAGIC || 12 + size > all {
            return Err(PackError::Damaged);
        }
        let mut text = vec![0; size as usize];
        file.read_exact(&mut text)?;
        let index = index(&text)?;
        if index.values().any(|(at, n)| 12 + size + at + u64::from(*n) > all) {
            return Err(PackError::Damaged);
        }
        Ok(Pack { index, start: 12 + size, source: Source::File(Mutex::new(file)) })
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    pub fn has(&self, clip: &str) -> bool {
        self.index.contains_key(clip)
    }

    fn bytes(&self, clip: &str) -> Option<Vec<u8>> {
        let (at, size) = *self.index.get(clip)?;
        let at = self.start + at;
        match &self.source {
            Source::Memory(all) => all.get(at as usize..at as usize + size as usize).map(<[u8]>::to_vec),
            Source::File(file) => {
                let mut file = file.lock().ok()?;
                let mut out = vec![0; size as usize];
                file.seek(SeekFrom::Start(at)).ok()?;
                file.read_exact(&mut out).ok()?;
                Some(out)
            }
        }
    }
}

/// All packs that are there. The newest one with a clip is used.
#[derive(Clone, Default)]
pub struct Voices {
    packs: Vec<Arc<Pack>>,
    /// Lines without a recording, spoken by the voice of the phone: one WAV file for each clip.
    spoken: Option<PathBuf>,
    /// The phone says the cues of the coach too, though they are recorded.
    phone: bool,
}

impl Voices {
    pub fn add(&mut self, pack: Pack) {
        self.packs.push(Arc::new(pack));
    }

    pub fn has(&self, clip: &str) -> bool {
        self.packs.iter().any(|p| p.has(clip))
    }

    /// True when `load` finds something, the voice of the phone counted.
    pub fn can_say(&self, clip: &str) -> bool {
        self.has(clip) || self.spoken.as_ref().is_some_and(|dir| dir.join(format!("{clip}.wav")).is_file())
    }

    /// True when nothing is there for it yet, and the voice of the phone may still be making it.
    pub fn may_come(&self, clip: &str) -> bool {
        self.spoken.as_ref().is_some_and(|dir| dir.is_dir()) && !self.can_say(clip)
    }

    pub fn set_spoken(&mut self, dir: PathBuf) {
        self.spoken = Some(dir);
    }

    pub fn set_phone(&mut self, phone: bool) {
        self.phone = phone;
    }

    fn load_spoken(&self, clip: &str) -> Option<Vec<f32>> {
        crate::wav::decode(&std::fs::read(self.spoken.as_ref()?.join(format!("{clip}.wav"))).ok()?)
    }

    /// One channel at `RATE`.
    pub fn load(&self, clip: &str) -> Option<Vec<f32>> {
        if self.phone && clip.starts_with("cue-") {
            if let Some(sound) = self.load_spoken(clip) {
                return Some(sound);
            }
        }
        let packed = self.packs.iter().rev().find_map(|p| crate::ogg::decode(&p.bytes(clip)?));
        packed.or_else(|| self.load_spoken(clip))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(clips: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut index, mut body) = (serde_json::Map::new(), Vec::new());
        for (name, bytes) in clips {
            index.insert(name.to_string(), serde_json::json!([body.len(), bytes.len()]));
            body.extend(*bytes);
        }
        let index = serde_json::to_vec(&index).unwrap();
        [&MAGIC[..], &(index.len() as u32).to_le_bytes(), &index, &body].concat()
    }

    #[test]
    fn finds_clips_in_memory_and_on_disk() {
        let bytes = pack(&[("a", b"one"), ("b", b"three")]);
        let path = std::env::temp_dir().join(format!("paceborne-pack-{}", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        for pack in [Pack::from_bytes(bytes.clone()).unwrap(), Pack::open(&path).unwrap()] {
            assert_eq!(pack.len(), 2);
            assert_eq!(pack.bytes("b").unwrap(), b"three");
            assert!(pack.has("a") && pack.bytes("c").is_none());
        }
        std::fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
        assert!(matches!(Pack::open(&path), Err(PackError::Damaged)));
        std::fs::remove_file(path).unwrap();
        for cut in 0..bytes.len() {
            assert!(Pack::from_bytes(bytes[..cut].to_vec()).is_err());
        }
    }

    #[test]
    fn a_damaged_clip_is_silent() {
        let mut voices = Voices::default();
        voices.add(Pack::from_bytes(pack(&[("a", b"OggS, but nothing more than that here")])).unwrap());
        assert!(voices.has("a") && voices.load("a").is_none());
    }
}
