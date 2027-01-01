// SPDX-License-Identifier: Apache-2.0
//! Fetches recorded voices from the project's releases. Nothing here runs before somebody asks.

use crate::{model::App, run};
use dioxus::prelude::*;
use paceborne_audio::shelf::{KeepError, Offer};
use paceborne_tracker::Host;
use paceborne_words::say;
use std::{
    collections::VecDeque,
    io::Read,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use ureq::tls::{TlsConfig, TlsProvider};

/// The connection counts as lost when nothing has come for so long.
pub const SILENT: Duration = Duration::from_secs(45);

#[derive(Clone, PartialEq)]
pub struct Loading {
    pub name: String,
    pub bytes: u64,
}

/// Lives as long as the app, so that a download goes on while other screens are open.
#[derive(Clone, Copy, PartialEq)]
pub struct Fetching {
    pub now: Signal<Option<Loading>>,
    /// Changes when a pack has come or gone.
    pub turn: Signal<u32>,
    /// Packs that wait for their turn.
    pub queue: Signal<VecDeque<Offer>>,
    stop: Signal<Arc<AtomicBool>>,
}

pub fn provide() {
    use_context_provider(|| Fetching {
        now: Signal::new(None),
        turn: Signal::new(0),
        queue: Signal::new(VecDeque::new()),
        stop: Signal::new(Arc::default()),
    });
}

// The provider that also builds for phones with nothing but a C compiler.
#[allow(deprecated)]
fn agent() -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .user_agent("paceborne")
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .new_agent()
}

#[derive(Debug)]
pub enum Trouble {
    /// No connection, or it broke.
    Network,
    Keep(KeepError),
}

/// Asks for a file and hands on what comes.
pub fn fetch(url: &str, keep: impl FnOnce(&mut dyn Read) -> Result<(), KeepError>) -> Result<(), Trouble> {
    /// Tells a broken connection from a full disk.
    struct Watched<R>(R, bool);
    impl<R: Read> Read for Watched<R> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(buffer).inspect_err(|e| self.1 |= e.kind() != std::io::ErrorKind::Interrupted)
        }
    }
    let answer = agent().get(url).call().map_err(|_| Trouble::Network)?;
    let mut from = Watched(answer.into_body().into_reader(), false);
    keep(&mut from).map_err(|e| if from.1 { Trouble::Network } else { Trouble::Keep(e) })
}

fn load(offer: &Offer, data: &Path, told: &mut dyn FnMut(u64) -> bool) -> Result<(), Trouble> {
    fetch(&offer.url(), |from| offer.keep(data, from, told))
}

/// A run may be reading the packs, and on a phone it does so in a process of its own.
pub fn is_in_use(app: App) -> bool {
    run::is_on(&app.live.read()) || Host::is_waiting(&app.dir())
}

const IN_USE: &str = "A run is not finished yet. Do this after it.";

pub fn remove(app: App, mut fetching: Fetching, offer: &Offer) {
    if is_in_use(app) {
        return app.warn(IN_USE);
    }
    match offer.remove(&app.dir()) {
        Ok(()) => app.say("Removed."),
        Err(_) => app.warn("The voices could not be removed."),
    }
    fetching.turn += 1;
}

pub fn stop(mut fetching: Fetching) {
    fetching.stop.peek().store(true, Ordering::Relaxed);
    fetching.queue.write().clear();
    fetching.now.set(None);
}

/// One after the other, until the last, a stop or a fault.
pub fn get_all(app: App, mut fetching: Fetching, offers: Vec<Offer>) {
    let mut queue = VecDeque::from(offers);
    let Some(first) = queue.pop_front() else { return };
    fetching.queue.set(queue);
    get(app, fetching, first);
}

pub fn get(app: App, mut fetching: Fetching, offer: Offer) {
    if fetching.now.peek().is_some() {
        return app.warn("One download is running. Wait for it, or stop it first.");
    }
    if is_in_use(app) {
        fetching.queue.write().clear();
        return app.warn(IN_USE);
    }
    let stop = Arc::new(AtomicBool::new(false));
    fetching.stop.set(stop.clone());
    fetching.now.set(Some(Loading { name: offer.name.clone(), bytes: 0 }));
    let (data, what) = (app.dir(), offer.what.clone());
    let (come, halt) = (Arc::new(AtomicU64::new(0)), stop.clone());
    let (send, mut done) = tokio::sync::oneshot::channel();
    let counter = come.clone();
    // A thread of its own: a dead connection can hold it for long, and nobody waits for it then.
    let thread = std::thread::Builder::new().name("voices".into()).spawn(move || {
        let mut told = |n| {
            counter.store(n, Ordering::Relaxed);
            !halt.load(Ordering::Relaxed)
        };
        let _ = send.send(load(&offer, &data, &mut told));
    });
    if thread.is_err() {
        fetching.now.set(None);
        return app.warn("The download could not start.");
    }
    // It belongs to the app and not to the screen that asked for it.
    dioxus::core::spawn_forever(async move {
        let (mut last, mut since) = (0, Instant::now());
        let result = loop {
            tokio::select! {
                result = &mut done => break result.unwrap_or(Err(Trouble::Network)),
                () = tokio::time::sleep(Duration::from_millis(300)) => {}
            }
            if stop.load(Ordering::Relaxed) {
                return app.say("Stopped.");
            }
            let n = come.load(Ordering::Relaxed);
            if n != last {
                (last, since) = (n, Instant::now());
                if let Some(now) = fetching.now.write().as_mut() {
                    now.bytes = n;
                }
            } else if since.elapsed() > SILENT {
                stop.store(true, Ordering::Relaxed);
                break Err(Trouble::Network);
            }
        };
        if !matches!(result, Err(Trouble::Keep(KeepError::Stopped))) {
            fetching.now.set(None);
        }
        fetching.turn += 1;
        if result.is_err() {
            fetching.queue.write().clear();
        }
        let next = fetching.queue.write().pop_front();
        match result {
            Ok(()) if next.is_some() => {
                if let Some(next) = next {
                    get(app, fetching, next);
                }
            }
            Ok(()) => app.say(say!("{what} is on this device.")),
            Err(Trouble::Keep(KeepError::Stopped)) => app.say("Stopped."),
            Err(Trouble::Network) => app.warn("The voices could not be loaded. Try again later."),
            Err(Trouble::Keep(KeepError::Damaged)) => app.warn("The download was damaged. Try it again."),
            Err(Trouble::Keep(KeepError::Io(_))) => app.warn("The voices could not be saved. Is the storage full?"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_audio::shelf::{self, State};

    /// Needs the network: `cargo test -p paceborne-app --lib -- --ignored the_releases`.
    #[test]
    #[ignore = "loads all voices"]
    fn the_releases_have_every_pack() {
        let data = std::env::temp_dir().join(format!("paceborne-voices-{}", std::process::id()));
        let all = shelf::all();
        assert!(!all.is_empty());
        for offer in &all {
            assert!(matches!(load(offer, &data, &mut |n| n < 100_000), Err(Trouble::Keep(KeepError::Stopped))));
            assert_eq!(offer.state(&data), State::Missing);
            load(offer, &data, &mut |_| true).unwrap();
            assert_eq!(offer.state(&data), State::Here);
            let pack = paceborne_audio::Pack::open(&data.join("voices").join(&offer.name)).unwrap();
            assert!(!pack.is_empty());
        }
        for offer in &all {
            offer.remove(&data).unwrap();
        }
        assert_eq!(std::fs::read_dir(data.join("voices")).unwrap().count(), 0);
        std::fs::remove_dir_all(&data).unwrap();

        let gone = Offer { name: "voices-none.pack".into(), ..all[0].clone() };
        assert!(matches!(load(&gone, &data, &mut |_| true), Err(Trouble::Network)));
    }
}
