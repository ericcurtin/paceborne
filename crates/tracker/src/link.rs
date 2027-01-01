// SPDX-License-Identifier: Apache-2.0
//! How the screen reaches a run: in the same process, or over a socket in the app's own folder
//! when the run has a process to itself.

use crate::{Host, Status};
use paceborne_core::{Command, Input};
use paceborne_device::Load;
use paceborne_session::SessionInput;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ask {
    Status,
    Do(Command),
    Choose(usize),
    Skip,
    Music(MusicAsk),
    Hold(bool),
    /// How hard the connected trainer is.
    Load(Load),
    /// The speed on the treadmill, in metres per second.
    Pace(f32),
    Discard,
    /// The way from this point of the recording on.
    Way(usize),
    /// The route that is followed.
    Course,
}

/// What the listener does with the music for the whole run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MusicAsk {
    Stop,
    Go,
    Next,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn answer(host: &Host, ask: &Ask) -> Status {
    let ms = now_ms();
    match ask {
        Ask::Status => {}
        Ask::Do(command) => host.input(ms, SessionInput::Sensor(Input::Do(*command))),
        Ask::Choose(option) => host.input(ms, SessionInput::Choose(*option)),
        Ask::Skip => host.input(ms, SessionInput::Skip),
        Ask::Music(ask) => host.music(*ask),
        Ask::Hold(held) => host.hold(*held),
        Ask::Load(load) => host.load(*load),
        Ask::Pace(v) => host.input(ms, SessionInput::Sensor(Input::Pace(*v))),
        Ask::Discard => host.discard(),
        Ask::Course => return Status { course: host.course(), ..host.status() },
        Ask::Way(from) => return Status { way: Some(host.way(*from)), ..host.status() },
    }
    host.status()
}

#[derive(Clone)]
pub enum Link {
    Here(Arc<Host>),
    /// The socket of the other process.
    There(PathBuf),
}

impl Link {
    /// Nothing when no run is on.
    pub fn ask(&self, ask: &Ask) -> Option<Status> {
        match self {
            Link::Here(host) => Some(answer(host, ask)),
            #[cfg(unix)]
            Link::There(path) => socket::ask(path, ask),
            #[cfg(not(unix))]
            Link::There(_) => None,
        }
    }

    /// A run in this process still answers when nothing more will come.
    pub fn is_closed(&self) -> bool {
        matches!(self, Link::Here(host) if host.is_closed())
    }
}

#[cfg(unix)]
pub mod socket {
    use super::{answer, Ask};
    use crate::{Host, Status};
    use std::{
        io::{self, BufRead as _, BufReader, Write as _},
        os::unix::net::{UnixListener, UnixStream},
        path::{Path, PathBuf},
        sync::Arc,
        time::Duration,
    };

    pub const FILE: &str = "run.sock";

    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    pub fn ask(path: &Path, ask: &Ask) -> Option<Status> {
        let mut stream = UnixStream::connect(path).ok()?;
        stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
        let mut line = serde_json::to_string(ask).ok()?;
        line.push('\n');
        stream.write_all(line.as_bytes()).ok()?;
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).ok()?;
        serde_json::from_str(&answer).ok()
    }

    /// Answers for as long as the process lives. `current` gives the run of the moment.
    pub fn serve(dir: &Path, current: impl Fn() -> Option<Arc<Host>> + Send + 'static) -> io::Result<()> {
        let path = path(dir);
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        std::thread::Builder::new().name("link".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = one(stream, &current);
            }
        })?;
        Ok(())
    }

    fn one(stream: UnixStream, current: &impl Fn() -> Option<Arc<Host>>) -> io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line)?;
        let (Ok(ask), Some(host)) = (serde_json::from_str::<Ask>(&line), current()) else { return Ok(()) };
        let mut text = serde_json::to_vec(&answer(&host, &ask))?;
        text.push(b'\n');
        (&stream).write_all(&text)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use paceborne_core::{Command, Phase};
        use paceborne_session::Plan;

        #[test]
        fn a_screen_in_another_process_steers_the_run() {
            let dir = std::env::temp_dir().join(format!("pb-link-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            assert!(ask(&path(&dir), &Ask::Status).is_none());
            let host = Arc::new(Host::begin(&dir, Plan::default(), 1).unwrap());
            let given = host.clone();
            serve(&dir, move || Some(given.clone())).unwrap();
            let status = ask(&path(&dir), &Ask::Do(Command::Start)).unwrap();
            assert_eq!(status.state.live.phase, Phase::Running);
            let status = ask(&path(&dir), &Ask::Do(Command::Pause)).unwrap();
            assert_eq!(status.state.live.phase, Phase::Paused);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
