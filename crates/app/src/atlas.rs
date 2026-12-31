// SPDX-License-Identifier: Apache-2.0
//! The maps of the app: opened when one is first shown, and their tiles handed to the web view.

use crate::{model::App, town};
use dioxus::prelude::*;
use paceborne_core::geo::Pos;
use paceborne_map::{
    cache::Cache,
    draw::Look,
    fly::{Flight, Ground, Slant},
    net::Http,
    style::Theme as Tint,
    Maps, Settings,
};
use paceborne_store::profile::Theme;
use std::{
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, OnceLock, PoisonError},
};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use dioxus::desktop as shell;
#[cfg(any(target_os = "android", target_os = "ios"))]
use dioxus::mobile as shell;

/// Opens the maps on the first call, on whatever thread that is.
pub struct Shelf {
    dir: PathBuf,
    sample: bool,
    first: Settings,
    maps: OnceLock<(Arc<Maps>, bool)>,
    /// The streets that the last route was planned on.
    pub land: crate::ways::LandShelf,
    /// The ground of the flight that is open, with its number.
    flight: Mutex<Option<Arc<Air>>>,
}

type Air = (u64, Ground, Scene);

/// What is seen over the ground.
pub enum Scene {
    Flight(Flight),
    /// A place to turn around, with dots.
    Place {
        middle: Pos,
        marks: Vec<Pos>,
    },
}

impl Shelf {
    fn open(&self) -> &(Arc<Maps>, bool) {
        self.maps.get_or_init(|| {
            let own = |keep| {
                let cache = if keep { Cache::open(&self.dir, self.first.limit) } else { Cache::in_memory(64 << 20) };
                let fetch: Arc<dyn paceborne_map::net::Fetch> =
                    if self.sample { Arc::new(town::Island) } else { Arc::new(Http::default()) };
                cache.map(|c| Arc::new(Maps::with(c, self.first.clone(), fetch)))
            };
            // Without room on the disk the map still works, it only forgets.
            match own(!self.sample) {
                Ok(maps) => (maps, true),
                Err(_) => (own(false).expect("memory for a map"), false),
            }
        })
    }

    pub fn maps(&self) -> Arc<Maps> {
        self.open().0.clone()
    }

    /// Keeps the ground of a flight, or lets it go.
    pub fn fly(&self, air: Option<Air>) {
        *self.flight.lock().unwrap_or_else(PoisonError::into_inner) = air.map(Arc::new);
    }

    /// The picture for a path like "map/fly/3/360/640/0.25", or for a place one like
    /// "map/fly/3/360/640/90/30/2500" with the degrees around, those down and the metres away.
    fn aloft(&self, path: &str) -> Option<Vec<u8>> {
        let mut parts = path.split_once("/fly/")?.1.split('/');
        let number: u64 = parts.next()?.parse().ok()?;
        let (wide, high) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        let look: Vec<f64> = parts.map(|p| p.parse().ok()).collect::<Option<_>>()?;
        let air = self.flight.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let air = air.filter(|a| a.0 == number)?;
        let picture = match (&air.2, &look[..]) {
            (Scene::Flight(flight), [part]) => air.1.frame(flight, *part, wide, high),
            (Scene::Place { middle, marks }, &[heading, down, back]) => {
                air.1.view(&Slant { middle: *middle, heading, down, back }, marks, wide, high)
            }
            _ => return None,
        };
        Some(picture.bmp())
    }

    /// False when nothing can be kept on the disk.
    pub fn keeps(&self) -> bool {
        self.open().1
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Atlas {
    app: App,
    shelf: CopyValue<Arc<Shelf>>,
    pub settings: Signal<Settings>,
    /// The look of the system, for those who follow it.
    dark: Signal<bool>,
    /// Counts up when tiles that were missing should be tried again.
    pub turn: Signal<u32>,
    pub book: crate::ways::Book,
    pub segments: crate::segments::Shelf,
    /// The area that is being saved now.
    pub loading: Signal<Option<crate::screens::offline::Loading>>,
}

const KEY: &str = "maps";

impl Atlas {
    fn create(app: App) -> Atlas {
        let sample = *app.sample.peek();
        let first = if sample { town::settings() } else { app.store().borrow().get(KEY).unwrap_or_default() };
        let shelf = Shelf {
            dir: app.dir().join("maps"),
            sample,
            first: first.clone(),
            maps: OnceLock::new(),
            land: Mutex::default(),
            flight: Mutex::default(),
        };
        Atlas {
            app,
            shelf: CopyValue::new(Arc::new(shelf)),
            settings: Signal::new(first),
            dark: Signal::new(false),
            turn: Signal::new(0),
            book: crate::ways::Book::create(app),
            segments: crate::segments::Shelf::create(app),
            loading: Signal::new(None),
        }
    }

    pub fn shelf(self) -> Arc<Shelf> {
        self.shelf.peek().clone()
    }

    pub fn online(self) -> bool {
        self.settings.read().online
    }

    /// Changes the settings and keeps them.
    pub fn set(mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings.write());
        let now = self.settings.peek().clone();
        let sample = *self.app.sample.peek();
        let kept = sample || self.app.store().borrow().put(KEY, &now).is_ok();
        if !kept || self.shelf().maps().change(now).is_err() {
            self.app.warn("The change could not be saved. Is the storage full?");
        }
        self.again();
    }

    pub fn again(mut self) {
        self.shelf().maps().try_now();
        *self.turn.write() += 1;
    }

    pub fn tint(self) -> Tint {
        let dark = match self.app.profile.read().theme {
            Theme::Light => false,
            Theme::Dark => true,
            Theme::System => *self.dark.read(),
        };
        if dark {
            Tint::Dark
        } else {
            Tint::Light
        }
    }

    pub fn look(self) -> Look {
        Look { theme: self.tint(), kind: self.settings.read().kind, ..Look::default() }
    }
}

type Job = (String, shell::wry::RequestAsyncResponder);

/// The tiles that the web view waits for. The newest come first, because they are on the screen.
struct Desk {
    jobs: Mutex<Vec<Job>>,
    bell: Condvar,
}

const HANDS: usize = 6;
/// Older ones have long been moved off the screen.
const WAITING: usize = 160;

impl Desk {
    fn work(&self, shelf: &Shelf) {
        loop {
            let mut jobs = self.jobs.lock().unwrap_or_else(PoisonError::into_inner);
            let (path, responder) = loop {
                match jobs.pop() {
                    Some(job) => break job,
                    None => jobs = self.bell.wait(jobs).unwrap_or_else(PoisonError::into_inner),
                }
            };
            drop(jobs);
            if path.contains("/fly/") {
                match shelf.aloft(&path) {
                    Some(body) => answer(responder, 200, "image/bmp", body, false),
                    None => answer(responder, 404, "image/bmp", Vec::new(), false),
                }
                continue;
            }
            match shelf.maps().serve(&path) {
                Some(d) => answer(responder, 200, d.kind(), d.png.to_vec(), d.missing.is_none()),
                None => answer(responder, 404, "image/png", Vec::new(), false),
            }
        }
    }

    fn take(&self, job: Job) {
        let mut jobs = self.jobs.lock().unwrap_or_else(PoisonError::into_inner);
        jobs.push(job);
        let old = (jobs.len() > WAITING).then(|| jobs.remove(0));
        drop(jobs);
        self.bell.notify_one();
        if let Some((_, responder)) = old {
            answer(responder, 503, "image/png", Vec::new(), false);
        }
    }
}

fn answer(responder: shell::wry::RequestAsyncResponder, status: u16, kind: &str, body: Vec<u8>, keep: bool) {
    let response = shell::wry::http::Response::builder()
        .status(status)
        .header("Content-Type", kind)
        .header("Cache-Control", if keep { "max-age=86400" } else { "no-store" })
        .body(body);
    if let Ok(response) = response {
        responder.respond(response);
    }
}

/// Gives the maps to all screens. Belongs in the first component, once.
pub fn use_atlas(app: App) -> Atlas {
    let atlas = use_context_provider(|| Atlas::create(app));
    let desk = use_hook(|| {
        let desk = Arc::new(Desk { jobs: Mutex::default(), bell: Condvar::new() });
        for i in 0..HANDS {
            let (desk, shelf) = (desk.clone(), atlas.shelf());
            let _ = std::thread::Builder::new().name(format!("map-{i}")).spawn(move || desk.work(&shelf));
        }
        desk
    });
    let (other, photos) = (desk.clone(), desk.clone());
    shell::use_asset_handler("map", move |ask, responder| desk.take((ask.uri().path().into(), responder)));
    shell::use_asset_handler("heat", move |ask, responder| other.take((ask.uri().path().into(), responder)));
    shell::use_asset_handler("photo", move |ask, responder| photos.take((ask.uri().path().into(), responder)));
    // Times on segments are ready before the next start.
    use_effect(move || {
        let has_some = !app.activities.read().is_empty() && !atlas.segments.all.peek().is_empty();
        if has_some {
            spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                atlas.segments.refresh();
            });
        }
    });
    use_future(move || async move {
        let mut dark = atlas.dark;
        let mut look = document::eval(
            "const q = matchMedia('(prefers-color-scheme: dark)');
             dioxus.send(q.matches);
             q.addEventListener('change', e => dioxus.send(e.matches));
             await new Promise(() => {});",
        );
        while let Ok(now) = look.recv::<bool>().await {
            if *dark.peek() != now {
                dark.set(now);
            }
        }
    });
    atlas
}
