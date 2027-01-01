// SPDX-License-Identifier: Apache-2.0
//! The voice packs that can be fetched later: what there is, what is here already, and how a
//! download is checked and put in place. Nothing in this file talks to the network.

use crate::Pack;
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

/// A pack in `assets.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Offer {
    pub name: String,
    /// For people, such as "Season 1".
    pub what: String,
    pub release: String,
    pub sha256: String,
    pub size: u64,
    /// The missions with voices in it, by their number or by how it begins: `s01m02`, `s02`, `side`.
    #[serde(default)]
    pub missions: Vec<String>,
    /// Comes with the app.
    #[serde(default)]
    pub inside: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Missing,
    /// There is another version than the one that this app knows. It still works.
    Other,
    Here,
}

#[derive(Debug, thiserror::Error)]
pub enum KeepError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("the download is damaged")]
    Damaged,
    #[error("stopped")]
    Stopped,
}

/// Also those that come with the app.
pub fn all() -> Vec<Offer> {
    read(include_str!("../../../assets.toml"))
}

/// All packs that do not come with the app, in the order of the story.
pub fn offers() -> Vec<Offer> {
    let mut all = all();
    all.retain(|o| !o.inside);
    all
}

/// The pack to fetch for a mission, unless its voices come with the app.
pub fn offer_for(mission: &str) -> Option<Offer> {
    find(all(), mission)
}

fn find(all: Vec<Offer>, mission: &str) -> Option<Offer> {
    let has = |o: &Offer| o.missions.iter().any(|m| mission.starts_with(m.as_str()));
    if all.iter().any(|o| o.inside && has(o)) {
        return None;
    }
    all.into_iter().find(has)
}

fn read(text: &str) -> Vec<Offer> {
    #[derive(Deserialize)]
    struct List {
        #[serde(default)]
        asset: Vec<Offer>,
    }
    toml::from_str::<List>(text).map(|l| l.asset).unwrap_or_default()
}

impl Offer {
    pub fn url(&self) -> String {
        format!("{}/releases/download/{}/{}", env!("CARGO_PKG_REPOSITORY"), self.release, self.name)
    }

    fn file(&self, data: &Path) -> PathBuf {
        data.join("voices").join(&self.name)
    }

    pub fn state(&self, data: &Path) -> State {
        match self.file(data).metadata() {
            Ok(m) if m.len() == self.size => State::Here,
            Ok(_) => State::Other,
            Err(_) => State::Missing,
        }
    }

    /// Takes a download. The pack is only put where the player looks when all of it is right.
    /// `told` hears how many bytes have come, and stops the download with `false`.
    pub fn keep(&self, data: &Path, from: &mut dyn Read, told: &mut dyn FnMut(u64) -> bool) -> Result<(), KeepError> {
        let to = self.file(data);
        std::fs::create_dir_all(data.join("voices"))?;
        // A download that was given up may still hold its file for a while, so each has its own.
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        self.sweep(data);
        let number = format!("{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
        let part = data.join("voices").join(format!("{}.{number}.part", self.name));
        let done = self.fill(&part, from, told).and_then(|()| {
            Pack::open(&part).map_err(|_| KeepError::Damaged)?;
            Ok(std::fs::rename(&part, &to)?)
        });
        if done.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        done
    }

    /// Removes what is left of downloads that were cut off.
    fn sweep(&self, data: &Path) {
        let old = |e: &std::fs::DirEntry| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with(&self.name) && name.ends_with(".part")
        };
        for entry in std::fs::read_dir(data.join("voices")).into_iter().flatten().flatten().filter(old) {
            let _ = std::fs::remove_file(entry.path());
        }
    }

    fn fill(&self, part: &Path, from: &mut dyn Read, told: &mut dyn FnMut(u64) -> bool) -> Result<(), KeepError> {
        let mut file = File::create(part)?;
        take(from, &mut file, self.size, &self.sha256, told)?;
        Ok(file.sync_all()?)
    }

    pub fn remove(&self, data: &Path) -> std::io::Result<()> {
        match std::fs::remove_file(self.file(data)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Reads a download to its end. It is only right with the size and the sum that were expected.
/// `told` hears how many bytes have come, and stops the download with `false`.
pub fn take(
    from: &mut dyn Read,
    to: &mut dyn Write,
    expected: u64,
    sha256: &str,
    told: &mut dyn FnMut(u64) -> bool,
) -> Result<(), KeepError> {
    let (mut sum, mut size, mut buffer) = (Sha256::new(), 0, vec![0; 64 << 10]);
    loop {
        let n = match from.read(&mut buffer) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            other => other?,
        };
        size += n as u64;
        if !told(size) {
            return Err(KeepError::Stopped);
        }
        if n == 0 {
            break;
        }
        if size > expected {
            return Err(KeepError::Damaged);
        }
        sum.update(&buffer[..n]);
        to.write_all(&buffer[..n])?;
    }
    let found: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if size == expected && found == sha256 {
        Ok(())
    } else {
        Err(KeepError::Damaged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(bytes: &[u8]) -> Offer {
        let sha256: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
        let text = format!(
            "[[asset]]\nname = \"voices-s01.pack\"\nwhat = \"Season 1\"\nrelease = \"r\"\nsha256 = \"{sha256}\"\nsize = {}\n",
            bytes.len()
        );
        read(&text).remove(0)
    }

    #[test]
    fn the_list_of_the_app_can_be_read() {
        let all = all();
        assert!(all.iter().any(|o| o.inside));
        assert!(all.iter().all(|o| o.sha256.len() == 64 && o.size > 0 && o.url().starts_with("https://")));
        assert!(offers().iter().all(|o| !o.inside));
    }

    #[test]
    fn finds_the_pack_of_a_mission() {
        let pack = |name: &str, missions: &[&str], inside| Offer {
            name: name.into(),
            missions: missions.iter().map(|m| m.to_string()).collect(),
            inside,
            ..offer(b"")
        };
        let all = [pack("first", &["s01m01"], true), pack("one", &["s01"], false), pack("eight", &["b"], false)];
        let found = |mission| find(all.to_vec(), mission).map(|o| o.name);
        assert_eq!(found("s01m01"), None);
        assert_eq!(found("s01m02").as_deref(), Some("one"));
        assert_eq!(found("b03").as_deref(), Some("eight"));
        assert_eq!(found("s02m01"), None);
        assert_eq!(offer_for("s01m01"), None);
    }

    #[test]
    fn keeps_only_what_is_right() {
        let data = std::env::temp_dir().join(format!("paceborne-shelf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut pack = b"PBPACK1\n".to_vec();
        pack.extend(11u32.to_le_bytes());
        pack.extend(b"{\"a\":[0,3]}one");
        let o = offer(&pack);
        assert_eq!(o.state(&data), State::Missing);

        let mut wrong = pack.clone();
        *wrong.last_mut().unwrap() = b'x';
        for bad in [&wrong[..], &pack[..pack.len() - 1], &[&pack[..], b"more"].concat()] {
            assert!(matches!(o.keep(&data, &mut &bad[..], &mut |_| true), Err(KeepError::Damaged)));
        }
        assert!(matches!(o.keep(&data, &mut &pack[..], &mut |_| false), Err(KeepError::Stopped)));
        assert_eq!((o.state(&data), std::fs::read_dir(data.join("voices")).unwrap().count()), (State::Missing, 0));

        let mut most = 0;
        o.keep(&data, &mut &pack[..], &mut |n| {
            most = n;
            true
        })
        .unwrap();
        assert_eq!((o.state(&data), most), (State::Here, o.size));
        assert!(Pack::open(&o.file(&data)).unwrap().has("a"));
        std::fs::write(o.file(&data), b"an older one").unwrap();
        assert_eq!(o.state(&data), State::Other);
        o.remove(&data).unwrap();
        o.remove(&data).unwrap();
        assert_eq!(o.state(&data), State::Missing);
        std::fs::remove_dir_all(&data).unwrap();
    }
}
