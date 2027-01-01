// SPDX-License-Identifier: Apache-2.0
//! Sends the position to the server of the friends while somebody shows it. This runs beside the
//! recording, so it goes on with the screen off. Without the file that `set` writes nothing is sent,
//! and without the one of `allow` a watch cannot begin it.

use crate::{model::App, net};
use paceborne_core::Point;
use paceborne_route::privacy::{cut_live, Zone};
use paceborne_social::{outgoing::spots, Call, EndLive, Live, Refused, SendLive, Spot, StartLive, Why};
use paceborne_store::Store;
use paceborne_tracker::{link::now_ms, Host};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    path::Path,
    sync::{Arc, Weak},
    time::Duration,
};

/// Places that nobody is to find out, in the store.
pub const HIDDEN: &str = "hidden-places";

const FILE: &str = "live.json";
const WATCH: &str = "live-watch.json";
const EVERY: Duration = Duration::from_secs(20);
/// How often the watch is asked for a wish.
const LOOK: Duration = Duration::from_secs(2);
/// In one go. The rest follows with the next.
const MOST: usize = 1000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sending {
    pub address: String,
    pub pass: String,
    /// The key of the live position.
    pub live: String,
    pub from_ms: i64,
    pub until_ms: i64,
    /// Ends when the recording does.
    #[serde(default)]
    pub with_activity: bool,
}

/// What a button on the watch begins.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Allowed {
    pub address: String,
    pub pass: String,
    pub hours: u8,
    pub followers: bool,
}

fn read<T: DeserializeOwned>(dir: &Path, name: &str) -> Option<T> {
    serde_json::from_slice(&std::fs::read(dir.join(name)).ok()?).ok()
}

fn write<T: Serialize>(dir: &Path, name: &str, what: Option<&T>) -> std::io::Result<()> {
    let path = dir.join(name);
    match what {
        Some(s) => std::fs::write(path, serde_json::to_vec(s)?),
        None if path.exists() => std::fs::remove_file(path),
        None => Ok(()),
    }
}

fn keep<T: Serialize>(app: App, name: &str, what: Option<T>) -> bool {
    let done = write(&app.dir(), name, what.as_ref()).is_ok();
    if !done {
        app.warn("This could not be saved. Is the storage full?");
    }
    done
}

pub fn set(app: App, sending: Option<Sending>) {
    keep(app, FILE, sending);
}

pub fn current(app: App) -> Option<Sending> {
    read(&app.dir(), FILE)
}

/// The watch may begin it, or may no longer.
pub fn allow(app: App, allowed: Option<Allowed>) -> bool {
    keep(app, WATCH, allowed)
}

pub fn allowed(app: App) -> Option<Allowed> {
    read(&app.dir(), WATCH)
}

/// What others get of a recording. Nothing of the heart, and nothing of the private places.
fn seen(points: &[Point], zones: &[Zone], start_ms: i64, from_ms: i64) -> Vec<Spot> {
    let late = (start_ms - from_ms) as f64 / 1000.0;
    let mut out = spots(&cut_live(points, zones), true);
    for s in &mut out {
        s.t = ((f64::from(s.t) + late) * 10.0).round() as f32 / 10.0;
    }
    // What was before belongs to nobody.
    out.retain(|s| s.t >= 0.0);
    out
}

fn post<C: Call>(address: &str, pass: &str, question: &C) -> Result<String, Option<Why>> {
    let ask = net::Ask {
        url: format!("{address}/api/{}", C::PATH),
        headers: vec![
            ("Content-Type".into(), "application/json".into()),
            ("Authorization".into(), format!("Bearer {pass}")),
        ],
        body: Some(serde_json::to_string(question).map_err(|_| None)?),
        seconds: 15,
        ..net::Ask::default()
    };
    match net::wait(&ask) {
        Ok((200, text)) => Ok(text),
        Ok((_, text)) => Err(serde_json::from_str::<Refused>(&text).ok().map(|r| r.why)),
        Err(_) => Err(None),
    }
}

/// Goes along with a recording until it ends.
pub fn serve(dir: &Path, host: &Arc<Host>) {
    let (dir, host) = (dir.to_path_buf(), Arc::downgrade(host));
    // Without this thread the recording still goes on.
    let _ = std::thread::Builder::new().name("live".into()).spawn(move || follow(&dir, &host));
}

/// The watch asked for it. What it is told is what came of it.
fn wished(dir: &Path, to: &Allowed, on: bool) -> &'static str {
    let sending: Option<Sending> = read(dir, FILE);
    if !on {
        // First here, so that nothing more goes out even when the server cannot be reached.
        if write::<Sending>(dir, FILE, None).is_err() {
            return "Look at your phone";
        }
        if let Some(s) = sending {
            let _ = post(&s.address, &s.pass, &EndLive { token: s.live });
        }
        return "Nobody sees your place";
    }
    let ask = StartLive { title: String::new(), hours: to.hours, followers: to.followers };
    let live = match post(&to.address, &to.pass, &ask) {
        Ok(text) => serde_json::from_str::<Live>(&text).ok(),
        Err(None) => return "No connection",
        Err(Some(_)) => None,
    };
    let Some(live) = live else { return "Look at your phone" };
    let sending = Sending {
        address: to.address.clone(),
        pass: to.pass.clone(),
        live: live.token,
        from_ms: now_ms(),
        until_ms: live.until_ms,
        with_activity: false,
    };
    match write(dir, FILE, Some(&sending)) {
        Ok(()) if to.followers => "Your followers see your place",
        Ok(()) => "Who has the link sees your place",
        Err(_) => "Look at your phone",
    }
}

fn follow(dir: &Path, host: &Weak<Host>) {
    let mut last = (String::new(), -1.0f32);
    let mut waited = Duration::ZERO;
    loop {
        std::thread::sleep(LOOK);
        waited += LOOK;
        // The app keeps a finished recording until the next one begins.
        let Some(host) = host.upgrade().filter(|host| !host.is_over()) else {
            if let Some(to) = read::<Sending>(dir, FILE).filter(|to| to.with_activity) {
                let _ = std::fs::remove_file(dir.join(FILE));
                let _ = post(&to.address, &to.pass, &EndLive { token: to.live.clone() });
            }
            return;
        };
        let watch: Option<Allowed> = read(dir, WATCH);
        if let Some(on) = host.show_place(watch.as_ref().map(|_| dir.join(FILE).exists())) {
            if let Some(to) = &watch {
                host.tell_watch(wished(dir, to, on));
                waited = EVERY;
            }
        }
        if waited < EVERY {
            continue;
        }
        waited = Duration::ZERO;
        let Some(to) = read::<Sending>(dir, FILE) else { continue };
        if now_ms() > to.until_ms {
            let _ = std::fs::remove_file(dir.join(FILE));
            continue;
        }
        if last.0 != to.live {
            last = (to.live.clone(), -1.0);
        }
        // When the private places cannot be read, nothing goes out.
        let Ok(zones) = Store::open(dir).and_then(|s| s.get::<Vec<Zone>>(HIDDEN)) else { continue };
        let recording = host.recording();
        drop(host);
        let mut new = seen(&recording.points, &zones, recording.activity.start_ms, to.from_ms);
        new.retain(|s| s.t > last.1);
        new.truncate(MOST);
        let until = new.last().map(|s| s.t);
        // Stopped in the meantime.
        if read(dir, FILE).as_ref() != Some(&to) {
            continue;
        }
        // Without a new place it is still a sign of life.
        match post(&to.address, &to.pass, &SendLive { token: to.live.clone(), spots: new }) {
            Ok(_) => last.1 = until.unwrap_or(last.1),
            Err(Some(Why::NotFound | Why::SignIn)) => {
                let _ = std::fs::remove_file(dir.join(FILE));
            }
            Err(_) => {}
        }
    }
}

/// Ends it on the server too, before somebody signs out there.
pub async fn end(app: App) {
    allow(app, None);
    let Some(to) = read::<Sending>(&app.dir(), FILE) else { return };
    set(app, None);
    let (send, done) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = post(&to.address, &to.pass, &EndLive { token: to.live.clone() });
        let _ = send.send(());
    });
    let _ = done.await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::geo::Pos;

    #[test]
    fn sends_nothing_of_hidden_places_or_of_before() {
        let home = Pos { lat: 1.0, lon: 2.0 };
        let points: Vec<Point> = (0..1000)
            .map(|i| Point {
                t: i * 1000,
                pos: Some(home.moved(90.0, f64::from(i) * 3.0)),
                dist: f64::from(i) * 3.0,
                heart: Some(150),
                ..Point::default()
            })
            .collect();
        let zones = [Zone::new(home, 300.0)];
        let out = seen(&points, &zones, 10_000, 10_000);
        assert!(out.iter().all(|s| home.distance(Pos { lat: s.lat, lon: s.lon }) > 299.0 && s.heart.is_none()));
        // The distance does not tell how far away the hidden place is, the time is the real one.
        assert_eq!(out[0].d, 0.0);
        assert!(out[0].t > 90.0);
        // Showing it began 10 minutes after the recording.
        let out = seen(&points, &[], 0, 600_000);
        assert!(out[0].t >= 0.0 && out[0].t < 4.0);
        assert!(out[0].d >= 1790.0);
    }
}
