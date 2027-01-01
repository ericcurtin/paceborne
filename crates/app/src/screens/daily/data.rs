// SPDX-License-Identifier: Apache-2.0
//! What the screens of the daily health share.

use super::{
    known::{Diary, Given, Known},
    settings::Settings,
};
use crate::model::{midnight, today, App};
use chrono::{NaiveDate, Timelike as _};
use dioxus::prelude::*;
use paceborne_diary::{food, medicine, record, rhythm, Entry, Item, Keep};
use paceborne_gym::{log::Log, programme, workout::Workout};
use paceborne_health::{sleep::session::Room, Sleep};
use paceborne_store::{Profile, Store};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

pub const KEY: &str = "daily";

#[derive(Clone, Copy, PartialEq)]
pub struct Daily {
    app: App,
    /// Nothing while it is worked out for the first time.
    pub known: Signal<Option<Rc<Known>>>,
    pub diary: Signal<Diary>,
    pub settings: Signal<Settings>,
    /// The day that is looked at.
    pub day: Signal<NaiveDate>,
    /// A workout as it was changed for this day, on its way to the screen that leads through it.
    pub ready: Signal<Option<Workout>>,
    turn: Signal<u32>,
    /// When the earlier days were last gone through.
    looked: Signal<Option<Instant>>,
}

/// The parts of the profile that change what is worked out.
fn of_body(p: &Profile) -> Profile {
    Profile {
        birth_year: p.birth_year,
        sex: p.sex,
        height_cm: p.height_cm,
        step_cm: p.step_cm,
        stride: p.stride.clone(),
        weight_kg: p.weight_kg,
        max_heart: p.max_heart,
        origins: p.origins.clone(),
        ..Profile::default()
    }
}

/// Called once by the frame of the app.
pub fn provide(app: App) {
    let daily = use_context_provider(|| {
        let store = app.store();
        let store = store.borrow();
        Daily {
            app,
            known: Signal::new(None),
            diary: Signal::new(Diary::read(&store, today())),
            settings: Signal::new(store.get(KEY).unwrap_or_default()),
            day: Signal::new(today()),
            ready: Signal::new(None),
            turn: Signal::new(0),
            looked: Signal::new(None),
        }
    });
    let body = use_memo(move || of_body(&app.profile.read()));
    let weighs = use_memo(move || {
        let s = daily.settings.read();
        let r = &s.reminders;
        let limits = r.on.contains(&paceborne_drive::reminders::Kind::Pulse).then_some((r.low, r.high));
        (s.sleep_hours, s.work.clone(), s.wake, limits, s.least)
    });
    use_effect(move || {
        // Every reading of the database sets the sources again.
        let _ = (app.origins.read(), app.activities.read(), weighs.read());
        daily.work(body.read().clone());
    });
    super::remind::follow(app, daily);
    super::diary::records::follow(app, daily);
    super::tools::follow(app, daily);
    super::open::follow(app, daily);
    use_future(move || turn_over(app, daily));
}

/// Morning, afternoon and evening, as the notes of the coach have them.
fn part_of_day() -> (NaiveDate, u32) {
    let now = chrono::Local::now().naive_local();
    (now.date(), [12, 18].into_iter().filter(|h| now.hour() >= *h).count() as u32)
}

/// An app that stays open goes on to the new day, and works out the values again for the evening.
async fn turn_over(app: App, mut daily: Daily) {
    let mut last = part_of_day();
    loop {
        tokio::time::sleep(Duration::from_secs(10)).await;
        let now = part_of_day();
        if now == last || !*app.awake.peek() {
            continue;
        }
        // Someone who looks at an older day stays there.
        if now.0 != last.0 && *daily.day.peek() == last.0 {
            daily.day.set(now.0);
        }
        last = now;
        app.reload();
    }
}

pub fn now() -> (i64, i32) {
    (paceborne_tracker::link::now_ms(), crate::system::offset_min())
}

impl Daily {
    /// Reads and works out everything again. Of several requests only the last one counts.
    fn work(mut self, profile: Profile) {
        let turn = *self.turn.peek() + 1;
        self.turn.set(turn);
        let app = self.app;
        spawn(async move {
            // The sample is worked out in place, so the screen that opens is drawn before.
            let wait = if *app.sample.peek() && self.known.peek().is_some() { 400 } else { 20 };
            tokio::time::sleep(Duration::from_millis(wait)).await;
            if *self.turn.peek() != turn {
                return;
            }
            let store = app.store();
            let diary = Diary::read(&store.borrow(), today());
            if *self.diary.peek() != diary {
                self.diary.set(diary.clone());
            }
            let (now_ms, offset_min) = now();
            let given = Given {
                profile,
                activities: app.activities.peek().clone(),
                story: app.story.peek().clone(),
                now_ms,
                offset_min,
            };
            let settings = self.settings.peek().clone();
            let known = if *app.sample.peek() {
                Some(Known::new(&store.borrow(), &given, &settings, &diary))
            } else {
                let dir = app.dir();
                let (send, answer) = tokio::sync::oneshot::channel();
                let _ = std::thread::Builder::new().name("daily".into()).spawn(move || {
                    if let Ok(store) = Store::open(&dir) {
                        let _ = send.send(Known::new(&store, &given, &settings, &diary));
                    }
                });
                answer.await.ok()
            };
            if *self.turn.peek() == turn {
                if let Some(known) = known {
                    let old = self.known.peek().clone();
                    // Earlier days that were found are nothing that was done just now.
                    if let Some(old) = old.filter(|old| old.past == known.past) {
                        super::aims::celebrate(app, &self.settings.peek(), &old, &known);
                    }
                    self.known.set(Some(Rc::new(known)));
                    self.look_back(turn).await;
                }
            }
        });
    }

    /// Works out the days before those that were read, when the phone has nothing else to do.
    async fn look_back(mut self, turn: u32) {
        const REST: Duration = Duration::from_secs(60);
        if *self.app.sample.peek() {
            return;
        }
        let last = self.looked.peek().map_or(REST, |at| at.elapsed());
        tokio::time::sleep(REST.saturating_sub(last).max(Duration::from_secs(4))).await;
        if *self.turn.peek() != turn {
            return;
        }
        self.looked.set(Some(Instant::now()));
        let (now_ms, offset_min) = now();
        let given = Given {
            profile: self.app.profile.peek().clone(),
            activities: self.app.activities.peek().clone(),
            story: Default::default(),
            now_ms,
            offset_min,
        };
        let settings = self.settings.peek().clone();
        if aside(self.app, move |store| super::past::refresh(store, &given, &settings)).await == Some(true) {
            self.work(self.app.profile.peek().clone());
        }
    }

    pub fn set(self, change: impl FnOnce(&mut Settings)) {
        let mut new = self.settings.peek().clone();
        change(&mut new);
        if *self.settings.peek() == new {
            return;
        }
        if self.app.store().borrow().put(KEY, &new).is_err() {
            return self.app.warn(FULL);
        }
        let mut settings = self.settings;
        settings.set(new);
    }

    /// The moment to write down for the chosen day: now, or noon of a past day.
    pub fn moment(self) -> i64 {
        let day = *self.day.peek();
        if day == today() {
            now().0
        } else {
            midnight(day) + 12 * 3_600_000
        }
    }

    /// Checks and keeps a new entry. False when it was refused; the reason is on the screen.
    pub fn add(self, item: Item, at_ms: i64, note: &str) -> bool {
        self.save(Entry {
            id: paceborne_store::new_id(at_ms),
            at_ms,
            offset_min: crate::system::offset_min(),
            note: note.trim().into(),
            item,
        })
    }

    pub fn save(self, entry: Entry) -> bool {
        if let Err(why) = entry.check() {
            self.app.warn(why);
            return false;
        }
        let saved = self.app.store().borrow_mut().save_entry(&entry);
        self.done(saved.is_ok())
    }

    pub fn save_sleep(self, sleep: &Sleep) -> bool {
        let saved = self.app.store().borrow().add_sleep(sleep);
        self.done(saved.is_ok())
    }

    /// Deletes an own entry. What a tracker sent would come back, so its time is left out from now on.
    pub fn drop_sleep(self, sleep: &Sleep) -> bool {
        if sleep.origin == super::night::OWN {
            let gone = self.app.store().borrow().delete_sleep(&sleep.record);
            return self.done(gone.is_ok());
        }
        self.set(|s| s.no_sleep.push((sleep.start_ms, sleep.end_ms)));
        self.done(true)
    }

    /// Counts again what `drop_sleep` left out on this day.
    pub fn sleep_again(self, day: NaiveDate) {
        self.set(|s| s.no_sleep.retain(|(_, end)| super::sleep::ended(*end) != day));
        self.done(true);
    }

    pub fn delete(self, id: &str) {
        let gone = self.app.store().borrow_mut().delete_entry(id);
        if self.done(gone.is_ok()) {
            let mut app = self.app;
            app.toast("Entry deleted".into(), false, Some(format!("diary:{id}")));
        }
    }

    pub fn keep<T: Keep>(self, thing: &T) -> bool {
        let saved = self.app.store().borrow().keep(thing);
        self.done(saved.is_ok())
    }

    pub fn keep_all<T: Keep>(self, things: &[T]) -> bool {
        let store = self.app.store();
        let saved = things.iter().all(|t| store.borrow().keep(t).is_ok());
        self.done(saved)
    }

    pub fn unkeep<T: Keep>(self, id: &str, name: &str) {
        let gone = self.app.store().borrow().unkeep::<T>(id);
        if self.done(gone.is_ok()) {
            let mut app = self.app;
            app.toast(format!("{name} deleted"), false, Some(format!("kept:{}:{id}", T::KIND)));
        }
    }

    /// Reads again what a widget or a deletion has changed.
    pub fn reload(mut self) {
        let now = Diary::read(&self.app.store().borrow(), today());
        if *self.diary.peek() != now {
            self.diary.set(now);
        }
        if let Ok(settings) = self.app.store().borrow().get(KEY) {
            if *self.settings.peek() != settings {
                self.settings.set(settings);
            }
        }
    }

    fn done(mut self, good: bool) -> bool {
        if !good {
            self.app.warn(FULL);
            return false;
        }
        // At once, because the lists of the diary are on the screen.
        self.diary.set(Diary::read(&self.app.store().borrow(), today()));
        self.app.reload();
        true
    }
}

pub const FULL: &str = "It could not be saved. Is the storage full?";

/// Brings something deleted back. False when the name belongs to something else.
pub fn restore(store: &mut Store, name: &str) -> bool {
    if let Some(id) = name.strip_prefix("diary:") {
        return store.restore_entry(id).is_ok();
    }
    let Some((kind, id)) = name.strip_prefix("kept:").and_then(|n| n.split_once(':')) else { return false };
    fn back<T: Keep>(store: &Store, kind: &str, id: &str) -> bool {
        T::KIND == kind && store.restore_kept::<T>(id).is_ok()
    }
    back::<medicine::Medicine>(store, kind, id)
        || back::<record::Record>(store, kind, id)
        || back::<food::Food>(store, kind, id)
        || back::<food::Recipe>(store, kind, id)
        || back::<Log>(store, kind, id)
        || back::<Workout>(store, kind, id)
        || back::<programme::Taken>(store, kind, id)
        || back::<Room>(store, kind, id)
        || back::<rhythm::Notice>(store, kind, id)
        || back::<rhythm::Title>(store, kind, id)
}

/// The name of a day inside a sentence: `today`, `Friday`, `3 May`.
pub fn day_inside(day: NaiveDate) -> String {
    let name = crate::model::day_name(day);
    if matches!(name.as_str(), "Today" | "Yesterday" | "Tomorrow") {
        name.to_lowercase()
    } else {
        name
    }
}

/// `7:05`
pub fn clock(minute: f64) -> String {
    let m = minute.round().rem_euclid(1440.0) as u32;
    format!("{}:{:02}", m / 60, m % 60)
}

/// The time of day of an entry.
pub fn clock_of(e: &Entry) -> String {
    let at = crate::model::local(e.at_ms, e.offset_min);
    clock(f64::from(at.hour() * 60 + at.minute()))
}

/// A number that somebody typed, with a comma or a point.
pub fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Reads much from the store without holding up the screen. The sample is only in memory and is read in place.
pub async fn aside<T: Send + 'static>(app: App, read: impl FnOnce(&Store) -> T + Send + 'static) -> Option<T> {
    if *app.sample.peek() {
        return Some(read(&app.store().borrow()));
    }
    let dir = app.dir();
    let (send, answer) = tokio::sync::oneshot::channel();
    let _ = std::thread::Builder::new().name("aside".into()).spawn(move || {
        if let Ok(store) = Store::open(&dir) {
            let _ = send.send(read(&store));
        }
    });
    answer.await.ok()
}
