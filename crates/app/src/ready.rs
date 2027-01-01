// SPDX-License-Identifier: Apache-2.0
//! Ready routes from the project's releases: the list of them, and one route at a time. Nothing
//! here runs before somebody asks.

use crate::{
    model::App,
    net::{download, KeepError, Trouble, SILENT},
    ways::{courses, Book, Saved},
};
use dioxus::prelude::*;
use paceborne_words::say;
use ring::digest::{Context, SHA256};
use serde::Deserialize;
use std::io::{Read, Write};

const LIST: &str = "routes.toml";

/// More than any list or route needs.
const MOST: u64 = 8 << 20;

/// A route in the list.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Ready {
    pub name: String,
    pub file: String,
    /// Roughly where it is, for people.
    pub area: String,
    pub km: f64,
    /// Metres up.
    pub climb: f64,
    pub size: u64,
    pub sha256: String,
}

impl Ready {
    /// The name tag among the routes of the user. It tells whether the route is here already.
    pub fn id(&self) -> String {
        format!("ready-{}", self.file.trim_end_matches(".gpx"))
    }

    fn is_fine(&self) -> bool {
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
        self.file.ends_with(".gpx") && self.file.chars().all(plain) && self.size <= MOST && self.km.is_finite()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    Network,
    Damaged,
}

#[derive(Clone, PartialEq)]
pub enum List {
    Loading,
    Failed(Fault),
    Here(Vec<Ready>),
}

/// Lives as long as the app, so that a route is kept when its page was left.
#[derive(Clone, Copy, PartialEq)]
pub struct Shown {
    pub list: Signal<List>,
    /// The file that is loading.
    pub now: Signal<Option<String>>,
    /// The file that did not come, and why.
    pub failed: Signal<Option<(String, Fault)>>,
}

pub fn provide() {
    use_context_provider(|| Shown {
        list: Signal::new(List::Loading),
        now: Signal::new(None),
        failed: Signal::new(None),
    });
}

fn url(file: &str) -> String {
    format!("{}/releases/download/routes/{file}", env!("CARGO_PKG_REPOSITORY"))
}

fn read(text: &[u8]) -> Result<Vec<Ready>, Fault> {
    #[derive(Deserialize)]
    struct Routes {
        #[serde(default)]
        route: Vec<Ready>,
    }
    let mut all = toml::from_slice::<Routes>(text).map_err(|_| Fault::Damaged)?.route;
    all.retain(Ready::is_fine);
    Ok(all)
}

/// The route in a file that came, under the name from the list.
fn open(ready: &Ready, bytes: &[u8]) -> Result<Saved, Fault> {
    let course = courses(&ready.file, bytes).and_then(|all| all.into_iter().next()).ok_or(Fault::Damaged)?;
    let mut route = Saved::from_course(course, 0);
    route.id = ready.id();
    route.course.name = ready.name.clone();
    Ok(route)
}

/// Reads a download to its end. It is only right with the size and the sum that were expected.
fn take(from: &mut dyn Read, to: &mut dyn Write, expected: u64, sha256: &str) -> Result<(), KeepError> {
    let (mut sum, mut size, mut buffer) = (Context::new(&SHA256), 0, vec![0; 64 << 10]);
    loop {
        let n = match from.read(&mut buffer) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            other => other?,
        };
        if n == 0 {
            break;
        }
        size += n as u64;
        if size > expected {
            return Err(KeepError::Damaged);
        }
        sum.update(&buffer[..n]);
        to.write_all(&buffer[..n])?;
    }
    let found: String = sum.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if size == expected && found == sha256 {
        Ok(())
    } else {
        Err(KeepError::Damaged)
    }
}

/// A thread of its own: a dead connection can hold it for long, and nobody waits for it then.
async fn apart<T: Send + 'static>(work: impl FnOnce() -> Result<T, Trouble> + Send + 'static) -> Result<T, Fault> {
    let (send, done) = tokio::sync::oneshot::channel();
    let thread = std::thread::Builder::new().name("routes".into()).spawn(move || {
        let _ = send.send(work());
    });
    thread.map_err(|_| Fault::Network)?;
    match tokio::time::timeout(SILENT, done).await {
        Ok(Ok(Ok(what))) => Ok(what),
        Ok(Ok(Err(Trouble::Keep(KeepError::Damaged)))) => Err(Fault::Damaged),
        _ => Err(Fault::Network),
    }
}

/// Asks for the list.
pub fn look(mut shown: Shown) {
    shown.list.set(List::Loading);
    shown.failed.set(None);
    dioxus::core::spawn_forever(async move {
        let text = apart(|| {
            let mut text = vec![];
            download(&url(LIST), |from| Ok(from.take(MOST).read_to_end(&mut text).map(drop)?))?;
            Ok(text)
        });
        let found = text.await.and_then(|text| read(&text));
        shown.list.set(found.map_or_else(List::Failed, List::Here));
    });
}

/// Loads a route and keeps it with the others.
pub fn get(app: App, book: Book, mut shown: Shown, ready: Ready) {
    if shown.now.peek().is_some() {
        return;
    }
    shown.now.set(Some(ready.file.clone()));
    shown.failed.set(None);
    dioxus::core::spawn_forever(async move {
        let wanted = ready.clone();
        let bytes = apart(move || {
            let mut bytes = vec![];
            download(&url(&wanted.file), |from| take(from, &mut bytes, wanted.size, &wanted.sha256))?;
            Ok(bytes)
        });
        let route = bytes.await.and_then(|bytes| open(&ready, &bytes));
        shown.now.set(None);
        match route {
            Ok(route) => {
                if book.keep(route) {
                    app.say(say!("{} is now among your routes.", ready.name));
                }
            }
            Err(fault) => shown.failed.set(Some((ready.file, fault))),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up square in a public park.
    const SQUARE: &[u8] = br#"<gpx version="1.1"><trk><name>Square 1</name><trkseg>
        <trkpt lat="51.5080" lon="-0.1700"><ele>20</ele></trkpt><trkpt lat="51.5090" lon="-0.1700"><ele>26</ele></trkpt>
        <trkpt lat="51.5090" lon="-0.1680"><ele>24</ele></trkpt><trkpt lat="51.5080" lon="-0.1680"><ele>21</ele></trkpt>
        <trkpt lat="51.5080" lon="-0.1700"><ele>20</ele></trkpt></trkseg></trk></gpx>"#;

    fn list(file: &str) -> String {
        format!(
            "[[route]]\nname = \"Park square\"\nfile = \"{file}\"\narea = \"A park\"\nkm = 0.5\nclimb = 6\nsize = {}\nsha256 = \"00\"\nlater = true\n",
            SQUARE.len()
        )
    }

    #[test]
    fn reads_the_list() {
        let all = read(list("park-square.gpx").as_bytes()).unwrap();
        assert_eq!((all.len(), all[0].km, all[0].climb), (1, 0.5, 6.0));
        assert_eq!(all[0].id(), "ready-park-square");
        assert!(url(&all[0].file).ends_with("/releases/download/routes/park-square.gpx"));
        assert_eq!(read(b""), Ok(vec![]));
        assert_eq!(read(b"<html>Not here"), Err(Fault::Damaged));
        for bad in ["../park.gpx", "a/b.gpx", "park.exe", "park.gpx?x"] {
            assert_eq!(read(list(bad).as_bytes()), Ok(vec![]), "{bad}");
        }
    }

    #[test]
    fn a_route_that_came_is_like_any_other() {
        let ready = read(list("park-square.gpx").as_bytes()).unwrap().remove(0);
        let route = open(&ready, SQUARE).unwrap();
        assert_eq!((route.id.as_str(), route.course.name.as_str()), ("ready-park-square", "Park square"));
        assert!((route.course.meters() - 500.0).abs() < 20.0, "{}", route.course.meters());
        assert_eq!((route.up, route.line().len()), (Some(6.0), 5));
        assert_eq!(open(&ready, b"not a route"), Err(Fault::Damaged));
    }

    #[test]
    fn keeps_only_what_is_right() {
        let sum = "7692c3ad3540bb803c020b3aee66cd8887123234ea0c6e7143c0add73ff431ed";
        let keep = |from: &[u8], size| {
            let mut to = vec![];
            take(&mut &from[..], &mut to, size, sum).is_ok_and(|()| to == from)
        };
        assert!(keep(b"one", 3));
        for (bad, size) in [(&b"onx"[..], 3), (b"on", 3), (b"on", 2), (b"one more", 3), (b"one", 4)] {
            assert!(!keep(bad, size), "{bad:?}");
        }
    }

    /// Needs the network: `cargo test -p paceborne-app --lib -- --ignored the_list_of_the`.
    #[test]
    #[ignore = "loads all ready routes"]
    fn the_list_of_the_release_is_right() {
        let mut text = vec![];
        download(&url(LIST), |from| Ok(from.read_to_end(&mut text).map(drop)?)).unwrap();
        for ready in read(&text).unwrap() {
            let mut bytes = vec![];
            download(&url(&ready.file), |from| take(from, &mut bytes, ready.size, &ready.sha256)).unwrap();
            let route = open(&ready, &bytes).unwrap();
            assert!((route.course.meters() / 1000.0 - ready.km).abs() < 0.1, "{}", ready.name);
            assert!((route.up.unwrap_or(0.0) - ready.climb).abs() < 10.0, "{} {:?}", ready.name, route.up);
        }
    }
}
