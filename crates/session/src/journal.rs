// SPDX-License-Identifier: Apache-2.0
//! A file with one line for the plan and one for each input. A run that was cut off is played
//! again from it, up to the last whole line.

use crate::session::{Plan, Session, SessionInput};
use std::{
    fs::{File, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub struct Journal {
    path: PathBuf,
    file: File,
    synced: Instant,
}

/// At most this much is lost when the power goes. When only the app goes, nothing is.
const SYNC: Duration = Duration::from_secs(5);

impl Journal {
    pub fn create(path: &Path, plan: &Plan) -> io::Result<Journal> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut file = File::create(path)?;
        let mut line = serde_json::to_vec(plan)?;
        line.push(b'\n');
        file.write_all(&line)?;
        file.sync_data()?;
        Ok(Journal { path: path.into(), file, synced: Instant::now() })
    }

    pub fn add(&mut self, ms: i64, input: &SessionInput) -> io::Result<()> {
        // One write for each line, so that the system has it at once.
        let mut line = serde_json::to_vec(&(ms, input))?;
        line.push(b'\n');
        self.file.write_all(&line)?;
        if self.synced.elapsed() >= SYNC {
            self.file.sync_data()?;
            self.synced = Instant::now();
        }
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn remove(self) -> io::Result<()> {
        std::fs::remove_file(&self.path)
    }

    /// The run in a journal file and the time of its last input, ready to go on.
    pub fn restore(path: &Path) -> io::Result<Option<(Session, i64, Journal)>> {
        let bytes = match std::fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            other => other?,
        };
        let Some((session, last, good)) = replay(&bytes) else { return Ok(None) };
        let file = OpenOptions::new().write(true).open(path)?;
        // Half a line at the end would spoil the next one.
        file.set_len(good as u64)?;
        let mut file = file;
        io::Seek::seek(&mut file, io::SeekFrom::End(0))?;
        Ok(Some((session, last, Journal { path: path.into(), file, synced: Instant::now() })))
    }
}

/// The plan in the first line. Versions up to 0.1.133 kept sessions for a room in `mission`, and the
/// clock of those never stood still.
fn plan(line: &[u8]) -> Option<Plan> {
    let whole: serde_json::Value = serde_json::from_slice(line).ok()?;
    let in_a_room = whole["mission"]["mission"]["kind"] == "home";
    let mut plan: Plan = serde_json::from_value(whole).ok()?;
    plan.settings.auto_pause &= !in_a_room;
    Some(plan)
}

/// Plays a journal. Also gives the time of the last input and the length of the sound part.
pub fn replay(bytes: &[u8]) -> Option<(Session, i64, usize)> {
    let end = bytes.iter().position(|b| *b == b'\n')?;
    let mut session = Session::new(plan(&bytes[..end])?);
    let (mut at, mut last) = (end + 1, 0);
    while let Some(length) = bytes[at..].iter().position(|b| *b == b'\n') {
        let line = &bytes[at..at + length];
        match serde_json::from_slice::<(i64, SessionInput)>(line) {
            Ok((ms, input)) => {
                session.input(ms, &input);
                last = ms;
            }
            // A whole line is an input of another version, which changes nothing here.
            Err(_) if serde_json::from_slice::<(i64, serde_json::Value)>(line).is_ok() => {}
            Err(_) => break,
        }
        at += length + 1;
    }
    Some((session, last, at))
}
