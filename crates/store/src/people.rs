// SPDX-License-Identifier: Apache-2.0
//! Several people on one device. The files of whoever uses the app lie in the data folder itself,
//! where every part of the app looks for them. Those of the others wait in folders of their own.

use crate::{Result, Store};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{PoisonError, RwLock, RwLockReadGuard},
};

const LIST: &str = "people.json";
const FOLDER: &str = "people";
/// What belongs to one person. Voices, saved maps and songs serve everybody, and other files in a
/// folder that somebody chose are not touched.
pub const OWN: [&str; 12] = [
    crate::FILE,
    "paceborne.db-wal",
    "paceborne.db-shm",
    "live.json",
    "glance.json",
    "first-page.html",
    "launch.json",
    "chat-key",
    "open-key",
    "online-key",
    "reminders.json",
    "emergency.json",
];

static STAY: RwLock<()> = RwLock::new(());

/// Nobody else gets the app while this is held, so work on another thread stays with one person's files.
pub fn stay() -> RwLockReadGuard<'static, ()> {
    STAY.read().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Step {
    /// The files of the one before are put away.
    Away,
    /// The files of the next one are brought.
    Here,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct List {
    now: u32,
    turn: Option<(Step, u32)>,
}

impl Default for List {
    fn default() -> List {
        List { now: 1, turn: None }
    }
}

fn read(dir: &Path) -> io::Result<List> {
    match fs::read(dir.join(LIST)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(List::default()),
        Err(e) => Err(e),
    }
}

fn write(dir: &Path, list: List) -> io::Result<()> {
    let part = dir.join("people.part");
    fs::write(&part, serde_json::to_vec(&list)?)?;
    fs::rename(part, dir.join(LIST))
}

fn folder(dir: &Path, person: u32) -> PathBuf {
    dir.join(FOLDER).join(person.to_string())
}

fn shift(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for name in OWN {
        match fs::rename(from.join(name), to.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Finishes a change that was cut off. Belongs before anything is opened.
pub fn settle(dir: &Path) -> io::Result<()> {
    let mut list = read(dir)?;
    if let Some((Step::Away, to)) = list.turn {
        shift(dir, &folder(dir, list.now))?;
        list.turn = Some((Step::Here, to));
        write(dir, list)?;
    }
    if let Some((Step::Here, to)) = list.turn {
        shift(&folder(dir, to), dir)?;
        write(dir, List { now: to, turn: None })?;
    }
    Ok(())
}

/// Gives the app to somebody else. Nothing may have the database open.
pub fn turn_to(dir: &Path, person: u32) -> io::Result<()> {
    let list = read(dir)?;
    if list.now == person || !all(dir)?.contains(&person) {
        return Ok(());
    }
    let _alone = STAY.write().unwrap_or_else(PoisonError::into_inner);
    write(dir, List { turn: Some((Step::Away, person)), ..list })?;
    settle(dir)
}

/// Who uses the app now.
pub fn now(dir: &Path) -> io::Result<u32> {
    Ok(read(dir)?.now)
}

/// Everybody, in the order in which they came.
pub fn all(dir: &Path) -> io::Result<Vec<u32>> {
    let mut all = vec![now(dir)?];
    match fs::read_dir(dir.join(FOLDER)) {
        Ok(folders) => {
            all.extend(folders.flatten().filter_map(|f| f.file_name().to_str()?.parse::<u32>().ok()));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    all.sort_unstable();
    all.dedup();
    Ok(all)
}

/// The data of somebody who does not use the app now.
pub fn open(dir: &Path, person: u32) -> Result<Store> {
    Store::open(&folder(dir, person))
}

/// Makes room for one more person, who will answer the first questions.
pub fn add(dir: &Path, name: &str) -> Result<u32> {
    let person = all(dir)?.last().map_or(1, |last| last + 1);
    // Even without a change the list says who is who.
    write(dir, read(dir)?)?;
    let store = open(dir, person)?;
    let mut profile = store.profile()?;
    profile.name = name.into();
    store.put("profile", &profile)?;
    Ok(person)
}

/// Deletes whoever uses the app now, and gives it to the first of the others. False when there is nobody else.
pub fn leave(dir: &Path) -> io::Result<bool> {
    let person = now(dir)?;
    let Some(next) = all(dir)?.into_iter().find(|p| *p != person) else { return Ok(false) };
    turn_to(dir, next)?;
    remove(dir, person)?;
    Ok(true)
}

/// Deletes everything of somebody who does not use the app now.
pub fn remove(dir: &Path, person: u32) -> io::Result<()> {
    if now(dir)? == person {
        return Err(io::Error::other("this person uses the app now"));
    }
    fs::remove_dir_all(folder(dir, person))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("paceborne-people-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("voices")).unwrap();
        fs::write(dir.join("voices/first.pack"), "voices").unwrap();
        fs::write(dir.join("glance.json"), "first").unwrap();
        Store::open(&dir).unwrap().put("who", &"first".to_string()).unwrap();
        dir
    }

    fn who(dir: &Path) -> String {
        Store::open(dir).unwrap().get("who").unwrap()
    }

    #[test]
    fn everybody_finds_their_own_data() {
        let dir = fresh("own");
        assert_eq!(all(&dir).unwrap(), [1]);
        let second = add(&dir, "Tam").unwrap();
        assert_eq!((second, all(&dir).unwrap(), now(&dir).unwrap()), (2, vec![1, 2], 1));
        turn_to(&dir, second).unwrap();
        assert_eq!((all(&dir).unwrap(), now(&dir).unwrap()), (vec![1, 2], 2));
        let store = Store::open(&dir).unwrap();
        assert_eq!((store.profile().unwrap().name.as_str(), store.get::<String>("who").unwrap().as_str()), ("Tam", ""));
        drop(store);
        assert!(dir.join("voices/first.pack").is_file() && !dir.join("glance.json").exists());
        assert_eq!(open(&dir, 1).unwrap().get::<String>("who").unwrap(), "first");
        turn_to(&dir, 1).unwrap();
        assert_eq!(who(&dir), "first");
        assert_eq!(fs::read_to_string(dir.join("glance.json")).unwrap(), "first");
        assert!(remove(&dir, 1).is_err());
        remove(&dir, 2).unwrap();
        assert_eq!(all(&dir).unwrap(), [1]);
        turn_to(&dir, 2).unwrap();
        assert_eq!(who(&dir), "first");
        assert!(!leave(&dir).unwrap());
        add(&dir, "Ida").unwrap();
        assert!(leave(&dir).unwrap());
        assert_eq!((all(&dir).unwrap(), Store::open(&dir).unwrap().profile().unwrap().name.as_str()), (vec![2], "Ida"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_change_that_was_cut_off_goes_on() {
        for cut in 0..2 {
            let dir = fresh(&format!("cut{cut}"));
            add(&dir, "Tam").unwrap();
            let away = folder(&dir, 1);
            fs::create_dir_all(&away).unwrap();
            fs::rename(dir.join("glance.json"), away.join("glance.json")).unwrap();
            if cut == 0 {
                write(&dir, List { now: 1, turn: Some((Step::Away, 2)) }).unwrap();
            } else {
                shift(&dir, &away).unwrap();
                fs::rename(folder(&dir, 2).join(crate::FILE), dir.join(crate::FILE)).unwrap();
                write(&dir, List { now: 1, turn: Some((Step::Here, 2)) }).unwrap();
            }
            settle(&dir).unwrap();
            assert_eq!((now(&dir).unwrap(), who(&dir).as_str()), (2, ""));
            turn_to(&dir, 1).unwrap();
            assert_eq!(who(&dir), "first");
            assert!(dir.join("glance.json").is_file());
            fs::remove_dir_all(dir).unwrap();
        }
    }
}
