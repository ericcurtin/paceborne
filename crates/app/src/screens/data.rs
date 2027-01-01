// SPDX-License-Identifier: Apache-2.0
//! Your data: files of other programs come in, everything goes out, and backups.

use crate::{
    atlas::Atlas,
    model::{day_name, midnight, today, App, Screen},
    screens::{
        daily::{data::day_inside, Daily},
        training::Training,
    },
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Row, Segments, Sheet, Switch},
    },
};
use chrono::{Datelike as _, Days, NaiveDate};
use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use paceborne_core::units::counted;
use paceborne_files::{
    backup, give,
    take::{take, Report},
    Error,
};
use paceborne_health::Kind;
use paceborne_report::web;
use paceborne_store::{Part, Span, Store, Take};
use paceborne_tracker::link::now_ms;
use paceborne_words::{rsx, say};
use serde_json::json;
use std::{
    fs::File,
    io::{BufReader, BufWriter},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tokio::sync::mpsc::unbounded_channel;

/// The name of what a backup file is.
const BACKUP: &str = "application/octet-stream";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Doing {
    #[default]
    Nothing,
    /// What is done, and how far it is from 0 to 1 where that is known.
    Busy(String, Option<f64>),
    Taken(Box<Report>),
    /// A file is written and waits for its place.
    Ready {
        name: String,
        media: &'static str,
        text: String,
    },
    Done(String),
    Failed(String),
}

/// Lives as long as the app: leaving the page does not stop the work.
#[derive(Clone, Copy, PartialEq)]
pub struct Data {
    app: App,
    doing: Signal<Doing>,
    stop: Signal<Arc<AtomicBool>>,
    /// A backup that waits for its password.
    locked: Signal<Option<PathBuf>>,
    /// The files were asked for as routes, not as activities.
    routes: Signal<bool>,
    atlas: Atlas,
    pub daily: Daily,
    training: Training,
    turn: crate::app::Turn,
}

enum News {
    Step(Doing),
    End(Doing),
}

pub type Tell<'a> = &'a dyn Fn(Doing) -> bool;

pub fn provide(app: App, atlas: Atlas) -> Data {
    let (daily, training, turn) = (use_context::<Daily>(), use_context::<Training>(), use_context());
    use_context_provider(|| Data {
        app,
        doing: Signal::new(Doing::Nothing),
        stop: Signal::new(Arc::default()),
        locked: Signal::new(None),
        routes: Signal::new(false),
        atlas,
        daily,
        training,
        turn,
    })
}

fn plain(e: Error) -> Doing {
    Doing::Failed(match e {
        Error::Stopped => "Stopped. What was already brought in stays.".into(),
        Error::Locked => "The password is not right, or the file is damaged. Nothing was changed.".into(),
        Error::NotABackup => "This is not a backup of Paceborne.".into(),
        Error::Store(paceborne_store::StoreError::Newer) => {
            "This backup comes from a newer version. Update Paceborne first.".into()
        }
        other => say!("It did not work: {other}."),
    })
}

/// Minutes east of Greenwich at a time, where this device is.
pub fn zone(ms: i64) -> i32 {
    use chrono::TimeZone as _;
    let at = chrono::Local.timestamp_millis_opt(ms).earliest();
    at.map_or(0, |t| t.offset().local_minus_utc() / 60)
}

/// The name without the number that Android puts before it.
fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match name.split_once('-') {
        Some((n, rest)) if system::IS_ANDROID && n.parse::<u32>().is_ok() => rest.into(),
        _ => name.into(),
    }
}

impl Data {
    pub fn is_busy(self) -> bool {
        matches!(*self.doing.read(), Doing::Busy(..))
    }

    /// Does the work on a thread with its own connection to the data.
    pub fn run(mut self, title: &str, work: impl FnOnce(&mut Store, Tell) -> Result<Doing, Error> + Send + 'static) {
        if matches!(*self.doing.peek(), Doing::Busy(..)) {
            return;
        }
        if *self.app.sample.peek() {
            // The made-up person lives in memory only.
            let store = self.app.store();
            let end = work(&mut store.borrow_mut(), &|_| true).unwrap_or_else(plain);
            return self.end(end);
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.stop.set(stop.clone());
        self.doing.set(Doing::Busy(title.into(), None));
        let (sender, mut news) = unbounded_channel();
        let dir = self.app.dir();
        std::thread::spawn(move || {
            let tell = |step: Doing| {
                let _ = sender.send(News::Step(step));
                !stop.load(Ordering::Relaxed)
            };
            let end = Store::open(&dir).map_err(Error::from).and_then(|mut store| work(&mut store, &tell));
            let _ = sender.send(News::End(end.unwrap_or_else(plain)));
        });
        spawn_forever(async move {
            while let Some(one) = news.recv().await {
                match one {
                    News::Step(step) => self.doing.set(step),
                    News::End(end) => self.end(end),
                }
            }
            // A thread that broke off sends no end.
            if matches!(*self.doing.peek(), Doing::Busy(..)) {
                self.doing.set(Doing::Failed("It broke off. What was already brought in stays.".into()));
            }
        });
    }

    /// The same without following it, for work that nobody waits for.
    pub fn is_working(self) -> bool {
        matches!(*self.doing.peek(), Doing::Busy(..))
    }

    /// The screens read everything again.
    pub fn fresh(self) {
        self.app.reload();
        self.daily.reload();
        self.training.reload();
        self.atlas.book.reload();
        self.atlas.segments.reload();
    }

    /// Something was read apart from this page.
    pub fn came_in(self, report: &Report) {
        self.fresh();
        self.atlas.book.add(&report.courses);
    }

    fn end(mut self, end: Doing) {
        self.fresh();
        if let Doing::Taken(report) = &end {
            self.atlas.book.add(&report.courses);
        }
        self.doing.set(end);
    }

    /// Asks for files that are to become routes.
    pub fn pick_routes(mut self) {
        self.routes.set(true);
        system::act("pick");
    }

    /// Whether the files that came are for the routes. The next ones are not.
    pub fn takes_routes(mut self) -> bool {
        self.routes.replace(false)
    }

    /// Files that were chosen here or opened with Paceborne.
    pub fn files(mut self, files: Vec<Option<String>>) {
        let all = files.len();
        let files: Vec<PathBuf> = files.into_iter().flatten().map(PathBuf::from).collect();
        if all == 0 {
            return;
        }
        if files.len() < all && files.is_empty() {
            return self.app.warn("The file could not be opened. Is it still there?");
        }
        if let [one] = files.as_slice() {
            if backup::is_one(one) {
                return self.locked.set(Some(one.clone()));
            }
        }
        self.run("Reading", move |store, tell| {
            let mut sum = Report::default();
            let of = files.len();
            for (i, path) in files.iter().enumerate() {
                let name = name_of(path);
                let progress = |r: &Report| {
                    let part = if r.of > 0 { r.done as f64 / r.of as f64 } else { 0.0 };
                    let known = (of > 1 || r.of > 0).then_some((i as f64 + part) / of as f64);
                    let found = sum.activities + r.activities;
                    let text = match (found, r.readings) {
                        (0, 0) => say!("Reading {name}"),
                        (n, 0) => say!("Reading {name}: {}", counted(n, "activity", "activities")),
                        (n, v) => say!("Reading {name}: {}, {v} values", counted(n, "activity", "activities")),
                    };
                    tell(Doing::Busy(text, known))
                };
                let mut progress = progress;
                progress(&Report::default());
                let got = File::open(path)
                    .map_err(Error::from)
                    .and_then(|f| take(store, &name, BufReader::new(f), &zone, &mut progress));
                if system::IS_ANDROID {
                    // It is a copy.
                    let _ = std::fs::remove_file(path);
                }
                match got {
                    Ok(r) => sum.add(r),
                    Err(e @ (Error::Stopped | Error::Store(_))) => return Err(e),
                    Err(e) => sum.problems.push(format!("{name}: {e}")),
                }
            }
            Ok(Doing::Taken(Box::new(sum)))
        });
    }

    /// The system has put a file where the user wants it, or could not.
    pub fn saved(self, saved: bool) {
        if saved {
            self.app.say("Saved.");
        } else {
            self.app.warn("The file could not be saved there. Is there enough room?");
        }
    }

    /// Nothing of an export stays behind in the folder of the app.
    fn close(mut self) {
        if let Doing::Ready { name, .. } = &*self.doing.peek() {
            let _ = std::fs::remove_file(system::share_dir().join(name));
        }
        self.doing.set(Doing::Nothing);
    }

    fn give_all(self, cycle: bool) {
        self.run("Writing", move |store, tell| {
            let name = format!("paceborne-{}.zip", chrono::Local::now().format("%Y-%m-%d"));
            let to = system::share_dir().join(&name);
            let file = BufWriter::new(File::create(&to)?);
            let written = give::everything(store, file, if cycle { &[] } else { &["cycle"] }, &mut |i, of| {
                tell(Doing::Busy(say!("Writing activity {} of {of}", i + 1), Some(i as f64 / of.max(1) as f64)))
            });
            if written.is_err() {
                let _ = std::fs::remove_file(&to);
            }
            written?;
            Ok(Doing::Ready {
                name,
                media: "application/zip",
                text: "Everything is in one archive. It is not encrypted: whoever has it can read it.".into(),
            })
        });
    }

    /// All of it as one page for a web browser. The text is made here and goes nowhere.
    fn as_page(self, from: Option<NaiveDate>, ways: bool, values: bool) {
        let zones = if ways { crate::screens::private::to_leave_out(self.app, true) } else { Some(Vec::new()) };
        let Some(zones) = zones else { return };
        // The warmth of the body shows the cycle, which is not on the page.
        let shows = |k: &Kind| !matches!(k, Kind::SkinTemperature | Kind::BodyTemperature);
        let kinds: Vec<Kind> = Kind::ALL.iter().copied().filter(shows).collect();
        let settings = self.daily.settings.peek().clone();
        let origins = self.app.profile.peek().origins.clone();
        let (person, units) = {
            let p = self.app.profile.peek();
            (p.name.clone(), p.units)
        };
        let (made, sample) = (today(), *self.app.sample.peek());
        self.run("Writing", move |store, tell| {
            let day = |a: &paceborne_core::track::Activity| {
                let ms = a.start_ms + i64::from(a.offset_min) * 60_000;
                chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().date_naive()
            };
            let all: Vec<_> =
                store.activities()?.into_iter().filter(|a| from.is_none_or(|from| day(a) >= from)).collect();
            let of = all.len();
            let mut outings = Vec::with_capacity(of);
            for (i, activity) in all.into_iter().enumerate() {
                if i % 20 == 0 && !tell(Doing::Busy(say!("Reading activity {} of {of}", i + 1), Some(i as f64 / of as f64))) {
                    return Err(Error::Stopped);
                }
                let mut way = Vec::new();
                if ways {
                    let points = paceborne_route::privacy::cut(&store.points(&activity.id)?, &zones);
                    way = web::fewer(&points.iter().filter_map(|p| p.pos).collect::<Vec<_>>());
                }
                outings.push(web::Outing { activity, way });
            }
            let (histories, nights) = if values {
                crate::screens::daily::past::whole(store, &origins, &settings, (from, crate::model::today()), &kinds)
            } else {
                Default::default()
            };
            let oldest = outings.iter().map(|o| day(&o.activity));
            let oldest = oldest.chain(histories.iter().filter_map(|h| h.days.keys().next().copied())).min();
            let input = paceborne_report::Input {
                from: from.max(oldest).unwrap_or(made),
                to: made,
                made,
                person: &person,
                histories: &histories,
                nights: &nights,
                entries: &[],
                medicines: &[],
                records: &[],
                sample,
            };
            let name = format!("paceborne-{made}.html");
            std::fs::write(system::share_dir().join(&name), web::page(&input, &outings, units, values))?;
            Ok(Doing::Ready {
                name,
                media: "text/html",
                text: "The page is made. It is one file that any browser opens, and that you can put on a server of your own. Whoever has it can read it.".into(),
            })
        });
    }

    fn back_up(self, password: String) {
        let work = self.app.dir();
        self.run("Encrypting", move |store, _| {
            let name = format!("paceborne-{}.{}", chrono::Local::now().format("%Y-%m-%d"), backup::ENDING);
            backup::save(store, &work, &system::share_dir().join(&name), &password)?;
            store.put("backed-up", &now_ms())?;
            Ok(Doing::Ready { name, media: BACKUP, text: "The backup is encrypted. Without the password nobody can open it, and nobody can help if it is lost.".into() })
        });
    }

    fn restore(mut self, file: PathBuf, password: String, how: Take) {
        self.locked.set(None);
        let work = self.app.dir();
        self.run("Opening the backup", move |store, _| {
            backup::restore(store, &work, &file, &password, how)?;
            Ok(Doing::Done(match how {
                Take::Replace => "Everything is as it was in the backup.".into(),
                Take::Add => "What was missing is back.".into(),
            }))
        });
    }

    fn forget(self, part: Part) {
        self.run("Deleting", move |store, _| {
            store.forget(part)?;
            Ok(Doing::Done(say!("{}: deleted.", part.name())))
        });
    }

    fn forget_between(self, parts: Vec<Part>, span: Span) {
        self.run("Deleting", move |store, _| {
            store.forget_between(&parts, &span)?;
            Ok(Doing::Done("What lay between these days is deleted.".into()))
        });
    }

    /// Everything on this device. The app cannot go on with the old values in its memory, so it closes.
    fn erase(self) {
        // The others on this device keep theirs.
        if super::people::has_others(self.app) {
            return self.turn.leave(self.app);
        }
        if system::IS_ANDROID {
            // The system empties the folder of the app, takes the permissions back and ends the app.
            system::act("erase");
            return;
        }
        let dir = self.app.dir();
        let sample = *self.app.sample.peek();
        self.run("Deleting", move |store, _| {
            store.wipe()?;
            if !sample {
                clear(&dir);
                system::act("quit");
            }
            Ok(Doing::Done("Everything is deleted.".into()))
        });
    }
}

const OWN_FILES: [&str; 12] = [
    crate::before::FILE,
    "live.json",
    "glance.json",
    "launch.json",
    "spoken",
    "run.journal",
    "run.sock",
    "chat-key",
    "open-key",
    crate::online::FILE,
    crate::night::FILE,
    paceborne_store::COUNTER,
];

/// What the app has put into its folder beside the database. The folder may be one that somebody
/// chose, so nothing else in it is touched.
fn clear(dir: &Path) {
    crate::secret::forget(&dir.join(crate::online::FILE));
    for name in ["maps", "voices", "music", "webview", "exports"] {
        let _ = std::fs::remove_dir_all(dir.join(name));
    }
    for name in OWN_FILES {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

#[component]
pub fn YourData() -> Element {
    let data = use_context::<Data>();
    let app = use_context::<App>();
    let mut backing = use_signal(|| false);
    let mut paging = use_signal(|| false);
    let busy = data.is_busy();
    // A recording writes to the same data, and a restore would pull it away.
    let running = crate::run::is_on(&app.live.read()) || crate::run::is_waiting(app);
    let last = {
        data.doing.read();
        app.store().borrow().get::<Option<i64>>("backed-up").ok().flatten()
    };
    let mut with_cycle = use_signal(|| true);
    let (cycle, hides) = {
        let daily = use_context::<Daily>();
        let entries = &daily.diary.read().entries;
        (entries.iter().any(|e| e.item.kind() == "cycle"), crate::lock::hides_cycle(app, entries))
    };
    let choose = move |_| {
        data.takes_routes();
        system::ask(json!({ "do": "pick" }));
    };
    rsx! {
        Head { title: "Your data" }
        Progress {}
        div { class: "columns",
            div {
                section { class: "card data",
                    h2 { "Bring files in" }
                    p { "GPX, TCX and FIT files, and the archives that other services give you when you ask for your data. A file can come in twice: nothing is counted twice." }
                    button { class: "button", disabled: busy, onclick: choose, Glyph { icon: Icon::Plus, size: 20 } "Choose files" }
                    p { class: "fine", "The files are read on this device. Nothing is sent." }
                }
                crate::sync::Setting { off: busy || running }
                if !system::IS_PHONE { crate::folder::Setting {} }
                if !*app.sample.read() { crate::online::Setting { off: busy || running } }
                section { class: "card data",
                    h2 { "Take everything out" }
                    p { "An archive with your activities as FIT files, and tables of your measured values, your nights and your diary." }
                    if hides {
                        p { class: "fine", "What you noted about your cycle stays out while that page is locked." }
                    } else if cycle {
                        Switch { title: "With the cycle", text: "Off leaves out what you noted there", on: *with_cycle.read(), onchange: move |on| with_cycle.set(on) }
                    }
                    button { class: "button second", disabled: busy, onclick: move |_| data.give_all(!hides && *with_cycle.peek()), Glyph { icon: Icon::Share, size: 20 } "Make an archive" }
                }
                section { class: "card data",
                    h2 { "As a web page" }
                    p { "Your activities and values on one page to look at on a computer or to put on a server of your own. Notes, the diary and your cycle are not on it." }
                    button { class: "button second", disabled: busy, onclick: move |_| paging.set(true), "Make a page" }
                }
            }
            div {
                section { class: "card data",
                    h2 { "Backup" }
                    p { "One encrypted file with everything. Keep it somewhere else than on this device: it is the only copy when the device is lost." }
                    if let Some(ms) = last { p { class: "fine", "Last backup: {crate::model::ago(ms)}." } }
                    button { class: "button", disabled: busy, onclick: move |_| backing.set(true), Glyph { icon: Icon::Lock, size: 20 } "Make a backup" }
                    button { class: "button second", disabled: busy || running, onclick: choose, "Bring a backup back" }
                    if running { p { class: "fine", "A backup can be brought back when the recording is finished." } }
                }
                div { class: "rows",
                    Row { icon: Icon::Trash, title: "Deleted activities", text: "Kept for 30 days", onclick: move |()| app.open(Screen::Bin) }
                }
                Forget { off: busy || running, running, onbackup: move |()| backing.set(true) }
            }
        }
        if *paging.read() { AsPage { onclose: move |()| paging.set(false) } }
        if *backing.read() { NewPassword { onclose: move |()| backing.set(false) } }
        if let Some(file) = data.locked.read().clone() { Unlock { file, running } }
    }
}

/// What is on the page, before it is made.
#[component]
fn AsPage(onclose: EventHandler<()>) -> Element {
    let data = use_context::<Data>();
    let mut time = use_signal(|| 1usize);
    let mut ways = use_signal(|| false);
    let mut values = use_signal(|| false);
    let make = move |_| {
        let from = match *time.peek() {
            0 => Some(today() - Days::new(29)),
            1 => today().with_ordinal(1),
            _ => None,
        };
        data.as_page(from, *ways.peek(), *values.peek());
        onclose.call(());
    };
    rsx! {
        Sheet { title: "As a web page", onclose,
            Segments { label: "Time", options: ["30 days", "This year", "All"].map(String::from).to_vec(), chosen: *time.read(), onchange: move |i| time.set(i) }
            div { class: "rows",
                Switch { title: "With the ways", text: "As small drawings without a map. Your private places are left out", on: *ways.read(), onchange: move |on| ways.set(on) }
                Switch { title: "With values and sleep", text: "Such as steps, resting pulse and weight", on: *values.read(), onchange: move |on| values.set(on) }
            }
            button { class: "button", onclick: make, "Make the page" }
        }
    }
}

/// Deleting for good, by kind or all at once.
#[component]
fn Forget(off: bool, running: bool, onbackup: EventHandler<()>) -> Element {
    let data = use_context::<Data>();
    let app = use_context::<App>();
    let mut asked = use_signal(|| None::<Part>);
    let mut all = use_signal(|| false);
    let mut stretch = use_signal(|| false);
    let counts: Vec<(Part, u64)> = {
        // Counts again after each piece of work.
        data.doing.read();
        let store = app.store();
        let store = store.borrow();
        Part::ALL.iter().map(|p| (*p, store.count(*p).unwrap_or(0))).filter(|c| c.1 > 0).collect()
    };
    rsx! {
        section { class: "card data",
            h2 { "Delete for good" }
            p { "This cannot be taken back. What you shared over a server, and what other apps have, stays there. Joined devices delete it too." }
            if running { p { class: "fine", "Finish the recording first." } }
            div { class: "forget",
                for (part, n) in counts {
                    button { key: "{part.name()}", class: "row", disabled: off, onclick: move |_| asked.set(Some(part)),
                        span { class: "row-text", b { "{part.name()}" } }
                        span { class: "row-value", "{paceborne_core::units::count(i64::try_from(n).unwrap_or(i64::MAX))}" }
                        Glyph { icon: Icon::Next, size: 18 }
                    }
                }
                button { class: "row", disabled: off, onclick: move |_| stretch.set(true),
                    span { class: "row-text", b { "A stretch of time" } span { "Everything between two days" } }
                    Glyph { icon: Icon::Next, size: 18 }
                }
            }
            button { class: "button bad", disabled: off, onclick: move |_| all.set(true), Glyph { icon: Icon::Trash, size: 20 } "Delete everything" }
        }
        if let Some(part) = *asked.read() {
            Sheet { title: say!("Delete: {}", part.name()), onclose: move |()| asked.set(None),
                div { class: "form",
                    p { "{part.about()}." }
                    button { class: "button bad", onclick: move |_| { asked.set(None); data.forget(part) }, "Yes, delete for good" }
                    button { class: "button second", onclick: move |_| asked.set(None), "Keep it" }
                }
            }
        }
        if *stretch.read() { Stretch { onclose: move |()| stretch.set(false) } }
        if *all.read() {
            Sheet { title: "Delete everything", onclose: move |()| all.set(false),
                div { class: "form",
                    if super::people::has_others(data.app) {
                        p { "All of your activities, health values, the diary, the story, friends and settings go. The others on this device keep theirs, and the app changes to one of them. Only a backup or a joined device could bring yours back." }
                    } else {
                        p { "All activities, health values, the diary, the story, friends and settings on this device go, and Paceborne closes. Only a backup or a joined device could bring them back." }
                    }
                    button { class: "button", onclick: move |_| { all.set(false); onbackup.call(()) }, Glyph { icon: Icon::Lock, size: 20 } "Make a backup first" }
                    button { class: "button bad", onclick: move |_| { all.set(false); data.erase() }, "Yes, delete everything" }
                    button { class: "button second", onclick: move |_| all.set(false), "Keep it" }
                }
            }
        }
    }
}

fn span(from: NaiveDate, to: NaiveDate) -> Span {
    Span { from_ms: midnight(from), to_ms: midnight(to + Days::new(1)), first: from.to_string(), last: to.to_string() }
}

/// What lies between two days, to be deleted for good.
#[component]
fn Stretch(onclose: EventHandler<()>) -> Element {
    let data = use_context::<Data>();
    let app = use_context::<App>();
    let mut from = use_signal(today);
    let mut to = use_signal(today);
    let mut parts = use_signal(Vec::<Part>::new);
    let span = span(*from.read(), *to.read());
    let counts: Vec<(Part, u64)> = {
        let store = app.store();
        let store = store.borrow();
        let of = |p: &Part| store.count_between(*p, &span).ok().flatten().map(|n| (*p, n));
        Part::ALL.iter().filter_map(of).filter(|c| c.1 > 0).collect()
    };
    let chosen: Vec<Part> = counts.iter().map(|c| c.0).filter(|p| parts.read().contains(p)).collect();
    let none = chosen.is_empty();
    let wrong = *from.read() > *to.read();
    rsx! {
        Sheet { title: "Delete a stretch of time", onclose: move |()| onclose.call(()),
            div { class: "form",
                div { class: "pair",
                    label { class: "field", span { "First day" } input { r#type: "date", value: "{from}", max: "{today()}", onchange: move |e| if let Ok(day) = e.value().parse() { from.set(day) } } }
                    label { class: "field", span { "Last day" } input { r#type: "date", value: "{to}", max: "{today()}", onchange: move |e| if let Ok(day) = e.value().parse() { to.set(day) } } }
                }
                if wrong {
                    p { role: "alert", "The last day comes before the first." }
                } else if counts.is_empty() {
                    p { "Nothing was kept on these days." }
                }
                div { class: "rows",
                    for (part, n) in counts {
                        Switch { key: "{part.name()}", title: part.name(), text: paceborne_core::units::count(i64::try_from(n).unwrap_or(i64::MAX)), on: parts.read().contains(&part),
                            onchange: move |on| if on { parts.write().push(part) } else { parts.write().retain(|p| *p != part) } }
                    }
                }
                p { class: "fine", "Medicines, records and the story belong to no day and stay. This cannot be taken back." }
                button { class: "button bad", disabled: none, onclick: move |_| { onclose.call(()); data.forget_between(chosen.clone(), span.clone()) }, "Delete for good" }
                button { class: "button second", onclick: move |_| onclose.call(()), "Keep it" }
            }
        }
    }
}

/// What is going on, and how it ended.
#[component]
fn Progress() -> Element {
    let data = use_context::<Data>();
    // The buttons are further down on a small screen, and whoever pressed one must see the answer.
    let kind = use_memo(move || std::mem::discriminant(&*data.doing.read()));
    use_effect(move || {
        if kind() != std::mem::discriminant(&Doing::Nothing) {
            document::eval("document.querySelector('.card.data[role]')?.scrollIntoView({ block: 'center' })");
        }
    });
    let doing = data.doing.read().clone();
    let close = rsx! { button { class: "button second", onclick: move |_| data.close(), "Close" } };
    match doing {
        Doing::Nothing => rsx! {},
        Doing::Busy(text, part) => rsx! {
            section { class: "card data", role: "status",
                p { "{text}" }
                div { class: if part.is_some() { "meter" } else { "meter unsure" }, i { style: "width:{part.unwrap_or(0.3) * 100.0:.0}%" } }
                button { class: "button second", onclick: move |_| data.stop.peek().store(true, Ordering::Relaxed), "Stop" }
            }
        },
        Doing::Taken(report) => rsx! { Taken { report: *report } },
        Doing::Ready { name, media, text } => {
            let file = name.clone();
            rsx! {
                section { class: "card data", role: "status",
                    h2 { "{name}" }
                    p { "{text}" }
                    button { class: "button", onclick: move |_| { system::ask(json!({ "do": "save", "name": file, "type": media })); }, if system::IS_IPHONE { "Save or send the file" } else { "Save the file" } }
                    if system::IS_ANDROID {
                        button { class: "button second", onclick: move |_| { system::ask(json!({ "do": "share", "name": name, "type": media })); }, "Send it to another app" }
                    }
                    {close}
                }
            }
        }
        Doing::Done(text) => rsx! { section { class: "card data good", role: "status", p { "{text}" } {close} } },
        Doing::Failed(text) => rsx! { section { class: "card data bad", role: "alert", p { "{text}" } {close} } },
    }
}

#[component]
fn Taken(report: Report) -> Element {
    let data = use_context::<Data>();
    let day = |ms: Option<i64>| ms.map(|ms| crate::model::local(ms, system::offset_min()).date_naive());
    let mut lines = Vec::new();
    if report.activities > 0 {
        lines.push(say!("{} added", counted(report.activities, "activity", "activities")));
    }
    if report.fuller > 0 {
        lines.push(say!("{} got more details", counted(report.fuller, "activity", "activities")));
    }
    if report.known > 0 {
        lines.push(counted(report.known, "activity was here already", "activities were here already"));
    }
    if report.readings > 0 {
        lines.push(counted(report.readings, "measured value", "measured values"));
    }
    if report.nights > 0 {
        lines.push(counted(report.nights, "night", "nights"));
    }
    if report.again > 0 {
        lines.push(match report.again {
            n if n == report.readings + report.nights => "All of these values were here already".into(),
            n => counted(n, "of these values was here already", "of these values were here already"),
        });
    }
    if report.photos > 0 {
        lines.push(counted(report.photos, "photo", "photos"));
    }
    if report.meals > 0 {
        lines.push(counted(report.meals, "meal", "meals"));
    }
    if report.calm > 0 {
        lines.push(counted(report.calm, "calm exercise", "calm exercises"));
    }
    if report.cycle > 0 {
        lines.push(counted(report.cycle, "day of your cycle", "days of your cycle"));
    }
    if report.traces > 0 {
        lines.push(counted(report.traces, "heart trace", "heart traces"));
    }
    if report.notices > 0 {
        lines.push(counted(report.notices, "notice about your heartbeat", "notices about your heartbeat"));
    }
    if !report.courses.is_empty() {
        lines.push(counted(report.courses.len(), "route", "routes"));
    }
    let span = day(report.first_ms).zip(day(report.last_ms));
    let single = (report.activities == 1).then(|| {
        let all = data.app.activities.read();
        all.iter().find(|a| Some(a.start_ms) == report.first_ms).map(|a| a.id.clone())
    });
    let route = (report.courses.len() == 1).then(|| data.atlas.book.routes.read().first().map(|r| r.id.clone()));
    rsx! {
        section { class: "card data", role: "status",
            h2 { if !report.is_empty() { "Brought in" } else if span.is_some() { "Nothing new" } else { "Nothing found" } }
            if report.is_empty() && report.problems.is_empty() {
                p { if span.is_some() { "Everything in it was here already." } else { "There was nothing in it that Paceborne can use." } }
            }
            ul { class: "data-list", for line in lines { li { key: "{line}", "{line}" } } }
            if let Some((from, to)) = span {
                p { class: "fine",
                    if from == to { "{day_name(from)}." } else { "From {day_inside(from)} to {day_inside(to)}." }
                }
            }
            if !report.left_out.is_empty() {
                details { class: "fold",
                    summary { "Left out" }
                    ul { class: "data-list", for (what, n) in &report.left_out { li { key: "{what}", "{n} \u{d7} {what}" } } }
                }
            }
            if !report.problems.is_empty() {
                details { class: "fold", open: report.is_empty(),
                    summary { "{counted(report.problems.len(), \"file with a problem\", \"problems\")}" }
                    ul { class: "data-list", for (i, p) in report.problems.iter().enumerate() { li { key: "{i}", "{p}" } } }
                }
            }
            if let Some(id) = single.flatten() {
                button { class: "button", onclick: move |_| {
                    let app = data.app;
                    let mut fresh = app.fresh;
                    fresh.set(Some(id.clone()));
                    data.close();
                    app.open(Screen::Activity(id.clone()));
                }, "Look at it" }
            } else if let Some(id) = route.flatten() {
                button { class: "button", onclick: move |_| {
                    data.close();
                    data.app.open(Screen::Map(super::maps::Page::Route(id.clone())));
                }, "Look at the route" }
            }
            button { class: "button second", onclick: move |_| data.close(), "Close" }
        }
    }
}

#[component]
fn NewPassword(onclose: EventHandler<()>) -> Element {
    let data = use_context::<Data>();
    let mut first = use_signal(String::new);
    let mut second = use_signal(String::new);
    let long = first.read().chars().count() >= backup::SHORTEST;
    let same = *first.read() == *second.read();
    rsx! {
        Sheet { title: "A password for the backup", onclose,
            form { class: "form", onsubmit: move |e| {
                    e.prevent_default();
                    if first.peek().chars().count() >= backup::SHORTEST && *first.peek() == *second.peek() {
                        data.back_up(first.peek().clone());
                        onclose.call(());
                    }
                },
                p { "Four or five words that do not belong together are good and easy to keep. Write them down: without them the backup is worthless." }
                label { class: "field", span { "Password" }
                    input { r#type: "password", autocomplete: "new-password", initial_value: "{first}", oninput: move |e| first.set(e.value()) }
                }
                label { class: "field", span { "Once more" }
                    input { r#type: "password", autocomplete: "new-password", initial_value: "{second}", oninput: move |e| second.set(e.value()) }
                }
                p { class: "fine", role: "status",
                    if !long { "At least {backup::SHORTEST} characters." } else if !same { "The two are not the same yet." } else { "Good." }
                }
                button { class: "button", r#type: "submit", disabled: !long || !same, "Make the backup" }
            }
        }
    }
}

#[component]
fn Unlock(file: PathBuf, running: bool) -> Element {
    let mut data = use_context::<Data>();
    let mut password = use_signal(String::new);
    let mut sure = use_signal(|| false);
    let empty = password.read().is_empty();
    let (add, replace) = (file.clone(), file.clone());
    rsx! {
        Sheet { title: "Bring a backup back", onclose: move |()| data.locked.set(None),
            div { class: "form",
                p { "{name_of(&file)}" }
                if running {
                    p { "Finish the recording first." }
                } else {
                    label { class: "field", span { "Password of the backup" }
                        input { r#type: "password", autocomplete: "current-password", initial_value: "{password}", oninput: move |e| password.set(e.value()) }
                    }
                    button { class: "button", disabled: empty, onclick: move |_| data.restore(add.clone(), password.peek().clone(), Take::Add), "Add what is missing here" }
                    if *sure.read() {
                        p { class: "fine", "Everything that is on this device now goes, and cannot come back." }
                        button { class: "button bad", disabled: empty, onclick: move |_| data.restore(replace.clone(), password.peek().clone(), Take::Replace), "Yes, replace everything" }
                    } else {
                        button { class: "button second", disabled: empty, onclick: move |_| sure.set(true), "Replace everything here" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_their_words() {
        assert_eq!(
            (counted(1, "night", "nights"), counted(2, "night", "nights")),
            ("1 night".into(), "2 nights".into())
        );
        assert_eq!(name_of(Path::new("/x/2026-run.fit")), "2026-run.fit");
    }
}
