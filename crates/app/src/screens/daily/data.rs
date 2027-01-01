// SPDX-License-Identifier: Apache-2.0
//! What the screens of the daily health share.

use super::{
    known::{Diary, Given, Known},
    settings::Settings,
};
use crate::model::{local_day, midnight, today, App};
use chrono::{NaiveDate, Timelike as _};
use dioxus::prelude::*;
use paceborne_diary::{food, medicine, record, rhythm, Entry, Item, Keep};
use paceborne_gym::{log::Log, open::Open, programme, workout::Workout};
use paceborne_health::{sleep::session::Room, Sleep};
use paceborne_store::{Profile, Store};
use paceborne_words::{chosen, say, Lang};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

pub const KEY: &str = "daily";
/// The workout that runs.
const OPEN: &str = "workout-open";

#[derive(Clone, Copy, PartialEq)]
pub struct Daily {
    app: App,
    /// Nothing while it is worked out for the first time.
    pub known: Signal<Option<Rc<Known>>>,
    /// Everything that was on its way is in `known`, so advice from it stays as it is.
    pub settled: Signal<bool>,
    /// The `news` that `known` was worked out from.
    of: Signal<Option<u32>>,
    pub diary: Signal<Diary>,
    pub settings: Signal<Settings>,
    /// The day that is looked at.
    pub day: Signal<NaiveDate>,
    /// A workout as it was changed for this day, on its way to the screen that leads through it.
    pub ready: Signal<Option<Workout>>,
    /// A workout that was cut off and waits for an answer.
    pub left: Signal<Option<Open>>,
    turn: Signal<u32>,
    /// When the earlier days may be gone through again.
    look: Signal<Option<Instant>>,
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
            settled: Signal::new(false),
            of: Signal::new(None),
            diary: Signal::new({
                let diary = Diary::read(&store, today());
                crate::marks::mark("diary read");
                diary
            }),
            settings: Signal::new(store.get(KEY).unwrap_or_default()),
            day: Signal::new(today()),
            ready: Signal::new(None),
            left: Signal::new(store.get(OPEN).unwrap_or_default()),
            turn: Signal::new(0),
            look: Signal::new(None),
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
        let _ = (app.news.read(), app.activities.read(), weighs.read());
        daily.work(body.read().clone());
    });
    use_effect(move || {
        let mut settled = daily.settled;
        let looks = is_on_its_way(crate::screens::connect::may_read(app), *app.looked.read(), *app.reading.read());
        if !looks && *daily.of.read() == Some(app.newest()) && !*settled.peek() {
            settled.set(true);
        }
    });
    use_future(move || daily.lose_patience());
    super::remind::follow(app, daily);
    super::diary::records::follow(app, daily);
    super::tools::follow(app, daily);
    super::open::follow(app, daily);
    use_hook(|| {
        if daily.left.peek().as_ref().is_some_and(|o| !o.can_go_on(now().0)) {
            daily.keep_left();
        }
    });
    use_future(move || turn_over(app, daily));
}

/// Whether the health store has still to answer.
fn is_on_its_way(may_read: bool, looked: bool, reading: bool) -> bool {
    may_read && (reading || !looked)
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
            let of = *app.news.peek();
            let (now_ms, offset_min) = now();
            let given = Given { profile, activities: app.activities.peek().clone(), now_ms, offset_min };
            let settings = self.settings.peek().clone();
            let work = move |store: &mut Store| {
                let diary = Diary::read(store, today());
                (Known::new(store, &given, &settings, &diary), diary)
            };
            let known = app.aside(work).await;
            if *self.turn.peek() == turn {
                if let Some((known, diary)) = known {
                    if *self.diary.peek() != diary {
                        self.diary.set(diary);
                    }
                    let old = self.known.peek().clone();
                    // Earlier days that were found are nothing that was done just now.
                    if let Some(old) = old.filter(|old| old.past == known.past) {
                        super::aims::celebrate(app, &self.settings.peek(), &old, &known);
                    }
                    self.known.set(Some(Rc::new(known)));
                    self.of.set(Some(of));
                    self.look_back(turn).await;
                }
            }
        });
    }

    /// Somebody comes back. After an hour the values may be quite different ones, so advice waits for them.
    pub fn doubt(mut self) {
        let (now_ms, offset_min) = now();
        let hour = self.known.peek().as_ref().map(|k| (k.today, k.minute / 60));
        let clock = crate::model::local(now_ms, offset_min);
        if hour.is_some_and(|last| last != (clock.date_naive(), clock.hour())) {
            let mut app = self.app;
            app.looked.set(false);
            self.settled.set(false);
            self.of.set(None);
            dioxus::core::spawn_forever(self.lose_patience());
        }
    }

    /// A health store that never answers must not keep the advice away.
    async fn lose_patience(mut self) {
        tokio::time::sleep(Duration::from_secs(30)).await;
        if !*self.settled.peek() {
            self.settled.set(true);
        }
    }

    /// Works out the days before those that were read, when the phone has nothing else to do.
    async fn look_back(mut self, turn: u32) {
        const REST: Duration = Duration::from_secs(60);
        if *self.app.sample.peek() {
            return;
        }
        let wait = self.look.peek().map_or(Duration::ZERO, |at| at.saturating_duration_since(Instant::now()));
        tokio::time::sleep(wait.max(Duration::from_secs(4))).await;
        if *self.turn.peek() != turn || !*self.app.awake.peek() {
            return;
        }
        let start = Instant::now();
        self.look.set(Some(start + REST));
        let (now_ms, offset_min) = now();
        let given = Given {
            profile: self.app.profile.peek().clone(),
            activities: self.app.activities.peek().clone(),
            now_ms,
            offset_min,
        };
        let settings = self.settings.peek().clone();
        let new = self.app.aside(move |store| super::past::refresh(store, &given, &settings)).await;
        // Years of values take a while, and new ones come all day. So it works for a small part of the time.
        self.look.set(Some(start + REST.max(start.elapsed() * 200)));
        if new == Some(true) {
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

    /// Writes down where the workout is that runs. Nothing when it is over.
    pub fn note(self, open: Option<&Open>) {
        if self.app.store().borrow().put(OPEN, &open).is_err() {
            self.app.warn(FULL);
        }
    }

    /// The workout that was cut off becomes one like the others.
    pub fn keep_left(mut self) {
        let Some(open) = self.left.peek().clone() else { return };
        if self.keep(&open.log(paceborne_store::new_id(open.begun_ms), local_day(open.begun_ms), open.at_ms)) {
            self.note(None);
            self.left.set(None);
        }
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
            app.toast(say!("{name} deleted"), false, Some(format!("kept:{}:{id}", T::KIND)));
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
        // It went with the activities when those were deleted.
        if self.left.peek().is_some() && self.app.store().borrow().get(OPEN).is_ok_and(|o: Option<Open>| o.is_none()) {
            self.left.set(None);
        }
    }

    fn done(mut self, good: bool) -> bool {
        if !good {
            self.app.warn(FULL);
            return false;
        }
        // At once, because the lists of the diary are on the screen. What is being worked out is older.
        *self.turn.write() += 1;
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
    let small_days = matches!(chosen(), Lang::Spanish | Lang::French);
    if small_days || matches!(name.as_str(), "Today" | "Yesterday" | "Tomorrow") {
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

#[cfg(test)]
mod tests {
    use super::is_on_its_way;

    #[test]
    fn advice_waits_for_the_health_store() {
        assert!(!is_on_its_way(false, false, false), "there is none");
        assert!(is_on_its_way(true, false, false), "it was not asked yet");
        assert!(is_on_its_way(true, false, true));
        assert!(!is_on_its_way(true, true, false), "it has answered");
        assert!(is_on_its_way(true, true, true), "it is asked by hand");
    }
}
