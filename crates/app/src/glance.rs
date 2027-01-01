// SPDX-License-Identifier: Apache-2.0
//! The few numbers for the widgets on the home screen of a phone. They are written to a file, so
//! that a widget shows them without the app.

use crate::{
    model::{midnight, today, week_of, App},
    screens::{
        daily::data::{now, Daily},
        story::next_mission,
        today::active_week,
        training::Training,
    },
    system,
};
use chrono::{Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_core::units::{count, duration, Units};
use paceborne_diary::{water, Entry, Item};
use paceborne_health::{Day, Kind};
use paceborne_store::{Profile, Store};
use paceborne_words::{chosen, say, value, Lang};
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "glance.json";
/// One glass.
pub const GLASS_ML: f64 = 250.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Glance {
    pub day: NaiveDate,
    /// The clock when the health values were read.
    pub at: String,
    pub steps: Option<String>,
    /// Of 100.
    pub steps_part: u32,
    pub sleep: Option<String>,
    pub readiness: Option<String>,
    pub water: Option<String>,
    /// Active minutes of the week.
    pub week: String,
    pub week_part: u32,
    pub session: Option<Next>,
    pub mission: Option<Next>,
    /// The last sport, for the start button.
    pub sport: String,
    /// The one of the app, for what is written without it.
    pub language: String,
    /// The app is locked, so nothing personal is shown.
    pub locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Next {
    pub title: String,
    pub text: String,
    /// The name of the screen behind it.
    pub open: String,
}

fn part(value: f64, goal: f64) -> u32 {
    (value / goal.max(1.0) * 100.0).round().clamp(0.0, 100.0) as u32
}

fn clock() -> String {
    chrono::Local::now().format("%-H:%M").to_string()
}

impl Glance {
    /// Takes over what sensors, trackers and the diary say about today.
    fn measured(&mut self, day: &Day, drunk: f64, profile: &Profile) {
        let steps = day.get(Kind::Steps).map(|v| v.value);
        self.steps = steps.map(|s| value(&count(s.round() as i64)).into_owned());
        self.steps_part = steps.map_or(0, |s| part(s, f64::from(profile.goals.steps)));
        // Four values stand beside each other in a widget, so they are short.
        self.sleep = day.sleep.as_ref().map(|s| {
            let minutes = s.asleep().round() as i64;
            format!("{}:{:02} h", minutes / 60, minutes % 60)
        });
        let drunk = day.get(Kind::Water).map_or(drunk, |v| drunk.max(v.value * 1000.0));
        let scales = profile.scales(false);
        self.water = (drunk > 0.0).then(|| {
            if scales.weight == Units::Metric {
                say!("{} l", (drunk / 10.0).round() / 100.0)
            } else {
                say!("{:.0} oz", drunk / scales.drink_factor())
            }
        });
        self.at = clock();
    }

    /// With the lock on, a widget may start something but tells nothing.
    fn hide(self) -> Glance {
        Glance { day: self.day, sport: self.sport, language: self.language, locked: true, ..Glance::default() }
    }
}

fn read(dir: &Path) -> Option<Glance> {
    serde_json::from_slice(&std::fs::read(dir.join(FILE)).ok()?).ok()
}

/// The whole file, for a phone whose widgets cannot read it here.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub fn json(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join(FILE)).ok()
}

fn write(dir: &Path, glance: &Glance) -> std::io::Result<()> {
    let part = dir.join("glance.part");
    std::fs::write(&part, serde_json::to_vec(glance)?)?;
    std::fs::rename(part, dir.join(FILE))
}

/// Keeps the file true while the app runs.
pub fn follow(app: App, daily: Daily, training: Training) {
    if !system::IS_ANDROID && !system::IS_IPHONE {
        return;
    }
    use_effect(move || {
        // Read again when somebody comes back, because the day may be another one.
        let _ = app.awake.read();
        let glance = of(app, daily, training);
        if *app.sample.peek() || read(&app.dir()).is_some_and(|old| Glance { at: glance.at.clone(), ..old } == glance) {
            return;
        }
        if write(&app.dir(), &glance).is_ok() {
            system::act("glance");
        }
    });
}

fn of(app: App, daily: Daily, training: Training) -> Glance {
    let profile = app.profile.read();
    let now = today();
    let minutes = active_week(app, daily);
    let goal = f64::from(profile.goals.active_minutes_week);
    let mut out = Glance {
        day: now,
        sport: value(profile.last_sport.name()).into(),
        language: chosen().code().into(),
        week: say!("{minutes:.0} of {goal} min"),
        week_part: part(minutes, goal),
        ..Glance::default()
    };
    out.measured(&app.day(now), water::drunk(&daily.diary.read().entries, now), &profile);
    out.readiness =
        daily.known.read().as_ref().and_then(|k| k.readiness.get(&now)?.figure.value).map(|v| format!("{v:.0}"));
    let course = training.course.read();
    out.session = course.plan.as_ref().and_then(|p| p.on(now).find(|s| s.is_open())).map(|s| Next {
        title: value(s.kind.name()).into(),
        text: say!("Today, {}", duration(s.minutes * 60.0)),
        open: format!("training:session:{}", s.id),
    });
    out.mission = next_mission(&app.story.read()).map(|(m, _)| Next {
        title: m.title.clone(),
        text: say!("Mission, {} min", m.minutes),
        open: format!("mission:{}", m.id),
    });
    if profile.lock {
        out = out.hide();
    }
    out
}

/// Speaks as the app did when it was last open. For a process without a screen.
pub fn speak(dir: &Path) {
    paceborne_words::choose(Lang::of([&*read(dir).unwrap_or_default().language]));
}

/// Reads the numbers of today again without the screen, for example after a look into Health
/// Connect in the background. What needs more work stays from the last time the app was open.
pub fn refresh(dir: &Path) -> bool {
    let work = || -> Option<()> {
        let (store, old) = (Store::open(dir).ok()?, read(dir).unwrap_or_default());
        paceborne_words::choose(Lang::of([&*old.language]));
        write(dir, &again(&store, old)?).ok()
    };
    work().is_some()
}

fn again(store: &Store, old: Glance) -> Option<Glance> {
    let profile = store.profile().ok()?;
    let now = today();
    let mut new = if old.day == now {
        old
    } else {
        // Yesterday's readiness and session say nothing about today.
        let week = (week_of(old.day) == week_of(now)).then_some((old.week, old.week_part));
        let (week, week_part) = week.unwrap_or((say!("0 of {} min", profile.goals.active_minutes_week), 0));
        Glance {
            day: now,
            week,
            week_part,
            mission: old.mission,
            sport: old.sport,
            language: old.language,
            ..Glance::default()
        }
    };
    if profile.lock {
        return Some(new.hide());
    }
    let (from, to) = (midnight(now), midnight(now + Days::new(1)));
    let day = Day::new(&store.readings(from, to).ok()?, &store.sleeps(from, to).ok()?, from, to, &profile.origins);
    let entries = store.entries(&["water"], now, now).ok()?;
    new.locked = false;
    new.measured(&day, water::drunk(&entries, now), &profile);
    Some(new)
}

/// Writes down a glass of water from a widget.
pub fn drink(dir: &Path) -> bool {
    let (at_ms, offset_min) = now();
    let entry = Entry {
        id: paceborne_store::new_id(at_ms),
        at_ms,
        offset_min,
        note: String::new(),
        item: Item::Water(water::Drink { ml: GLASS_ML, what: water::What::Water }),
    };
    let saved = Store::open(dir).and_then(|mut s| s.save_entry(&entry)).is_ok();
    saved && refresh(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("paceborne-glance-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_glass_from_a_widget_is_in_the_diary_and_in_the_next_picture() {
        let dir = folder("drink");
        assert!(drink(&dir) && drink(&dir));
        let glance = read(&dir).unwrap();
        assert_eq!((glance.water.as_deref(), glance.day), (Some("0.5 l"), today()));
        // Nobody measured these, so they are not zero.
        assert_eq!((glance.steps, glance.sleep, glance.readiness), (None, None, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_day_forgets_the_old_one_and_a_lock_hides_all() {
        let store = Store::in_memory().unwrap();
        let old = Glance {
            day: today() - Days::new(9),
            steps: Some("9,000".into()),
            readiness: Some("80".into()),
            week: "140 of 150 min".into(),
            week_part: 93,
            sport: "Run".into(),
            ..Glance::default()
        };
        let new = again(&store, old.clone()).unwrap();
        assert_eq!((new.steps, new.readiness, new.week.as_str()), (None, None, "0 of 150 min"));
        store.put("profile", &Profile { lock: true, ..Profile::default() }).unwrap();
        let hidden = again(&store, old).unwrap();
        assert!(hidden.locked && hidden.week.is_empty() && hidden.sport == "Run");
    }
}
