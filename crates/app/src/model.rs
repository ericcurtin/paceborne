// SPDX-License-Identifier: Apache-2.0
//! What the screens share.

use crate::{options::Options, system};
use chrono::{DateTime, Datelike as _, Days, FixedOffset, Local, NaiveDate, TimeZone as _, Utc};
use dioxus::{core::spawn_forever, prelude::*};
use paceborne_core::{Activity, Sport};
use paceborne_health::Day;
use paceborne_store::{profile::Theme, Profile, Store, StoryProgress};
use paceborne_tracker::link::now_ms;
use paceborne_tracker::{link::Link, Status};
use paceborne_words::{meant, say, t, Dated};
use std::{
    any::Any,
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    rc::Rc,
    time::Instant,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Today,
    Train,
    Story,
    Health,
    /// Choose what to record. A mission can be chosen already.
    Start(Option<String>),
    Live,
    Activity(String),
    Mission(String),
    Base,
    Codex,
    /// A short series of missions, by its id.
    Series(String),
    Settings,
    /// Everybody who uses the app on this device.
    People,
    About,
    Licences,
    Sensors,
    /// Scales, cuffs and meters.
    Meters,
    /// What the screen shows during a recording.
    Values,
    /// Pauses, laps and the screen during a recording.
    Recording,
    KeepAlive,
    Connect,
    HealthPrivacy,
    /// What the phone allows and what may use the internet.
    Allowed,
    Kind(paceborne_health::Kind),
    Sleep,
    Training(crate::screens::training::Page),
    Change(String),
    /// A picture of an activity, to send.
    Picture(String),
    /// The certificate of a race, to print.
    Certificate(String),
    /// A video with the values of an activity drawn on it.
    Film(String),
    /// Files in and out, and backups.
    Data,
    NewActivity,
    Bin,
    Gear,
    Voices,
    /// Music for the whole run.
    Music,
    Map(crate::screens::maps::Page),
    Daily(crate::screens::daily::Page),
    Friends(crate::screens::friends::Page),
    Workouts(crate::screens::workouts::Page),
    Builder(crate::screens::builder::Page),
}

impl Screen {
    pub const TABS: [Screen; 4] = [Screen::Today, Screen::Train, Screen::Story, Screen::Health];

    pub fn name(&self) -> &'static str {
        match self {
            Screen::Today => meant("Today (first page)"),
            Screen::Train => "Train",
            Screen::Story => "Story",
            Screen::Health => "Health",
            Screen::Start(_) => "Start",
            Screen::Live => "Recording",
            Screen::Activity(_) => "Activity",
            Screen::Mission(_) => "Mission",
            Screen::Base => "Harrow Light",
            Screen::Codex => "Codex",
            Screen::Series(_) => "series",
            Screen::Settings => "Settings",
            Screen::People => "People on this device",
            Screen::About => "About",
            Screen::Licences => "Licences",
            Screen::Sensors => "Sensors",
            Screen::Meters => "Measure with a device",
            Screen::Values => "Values during a run",
            Screen::Recording => "Pauses, laps and the screen",
            Screen::KeepAlive => "Keep recording",
            Screen::Connect => "Trackers and watches",
            Screen::HealthPrivacy => "Your health data",
            Screen::Allowed => "Permissions and internet",
            Screen::Kind(kind) => kind.name(),
            Screen::Sleep => "Sleep",
            Screen::Training(page) => page.name(),
            Screen::Change(_) => "change",
            Screen::Picture(_) => "picture",
            Screen::Certificate(_) => "certificate",
            Screen::Film(_) => "film",
            Screen::Data => "data",
            Screen::NewActivity => "add",
            Screen::Bin => "deleted",
            Screen::Gear => "gear",
            Screen::Voices => "voices",
            Screen::Music => "music",
            Screen::Map(page) => page.name(),
            Screen::Daily(page) => page.name(),
            Screen::Friends(page) => page.name(),
            Screen::Workouts(page) => page.name(),
            Screen::Builder(_) => "builder",
        }
    }

    pub fn from_name(name: &str) -> Option<Screen> {
        Some(match name {
            "today" => Screen::Today,
            "train" => Screen::Train,
            "story" => Screen::Story,
            "health" => Screen::Health,
            "start" => Screen::Start(None),
            "live" => Screen::Live,
            "base" => Screen::Base,
            "codex" => Screen::Codex,
            "settings" => Screen::Settings,
            "people" => Screen::People,
            "about" => Screen::About,
            "licences" => Screen::Licences,
            "sensors" => Screen::Sensors,
            "meters" => Screen::Meters,
            "values" => Screen::Values,
            "recording" => Screen::Recording,
            "keep-alive" => Screen::KeepAlive,
            "connect" => Screen::Connect,
            "health-privacy" => Screen::HealthPrivacy,
            "allowed" => Screen::Allowed,
            "sleep" => Screen::Sleep,
            "night" => Screen::Daily(crate::screens::daily::Page::Bedside),
            "data" => Screen::Data,
            "add" => Screen::NewActivity,
            "deleted" => Screen::Bin,
            "gear" => Screen::Gear,
            "voices" => Screen::Voices,
            "music" => Screen::Music,
            _ => {
                if let Some(id) = name.strip_prefix("mission:") {
                    return Some(Screen::Mission(id.into()));
                }
                if let Some(id) = name.strip_prefix("series:") {
                    return Some(Screen::Series(id.into()));
                }
                if let Some(id) = name.strip_prefix("activity:") {
                    return Some(Screen::Activity(id.into()));
                }
                if let Some(id) = name.strip_prefix("picture:") {
                    return Some(Screen::Picture(id.into()));
                }
                if let Some(id) = name.strip_prefix("certificate:") {
                    return Some(Screen::Certificate(id.into()));
                }
                if let Some(id) = name.strip_prefix("film:") {
                    return Some(Screen::Film(id.into()));
                }
                if let Some(id) = name.strip_prefix("change:") {
                    return Some(Screen::Change(id.into()));
                }
                if let Some(page) = name.strip_prefix("training:") {
                    return crate::screens::training::Page::from_name(page).map(Screen::Training);
                }
                if let Some(page) = name.strip_prefix("map:") {
                    return crate::screens::maps::Page::from_name(page).map(Screen::Map);
                }
                if let Some(page) = name.strip_prefix("daily:") {
                    return crate::screens::daily::Page::from_name(page).map(Screen::Daily);
                }
                if let Some(page) = name.strip_prefix("builder:") {
                    return Some(Screen::Builder(crate::screens::builder::Page::from_name(page)));
                }
                if let Some(page) = name.strip_prefix("workouts:") {
                    return Some(Screen::Workouts(crate::screens::workouts::Page::from_name(page)));
                }
                if let Some(page) = name.strip_prefix("friends:") {
                    return crate::screens::friends::Page::from_name(page).map(Screen::Friends);
                }
                return name.strip_prefix("kind:").and_then(paceborne_health::Kind::from_key).map(Screen::Kind);
            }
        })
    }
}

/// A short message at the bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub text: String,
    pub bad: bool,
    /// Brings a deleted activity back.
    pub undo: Option<String>,
    /// A goal or a badge.
    pub cheer: bool,
    pub number: u32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct App {
    pub profile: Signal<Profile>,
    pub activities: Signal<Vec<Activity>>,
    pub story: Signal<StoryProgress>,
    /// The open screens; the first is a tab.
    pub path: Signal<Vec<Screen>>,
    /// The run of the moment, or nothing.
    pub live: Signal<Option<Status>>,
    pub link: Signal<Option<Link>>,
    /// The activity that has just come in. Its page asks how it was.
    pub fresh: Signal<Option<String>>,
    pub toast: Signal<Option<Toast>>,
    pub insets: Signal<system::Insets>,
    pub phone: Signal<system::Phone>,
    /// The app is in front.
    pub awake: Signal<bool>,
    /// A start was asked for with one touch, at this moment. The countdown is on the screen.
    pub starting: Signal<Option<Instant>>,
    /// The start page is open for a sport that needs the position.
    pub seeking: Signal<bool>,
    /// To how many metres the position is known before a start.
    pub located: Signal<Option<f64>>,
    pub sample: Signal<bool>,
    pub days: Signal<BTreeMap<NaiveDate, Day>>,
    pub origins: Signal<Vec<(String, i64)>>,
    /// Counts up when the values of the days, the nights or the sources may have changed.
    pub news: Signal<u32>,
    /// The number of the last request to read them again.
    turn: Signal<u32>,
    /// Answers of the system to the last request for permissions.
    pub asked: Signal<system::Asked>,
    pub found: Signal<Vec<system::Found>>,
    /// Which scales, cuffs and meters are connected.
    pub linked: Signal<Vec<String>>,
    pub early: crate::screens::wrist::Early,
    pub measured: Signal<paceborne_device::Results>,
    /// Health Connect is being read.
    pub reading: Signal<bool>,
    store: Signal<Rc<RefCell<Store>>>,
    dir: Signal<PathBuf>,
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn year() -> i32 {
    today().year()
}

/// Midnight where the device is.
pub fn midnight(date: NaiveDate) -> i64 {
    let naive = date.and_hms_opt(0, 0, 0).unwrap_or_default();
    // Where the clock jumps at midnight the day begins an hour later.
    let local = Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&(naive + chrono::Duration::hours(1))).earliest());
    local.map_or_else(|| naive.and_utc().timestamp_millis(), |t| t.timestamp_millis())
}

/// The clock where an activity was recorded.
pub fn local(ms: i64, offset_min: i32) -> DateTime<FixedOffset> {
    let zone = FixedOffset::east_opt(offset_min * 60).unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
    Utc.timestamp_millis_opt(ms).single().unwrap_or_default().with_timezone(&zone)
}

/// The day of a moment on the clock of this device.
pub fn local_day(ms: i64) -> NaiveDate {
    DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&Local).date_naive()
}

/// `14:05` on the clock of this device.
pub fn clock(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&Local).format("%H:%M").to_string()
}

pub fn date_of(a: &Activity) -> NaiveDate {
    local(a.start_ms, a.offset_min).date_naive()
}

/// `Today`, `Yesterday`, `Tuesday`, `12 March`, and `12 March 2024` once the day could be taken for another year's.
pub fn day_name(date: NaiveDate) -> String {
    let now = today();
    match (now - date).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => date.said("%A"),
        -60..=300 => date.said("%-d %B"),
        _ => date.said("%-d %B %Y"),
    }
}

/// Monday of the week.
pub fn week_of(date: NaiveDate) -> NaiveDate {
    date - Days::new(u64::from(date.weekday().num_days_from_monday()))
}

/// `just now`, `12 min ago`, `3 h ago`, `yesterday`.
pub fn ago(ms: i64) -> String {
    let minutes = (paceborne_tracker::link::now_ms() - ms) / 60_000;
    match minutes {
        ..=1 => t("just now").into(),
        2..=59 => say!("{minutes} min ago"),
        60..=1439 => say!("{} h ago", minutes / 60),
        1440..=2879 => t("yesterday").into(),
        _ => say!("{} days ago", minutes / 1440),
    }
}

fn read_day(store: &Store, date: NaiveDate, order: &[String]) -> Day {
    let (from, to) = (midnight(date), midnight(date + Days::new(1)));
    let readings = store.readings(from, to).unwrap_or_default();
    let sleeps = store.sleeps(from, to).unwrap_or_default();
    Day::new(&readings, &sleeps, from, to, order)
}

/// What the first page needs. It is read by a thread of its own, while the system makes the window.
struct First {
    dir: PathBuf,
    store: Store,
    profile: Profile,
    activities: Vec<Activity>,
    story: StoryProgress,
    origins: Vec<(String, i64)>,
    day: (NaiveDate, Day),
}

type Reading = std::thread::JoinHandle<Result<First, String>>;

static FIRST: std::sync::Mutex<Option<Reading>> = std::sync::Mutex::new(None);

impl First {
    fn read(dir: PathBuf, options: &Options, look: impl FnOnce(Look)) -> Result<First, String> {
        let store = if options.sample {
            system::speak(options.language.as_deref().unwrap_or_default());
            let mut store = Store::in_memory().map_err(|e| e.to_string())?;
            crate::sim::fill(&mut store).map_err(|e| e.to_string())?;
            store
        } else {
            paceborne_store::people::settle(&dir).map_err(|e| e.to_string())?;
            Store::open(&dir).map_err(|e| e.to_string())?
        };
        let mut profile = store.profile().map_err(|e| e.to_string())?;
        if let Some(theme) = options.theme {
            profile.theme = theme;
        }
        if let Some(language) = &options.language {
            profile.language.clone_from(language);
        }
        system::speak(&profile.language);
        look(Look { theme: profile.theme, open: !options.sample && profile.welcomed && !profile.lock });
        let now = today();
        Ok(First {
            activities: store.activities().map_err(|e| e.to_string())?,
            story: store.story().map_err(|e| e.to_string())?,
            origins: store.origins_since(midnight(now - Days::new(3))).unwrap_or_default(),
            day: (now, read_day(&store, now, &profile.origins)),
            dir,
            store,
            profile,
        })
    }

    fn take(options: &Options) -> Result<First, String> {
        let reading = FIRST.lock().ok().and_then(|mut f| f.take());
        match reading.map(std::thread::JoinHandle::join) {
            Some(Ok(first)) => first,
            _ => First::read(options.data_dir.clone().unwrap_or_else(system::data_dir), options, |_| ()),
        }
    }
}

/// What the window has to know before the first page.
#[derive(Default)]
pub struct Look {
    pub theme: Theme,
    /// Whether the last page may be shown again: nobody has to unlock the app first.
    pub open: bool,
}

/// Begins to read the data for the first page and tells its look.
pub fn read_first(options: &Options) -> Look {
    let (send, look) = std::sync::mpsc::channel();
    let (dir, of) = (options.data_dir.clone().unwrap_or_else(system::data_dir), options.clone());
    let thread = std::thread::Builder::new().name("first".into()).spawn(move || {
        let first = First::read(dir, &of, |look| {
            let _ = send.send(look);
        });
        crate::marks::mark("data read");
        first
    });
    if let (Ok(thread), Ok(mut first)) = (thread, FIRST.lock()) {
        *first = Some(thread);
    }
    // Without an answer the data could not be opened, and the first page says why.
    look.recv().unwrap_or(Look { theme: options.theme.unwrap_or_default(), open: false })
}

impl App {
    /// Takes the data as it was read while the window was made.
    pub fn create(options: &Options) -> Result<App, String> {
        let first = First::take(options)?;
        let First { dir, store, profile, activities, story, origins, day } = first;
        // "activity:newest" is for tests and pictures, where the number is not known before.
        let newest = activities.first().map_or("", |a| a.id.as_str());
        let screen = options.screen.as_deref().and_then(|s| Screen::from_name(&s.replace("newest", newest)));
        let mut path = vec![Screen::Today];
        match screen {
            Some(tab) if Screen::TABS.contains(&tab) => path[0] = tab,
            Some(other) => path.push(other),
            None => {}
        }
        let app = App {
            activities: Signal::new(activities),
            story: Signal::new(story),
            profile: Signal::new(profile),
            path: Signal::new(path),
            live: Signal::new(None),
            link: Signal::new(None),
            fresh: Signal::new(None),
            toast: Signal::new(None),
            insets: Signal::new(if options.sample { system::Insets::default() } else { system::Insets::kept(&dir) }),
            phone: Signal::new(system::phone()),
            awake: Signal::new(true),
            starting: Signal::new(None),
            seeking: Signal::new(false),
            located: Signal::new(None),
            sample: Signal::new(options.sample),
            days: Signal::new([day].into()),
            origins: Signal::new(origins),
            news: Signal::new(0),
            turn: Signal::new(0),
            asked: Signal::new(system::Asked::default()),
            found: Signal::new(Vec::new()),
            linked: Signal::new(Vec::new()),
            early: crate::screens::wrist::Early::new(),
            measured: Signal::new(paceborne_device::Results::default()),
            reading: Signal::new(false),
            store: Signal::new(Rc::new(RefCell::new(store))),
            dir: Signal::new(dir),
        };
        Ok(app)
    }

    pub fn dir(self) -> PathBuf {
        self.dir.peek().clone()
    }

    pub fn store(self) -> Rc<RefCell<Store>> {
        self.store.peek().clone()
    }

    pub fn screen(self) -> Screen {
        self.path.read().last().cloned().unwrap_or(Screen::Today)
    }

    pub fn tab(self) -> Screen {
        self.path.read().first().cloned().unwrap_or(Screen::Today)
    }

    /// Opens a screen over the present one, or a tab from its start.
    pub fn open(mut self, screen: Screen) {
        if Screen::TABS.contains(&screen) {
            self.path.set(vec![screen]);
            forget_views(0);
            document::eval("window.tops = [];");
        } else if self.path.peek().last() != Some(&screen) {
            document::eval("(window.tops ||= []).push(document.querySelector('.page')?.scrollTop || 0);");
            forget_views(self.path.peek().len());
            self.path.write().push(screen);
        }
        scroll_up();
    }

    /// Puts another screen in the place of the present one.
    pub fn replace(mut self, screen: Screen) {
        let mut path = self.path.peek().clone();
        path.pop();
        // Nobody who has finished wants to go back to the start.
        while matches!(path.last(), Some(Screen::Start(_))) {
            path.pop();
        }
        if path.is_empty() {
            path.push(Screen::Today);
        }
        forget_views(path.len());
        path.push(screen);
        self.path.set(path);
        scroll_up();
    }

    /// False when there is nothing to go back to.
    pub fn back(mut self) -> bool {
        // Back during the countdown means: not now.
        if self.starting.peek().is_some() {
            self.starting.set(None);
            return true;
        }
        if self.path.peek().len() > 1 {
            self.path.write().pop();
            scroll_back();
            return true;
        }
        if self.path.peek()[0] != Screen::Today {
            self.path.set(vec![Screen::Today]);
            scroll_up();
            return true;
        }
        false
    }

    pub fn say(mut self, text: impl Into<String>) {
        self.toast(text.into(), false, None);
    }

    pub fn warn(mut self, text: impl Into<String>) {
        self.toast(text.into(), true, None);
    }

    /// Says that a goal is reached.
    pub fn cheer(mut self, text: impl Into<String>) {
        self.toast(text.into(), false, None);
        if let Some(toast) = self.toast.write().as_mut() {
            toast.cheer = true;
        }
    }

    pub fn toast(&mut self, text: String, bad: bool, undo: Option<String>) {
        let number = self.toast.peek().as_ref().map_or(0, |t| t.number) + 1;
        self.toast.set(Some(Toast { text, bad, undo, cheer: false, number }));
    }

    /// Changes the profile and keeps it.
    pub fn set(mut self, change: impl FnOnce(&mut Profile)) {
        change(&mut self.profile.write());
        let saved = self.store().borrow().put("profile", &*self.profile.peek());
        if saved.is_err() {
            self.warn("The change could not be saved. Is the storage full?");
        }
    }

    pub fn set_story(mut self, change: impl FnOnce(&mut StoryProgress)) {
        change(&mut self.story.write());
        if self.store().borrow().put("story", &*self.story.peek()).is_err() {
            self.warn("The change could not be saved. Is the storage full?");
        }
    }

    /// Does something with the data away from the screen. Only the made-up data, which is in memory, is used in place.
    pub async fn aside<T: Send + 'static>(self, work: impl FnOnce(&mut Store) -> T + Send + 'static) -> Option<T> {
        if *self.sample.peek() {
            return Some(work(&mut self.store().borrow_mut()));
        }
        let dir = self.dir();
        let (send, answer) = tokio::sync::oneshot::channel();
        let run = move || {
            let _one = paceborne_store::people::stay();
            if let Ok(mut store) = Store::open(&dir) {
                let _ = send.send(work(&mut store));
            }
        };
        std::thread::Builder::new().name("aside".into()).spawn(run).ok()?;
        answer.await.ok()
    }

    /// What can wait until the first page is there.
    pub async fn settle(mut self) {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        if *self.awake.peek() {
            crate::screens::connect::refresh(self);
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let origins = self.aside(|store| store.origins().unwrap_or_default()).await;
        if let Some(origins) = origins.filter(|o| *self.origins.peek() != *o) {
            self.origins.set(origins);
        }
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        // What was deleted a month ago is forgotten now.
        self.aside(|store| store.purge(now_ms() - crate::screens::edit::BIN_DAYS * 86_400_000)).await;
    }

    /// Reads again what another process may have written. The values of the days follow a moment
    /// later, and what is on the screen stays there until then.
    pub fn reload(mut self) {
        let store = self.store();
        let store = store.borrow();
        if let (Ok(activities), Ok(story), Ok(profile)) = (store.activities(), store.story(), store.profile()) {
            if *self.activities.peek() != activities {
                self.activities.set(activities);
            }
            if *self.story.peek() != story {
                self.story.set(story);
            }
            if *self.profile.peek() != profile {
                self.profile.set(profile);
            }
        }
        let turn = *self.turn.peek() + 1;
        self.turn.set(turn);
        let mut dates: Vec<NaiveDate> = self.days.peek().keys().copied().collect();
        if !dates.contains(&today()) {
            dates.push(today());
        }
        let order = self.profile.peek().origins.clone();
        spawn_forever(async move {
            let read = self.aside(move |store| {
                let days = dates.into_iter().map(|date| (date, read_day(store, date, &order))).collect();
                (store.origins().unwrap_or_default(), days)
            });
            let Some((origins, days)) = read.await else { return };
            if *self.turn.peek() == turn {
                self.origins.set(origins);
                self.days.set(days);
                *self.news.write() += 1;
            }
        });
    }

    pub fn activity(self, id: &str) -> Option<Activity> {
        self.activities.read().iter().find(|a| a.id == id).cloned()
    }

    pub fn save_activity(mut self, activity: Activity) {
        if self.store().borrow().save(&activity, None).is_err() {
            return self.warn("The change could not be saved. Is the storage full?");
        }
        if let Some(old) = self.activities.write().iter_mut().find(|a| a.id == activity.id) {
            *old = activity;
        }
    }

    pub fn delete_activity(mut self, id: &str) {
        if self.store().borrow().delete(id, now_ms()).is_ok() {
            self.activities.write().retain(|a| a.id != id);
            self.toast("Activity deleted".into(), false, Some(id.into()));
        }
    }

    /// Takes back a deletion or a change, see `Store::bring_back`.
    pub fn undo(mut self, id: &str) {
        if crate::screens::daily::restore(&mut self.store().borrow_mut(), id) {
            self.toast.set(None);
            return self.reload();
        }
        let back = self.store().borrow_mut().bring_back(id).unwrap_or_default();
        self.toast.set(None);
        let Some(first) = back.first() else {
            return self.warn("The original is no longer there.");
        };
        self.reload();
        let gone = Screen::Activity(id.into());
        for screen in self.path.write().iter_mut().filter(|s| **s == gone) {
            *screen = Screen::Activity(first.clone());
        }
    }

    /// What is known about a day, read once.
    pub fn day(self, date: NaiveDate) -> Day {
        if let Some(day) = self.days.read().get(&date) {
            return day.clone();
        }
        let day = read_day(&self.store().borrow(), date, &self.profile.read().origins);
        let mut days = self.days;
        // Written outside of the drawing of the screen, which must not change what it reads.
        let copy = day.clone();
        spawn(async move {
            days.write().insert(date, copy);
        });
        day
    }

    pub fn has_health(self) -> bool {
        !self.origins.read().is_empty()
    }

    /// The sports to offer first.
    pub fn sports(self) -> Vec<Sport> {
        let mut out = vec![self.profile.read().last_sport];
        for s in paceborne_store::favourites(&self.activities.read()).into_iter().chain([
            Sport::Run,
            Sport::Walk,
            Sport::Ride,
            Sport::Hike,
            Sport::Treadmill,
        ]) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out.truncate(6);
        out
    }
}

/// By the depth of the page and the name of the value.
type Views = HashMap<(usize, &'static str), Rc<dyn Any>>;

thread_local! {
    static VIEWS: RefCell<Views> = RefCell::default();
}

/// Drops what was chosen on screens that are this deep in the path or deeper.
fn forget_views(depth: usize) {
    VIEWS.with_borrow_mut(|v| v.retain(|(at, _), _| *at < depth));
}

/// A signal for what is chosen on a page: a filter, a span, an open row. It is still there after
/// a look at a screen opened from the page, and starts afresh when the page is opened again.
pub fn use_view<T: Clone + 'static>(name: &'static str, first: impl FnOnce() -> T) -> Signal<T> {
    let app = use_context::<App>();
    let key = use_hook(|| (app.path.peek().len().saturating_sub(1), name));
    let kept = move || VIEWS.with_borrow(|v| v.get(&key).and_then(|v| v.downcast_ref::<T>().cloned()));
    let signal = use_signal(|| kept().unwrap_or_else(first));
    use_effect(move || {
        let now = signal.read().clone();
        VIEWS.with_borrow_mut(|v| v.insert(key, Rc::new(now)));
    });
    signal
}

pub fn scroll_up() {
    document::eval("window.backTo = null; document.querySelector('.page')?.scrollTo(0, 0);");
}

/// To where the screen below was left. A few frames long, because its content comes a moment later.
fn scroll_back() {
    document::eval(
        "const way = window.backTo = { top: (window.tops || []).pop() || 0, left: 8 };
        const go = () => {
            if (window.backTo !== way) return;
            document.querySelector('.page')?.scrollTo(0, way.top);
            if (way.left--) requestAnimationFrame(go);
        };
        go();",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_opened_again_starts_afresh_but_the_ones_below_keep_their_view() {
        VIEWS.with_borrow_mut(|v| {
            for at in 0..3 {
                v.insert((at, "span"), Rc::new(at));
            }
        });
        forget_views(2);
        assert!(VIEWS.with_borrow(|v| v.contains_key(&(1, "span")) && !v.contains_key(&(2, "span"))));
        forget_views(0);
        assert!(VIEWS.with_borrow(HashMap::is_empty));
    }

    #[test]
    fn weeks_begin_on_monday() {
        let date = |s: &str| s.parse::<NaiveDate>().unwrap();
        assert_eq!(week_of(date("2026-12-27")), date("2026-12-21"));
        assert_eq!(week_of(date("2026-12-21")), date("2026-12-21"));
    }

    #[test]
    fn screens_have_names_for_the_command_line() {
        for name in [
            "today",
            "settings",
            "voices",
            "music",
            "mission:s01m01",
            "kind:steps",
            "connect",
            "daily:stress",
            "daily:explain:stress",
        ] {
            assert!(Screen::from_name(name).is_some(), "{name}");
        }
        assert!(Screen::from_name("nowhere").is_none());
    }
}
