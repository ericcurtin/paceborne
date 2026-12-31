// SPDX-License-Identifier: Apache-2.0
//! Several devices of one person meet in a folder or on a server. Each writes files of its own there,
//! encrypted like a backup, and takes in those of the others. docs/BACKUP.md tells how.

use crate::{
    backup::{self, Folder, COST},
    Error, Result,
};
pub use paceborne_store::sync::{Came, KEY};
use paceborne_store::Store;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// About as much goes into one file, before it is packed. A server takes 8 MB at a time.
const ROOM: u64 = 5 << 20;
/// So many files more than twice what a full copy takes are too many.
const MANY: usize = 30;

/// Where the devices meet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum At {
    /// The server that this device is signed in to.
    Server,
    Folder(PathBuf),
}

/// What this device knows of the others. It stays on this device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub at: At,
    /// The name of this device in the names of its files.
    pub me: String,
    password: String,
    /// The last file that this device wrote.
    #[serde(default)]
    number: u32,
    /// How many files the last full copy took.
    #[serde(default)]
    full: usize,
    /// What was taken in from each other device.
    #[serde(default)]
    taken: BTreeMap<String, BTreeSet<u32>>,
    /// When each other device wrote last.
    #[serde(default)]
    pub others: BTreeMap<String, i64>,
    /// When it last went well.
    #[serde(default)]
    pub at_ms: Option<i64>,
}

/// So many digits end the name of a device, after a word for its kind.
pub const DIGITS: usize = 10;

impl State {
    pub fn new(at: At, kind: &str, password: String) -> Result<State> {
        let mut random = [0; DIGITS / 2];
        getrandom::fill(&mut random).map_err(io::Error::other)?;
        let digits: String = random.iter().map(|b| format!("{b:02x}")).collect();
        Ok(State {
            at,
            me: format!("{kind}{digits}"),
            password,
            number: 0,
            full: 0,
            taken: BTreeMap::new(),
            others: BTreeMap::new(),
            at_ms: None,
        })
    }
}

/// A file at the place where the devices meet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub at_ms: i64,
}

pub trait Place {
    fn files(&mut self) -> Result<Vec<Found>>;
    fn get(&mut self, name: &str) -> Result<Vec<u8>>;
    fn put(&mut self, name: &str, data: Vec<u8>) -> Result<()>;
    fn remove(&mut self, name: &str) -> Result<()>;
}

/// A folder that something else carries from device to device, or a drive that both can reach.
pub struct InFolder(pub PathBuf);

impl Place for InFolder {
    fn files(&mut self) -> Result<Vec<Found>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(&self.0)? {
            let entry = entry?;
            let written = entry.metadata().and_then(|m| m.modified()).ok();
            let age = written.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
            let at_ms = i64::try_from(age.as_millis()).unwrap_or(0);
            found.push(Found { name: entry.file_name().to_string_lossy().into_owned(), at_ms });
        }
        Ok(found)
    }

    fn get(&mut self, name: &str) -> Result<Vec<u8>> {
        Ok(fs::read(self.0.join(name))?)
    }

    fn put(&mut self, name: &str, data: Vec<u8>) -> Result<()> {
        // Under its name it is always whole.
        let part = self.0.join(format!(".{name}.part"));
        let written = fs::write(&part, data).and_then(|()| fs::rename(&part, self.0.join(name)));
        if written.is_err() {
            let _ = fs::remove_file(part);
        }
        Ok(written?)
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        Ok(fs::remove_file(self.0.join(name))?)
    }
}

/// Whether a file belongs to this, and is no backup that somebody made.
pub fn is_one(name: &str) -> bool {
    parts(name).is_some()
}

fn name_of(device: &str, number: u32) -> String {
    format!("sync-{device}-{number:05}.{}", backup::ENDING)
}

fn parts(name: &str) -> Option<(&str, u32)> {
    let rest = name.strip_prefix("sync-")?.strip_suffix(backup::ENDING)?.strip_suffix('.')?;
    let (device, number) = rest.split_once('-')?;
    let good = !device.is_empty() && device.bytes().all(|b| b.is_ascii_alphanumeric());
    good.then_some((device, number.parse().ok()?))
}

fn sorted(found: Vec<Found>) -> BTreeMap<String, BTreeMap<u32, i64>> {
    let mut all: BTreeMap<String, BTreeMap<u32, i64>> = BTreeMap::new();
    for file in found {
        if let Some((device, number)) = parts(&file.name) {
            all.entry(device.into()).or_default().insert(number, file.at_ms);
        }
    }
    all
}

/// How it went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Went {
    pub came: Came,
    /// Files that this device wrote.
    pub sent: usize,
    /// Files of others that could not be opened. They are tried again the next time.
    pub shut: usize,
}

struct Round<'a> {
    store: &'a mut Store,
    work: &'a Path,
    place: &'a mut dyn Place,
    state: State,
    now_ms: i64,
    cost: (u32, u32, u32),
}

impl Round<'_> {
    fn keep(&self) -> Result<()> {
        Ok(self.store.put(KEY, &Some(&self.state))?)
    }

    fn open(&mut self, device: &str, number: u32) -> Result<Came> {
        let data = self.place.get(&name_of(device, number))?;
        let folder = Folder::new(self.work)?;
        let sealed = folder.0.join("sealed");
        fs::write(&sealed, data)?;
        let file = folder.0.join(paceborne_store::FILE);
        backup::unlock(&sealed, &file, &self.state.password)?;
        drop(Store::open(&folder.0)?);
        Ok(self.store.take_changes(&file, device, &self.state.me, self.now_ms)?)
    }

    fn take(&mut self, all: &BTreeMap<String, BTreeMap<u32, i64>>, went: &mut Went) -> Result<()> {
        // What is gone from there need not be remembered.
        self.state.taken.retain(|device, _| all.contains_key(device));
        self.state.others.retain(|device, _| all.contains_key(device));
        let first = self.state.at_ms.is_none();
        let me = self.state.me.clone();
        for (device, files) in all.iter().filter(|d| *d.0 != me) {
            let last = files.values().copied().max().unwrap_or(0);
            self.state.others.insert(device.clone(), last);
            let mut taken = self.state.taken.remove(device).unwrap_or_default();
            taken.retain(|n| files.contains_key(n));
            for number in files.keys() {
                if taken.contains(number) {
                    continue;
                }
                match self.open(device, *number) {
                    Ok(came) => {
                        went.came.add(came);
                        taken.insert(*number);
                    }
                    // Before anything is written, a wrong password has to be found.
                    Err(e @ Error::Locked) if first && went.came.is_none() => return Err(e),
                    // It may have come only in part so far.
                    Err(Error::Locked | Error::NotABackup) => went.shut += 1,
                    Err(e) => return Err(e),
                }
            }
            self.state.taken.insert(device.clone(), taken);
            self.keep()?;
        }
        Ok(())
    }

    fn give(&mut self, mine: &BTreeMap<u32, i64>, went: &mut Went) -> Result<()> {
        let mut there: BTreeSet<u32> = mine.keys().copied().collect();
        self.state.number = self.state.number.max(there.last().copied().unwrap_or(0));
        self.store.still_there(&Vec::from_iter(there.iter().copied()))?;
        let anew = there.is_empty() || there.len() > 2 * self.state.full + MANY;
        if anew {
            self.store.send_anew()?;
        }
        loop {
            let folder = Folder::new(self.work)?;
            let number = self.state.number + 1;
            if !self.store.give_changes(&folder.0, number, ROOM)? {
                break;
            }
            let data = backup::sealed(&folder.0.join(paceborne_store::FILE), &self.state.password, self.cost)?;
            self.place.put(&name_of(&self.state.me, number), data)?;
            self.state.number = number;
            there.insert(number);
            went.sent += 1;
            self.keep()?;
        }
        if anew {
            self.state.full = went.sent;
        }
        let needed = self.store.needed()?;
        for number in there.iter().filter(|n| !needed.contains(n)) {
            self.place.remove(&name_of(&self.state.me, *number))?;
        }
        Ok(())
    }

    fn go(mut self) -> Result<Went> {
        let all = sorted(self.place.files()?);
        let mut went = Went::default();
        self.take(&all, &mut went)?;
        self.give(all.get(&self.state.me).unwrap_or(&BTreeMap::new()), &mut went)?;
        self.state.at_ms = Some(self.now_ms);
        self.keep()?;
        Ok(went)
    }
}

/// Begins with it on this device. With files of other devices there, the settings and the story of
/// those count, and the password has to be theirs. An error leaves it switched off.
pub fn begin(store: &mut Store, work: &Path, place: &mut dyn Place, state: State, now_ms: i64) -> Result<Went> {
    begin_with(store, work, place, state, now_ms, COST)
}

fn begin_with(
    store: &mut Store,
    work: &Path,
    place: &mut dyn Place,
    state: State,
    now_ms: i64,
    cost: (u32, u32, u32),
) -> Result<Went> {
    let second = !sorted(place.files()?).is_empty();
    store.begin_sync(second)?;
    let went = Round { store: &mut *store, work, place, state, now_ms, cost }.go();
    if went.is_err() {
        store.put(KEY, &None::<State>)?;
    }
    went
}

/// Takes in what is new and sends what was changed here. Nothing when it is switched off.
pub fn round(store: &mut Store, work: &Path, place: &mut dyn Place, now_ms: i64) -> Result<Option<Went>> {
    round_with(store, work, place, now_ms, COST)
}

fn round_with(
    store: &mut Store,
    work: &Path,
    place: &mut dyn Place,
    now_ms: i64,
    cost: (u32, u32, u32),
) -> Result<Option<Went>> {
    match state(store) {
        Some(state) => Round { store, work, place, state, now_ms, cost }.go().map(Some),
        None => Ok(None),
    }
}

pub fn state(store: &Store) -> Option<State> {
    store.get::<Option<State>>(KEY).ok().flatten()
}

/// Ends it on this device. With `place` the files that this device wrote there go too.
pub fn end(store: &mut Store, place: Option<&mut dyn Place>) -> Result<()> {
    if let (Some(place), Some(state)) = (place, state(store)) {
        remove(place, &state.me)?;
    }
    Ok(store.put(KEY, &None::<State>)?)
}

fn remove(place: &mut dyn Place, device: &str) -> Result<()> {
    for file in place.files()? {
        if parts(&file.name).is_some_and(|p| p.0 == device) {
            place.remove(&file.name)?;
        }
    }
    Ok(())
}

/// A device that is not used any more: what came from it is sent by this one from now on, and its
/// files go.
pub fn drop_device(store: &mut Store, place: &mut dyn Place, device: &str) -> Result<()> {
    store.adopt(device)?;
    remove(place, device)?;
    if let Some(mut state) = state(store) {
        state.others.remove(device);
        state.taken.remove(device);
        store.put(KEY, &Some(state))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::Activity;

    const CHEAP: (u32, u32, u32) = (64, 1, 1);

    struct Device {
        store: Store,
        dir: PathBuf,
        now_ms: i64,
    }

    impl Device {
        fn new(dir: &Path, name: &str) -> Device {
            let dir = dir.join(name);
            Device { store: Store::open(&dir).unwrap(), dir, now_ms: i64::MAX }
        }

        fn begin(&mut self, at: &Path, password: &str) -> Result<Went> {
            let state = State::new(At::Folder(at.into()), "linux", password.into()).unwrap();
            begin_with(&mut self.store, &self.dir, &mut InFolder(at.into()), state, self.now_ms, CHEAP)
        }

        fn round(&mut self, at: &Path) -> Went {
            round_with(&mut self.store, &self.dir, &mut InFolder(at.into()), self.now_ms, CHEAP).unwrap().unwrap()
        }

        fn run(&self, id: &str, start_ms: i64) {
            let a = Activity { id: id.into(), start_ms, name: id.into(), ..Activity::default() };
            self.store.save(&a, None).unwrap();
        }

        fn names(&self) -> Vec<String> {
            self.store.activities().unwrap().into_iter().map(|a| a.name).collect()
        }
    }

    fn folder(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("paceborne-meet-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let at = dir.join("shared");
        fs::create_dir_all(&at).unwrap();
        (dir, at)
    }

    fn files(at: &Path) -> usize {
        fs::read_dir(at).unwrap().count()
    }

    #[test]
    fn two_devices_meet_in_a_folder() {
        let (dir, at) = folder("two");
        let (mut a, mut b) = (Device::new(&dir, "a"), Device::new(&dir, "b"));
        a.run("morning", 1000);
        b.run("evening", 2000);
        assert_eq!(a.begin(&at, "a long password").unwrap(), Went { sent: 1, ..Went::default() });
        // Nothing of the second device goes out before the password is right.
        assert!(matches!(b.begin(&at, "another password"), Err(Error::Locked)));
        assert_eq!((files(&at), state(&b.store)), (1, None));
        let went = b.begin(&at, "a long password").unwrap();
        assert_eq!((went.came.activities, went.sent, went.shut), (1, 1, 0));
        assert_eq!(a.round(&at).came.activities, 1);
        assert_eq!((a.names(), b.names()), (vec!["evening".to_string(), "morning".into()], a.names()));
        assert_eq!((a.round(&at), b.round(&at)), (Went::default(), Went::default()));

        // Nothing readable lies there, and nothing in the clear stays behind.
        for file in fs::read_dir(&at).unwrap().flatten() {
            assert!(is_one(&file.file_name().to_string_lossy()) && backup::is_one(&file.path()));
        }
        assert!(!fs::read_dir(&a.dir).unwrap().flatten().any(|e| e.path().is_dir()));

        // A file that came only in part is taken when it is whole.
        b.run("night", 3000);
        assert_eq!(b.round(&at).sent, 1);
        let last = fs::read_dir(&at).unwrap().flatten().map(|e| e.path()).max_by_key(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            parts(&name).map(|x| x.1)
        });
        let last = last.unwrap();
        let whole = fs::read(&last).unwrap();
        fs::write(&last, &whole[..whole.len() / 2]).unwrap();
        assert_eq!(a.round(&at).shut, 1);
        fs::write(&last, &whole).unwrap();
        assert_eq!((a.round(&at).came.activities, a.names().len()), (1, 3));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn old_files_go_and_a_lost_device_is_taken_over() {
        let (dir, at) = folder("old");
        let (mut a, mut b) = (Device::new(&dir, "a"), Device::new(&dir, "b"));
        b.run("other", 1);
        b.begin(&at, "a long password").unwrap();
        a.begin(&at, "a long password").unwrap();
        for i in 0..=MANY as i64 + 3 {
            a.run(&format!("n{i}"), i * 1000);
            a.round(&at);
        }
        // The full copy took the place of the many small ones.
        assert!(files(&at) < 8, "{}", files(&at));
        assert_eq!(b.round(&at).came.activities, MANY + 4);

        let lost = state(&b.store).unwrap().me;
        assert_eq!(state(&a.store).unwrap().others.keys().collect::<Vec<_>>(), [&lost]);
        drop_device(&mut a.store, &mut InFolder(at.clone()), &lost).unwrap();
        a.round(&at);
        let mut c = Device::new(&dir, "c");
        c.begin(&at, "a long password").unwrap();
        assert_eq!(c.names().len(), MANY + 5);
        end(&mut c.store, Some(&mut InFolder(at.clone()))).unwrap();
        assert_eq!(state(&c.store), None);
        end(&mut a.store, Some(&mut InFolder(at.clone()))).unwrap();
        assert_eq!(files(&at), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names_tell_whose_file_it_is() {
        assert_eq!(parts(&name_of("a1b2", 7)), Some(("a1b2", 7)));
        for wrong in ["paceborne-2026-12-31.paceborne", "sync-.paceborne", "sync-a1-7.zip", "sync-../x-7.paceborne"] {
            assert!(!is_one(wrong), "{wrong}");
        }
    }
}
