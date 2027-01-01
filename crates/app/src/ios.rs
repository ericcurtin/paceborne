// SPDX-License-Identifier: Apache-2.0
//! Answers of an iPhone to what the app asks the system for, and its sensors during a recording.

use crate::{
    model::{midnight, today},
    shown::Shown,
    system::{self, data_dir, event, share_dir, LOCATION, NOTIFY, STEPS},
};
use chrono::Datelike as _;
use paceborne_apple::{ears, health, lock, notices, outside, place, print, sheets, sound, steps, wrist};
use paceborne_core::{Input, Phase};
use paceborne_desk::ble;
use paceborne_session::Music;
use paceborne_store::{profile::OtherSound, Profile, Store};
use paceborne_tracker::{link::now_ms, Host};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, PoisonError,
    },
};

const DAY: i64 = 86_400_000;
/// When the last read was, in the profile part of the store.
const LAST: &str = crate::screens::connect::LAST;

pub fn ask(what: &Value) -> Option<Value> {
    let text = |name: &str| what[name].as_str().unwrap_or_default();
    Some(match text("do") {
        "languages" => json!({ "all": paceborne_apple::languages() }),
        "phone" => json!({
            "gps": true, "location_on": place::is_on(), "steps": steps::is_there(), "battery_free": true,
            "notifications": notices::allowed() != Some(false), "bluetooth": true, "bluetooth_on": true,
        }),
        "permissions" => what["names"]
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .map(|n| (n.to_string(), Value::from(may(n))))
            .collect(),
        "request" => {
            let names = what["names"].as_array()?.iter().filter_map(|n| Some(n.as_str()?.to_string())).collect();
            request(names, Vec::new(), Vec::new());
            Value::Null
        }
        "pick" => {
            sheets::pick(|files| {
                event(&json!({ "picked": files }).to_string());
            });
            Value::Null
        }
        // The sheet of the system does both: it has a line "Save to Files".
        "share" | "save" => Value::Bool(sheets::share_file(&share_dir().join(Path::new(text("name")).file_name()?))),
        "share-text" => Value::Bool(sheets::share_text(text("text"))),
        "print" => {
            let name = text("name");
            let page = std::fs::read_to_string(share_dir().join(Path::new(name).file_name()?)).ok()?;
            Value::Bool(print::page(name.rsplit_once('.').map_or(name, |n| n.0), &page))
        }
        "remind" => {
            notices::plan(&planned(&what["list"]));
            Value::Null
        }
        "lock-state" => json!({ "secure": lock::is_secure() }),
        "unlock" => {
            lock::ask(|good| event(&json!({ "unlocked": good }).to_string()));
            Value::Null
        }
        "secure" => {
            lock::hide(what["on"].as_bool().unwrap_or(false));
            Value::Null
        }
        "app-settings" | "location-settings" | "bluetooth-settings" => {
            sheets::settings();
            Value::Null
        }
        "awake" => {
            sheets::stay_awake(what["on"].as_bool().unwrap_or(false));
            Value::Null
        }
        "symbol" => {
            let old = sheets::symbol().unwrap_or_else(|| "night".into());
            match text("name") {
                "" => json!({ "name": old }),
                new => {
                    if new != old {
                        sheets::set_symbol((new != "night").then_some(new));
                    }
                    json!({ "name": new })
                }
            }
        }
        "glance" => Value::Bool(crate::glance::json(&data_dir()).is_some_and(|json| outside::glance(&json))),
        "app-name" => json!({ "name": health::app_name(what["package"].as_str().unwrap_or_default()) }),
        "health-state" => json!({ "state": if health::is_there() { "ready" } else { "none" } }),
        "health-ask" => {
            health::ask(false, |result| match result {
                Ok(()) => read(),
                Err(why) => failed(&why),
            });
            Value::Null
        }
        "health-ask-write" => {
            health::ask(true, |_| ());
            Value::Null
        }
        "health-write" => {
            let what = what["activity"].clone();
            let _ = std::thread::Builder::new().name("give".into()).spawn(move || write(&what));
            Value::Null
        }
        "health-read" => {
            read();
            Value::Null
        }
        _ => return None,
    })
}

/// The reminders of the next weeks, the nearest first. What is over is left out by the system.
fn planned(list: &Value) -> Vec<notices::Notice> {
    let read = |r: &Value| {
        let text = |name: &str| Some(r[name].as_str()?.to_string());
        let day: chrono::NaiveDate = r["day"].as_str()?.parse().ok()?;
        Some(notices::Notice {
            year: day.year(),
            month: day.month(),
            day: day.day(),
            minute: r["minute"].as_u64()? as u32,
            title: text("title")?,
            text: text("text")?,
            open: text("open")?,
        })
    };
    let mut all: Vec<_> = list.as_array().into_iter().flatten().filter_map(read).collect();
    all.sort_by_key(|n| (n.year, n.month, n.day, n.minute));
    all
}

/// Follows what the system tells about the app itself. Has to be called before the app has started.
pub fn follow() {
    notices::listen(|open| event(&json!({ "open": open }).to_string()));
    notices::look(|| {
        if notices::allowed() == Some(false) {
            // Lets the app look again at what the phone allows.
            event(&json!({ "permissions": { "granted": [], "refused": [] } }).to_string());
        }
    });
    lock::follow(|in_front| {
        let tell = move || event(&json!({ "resumed": in_front }).to_string());
        if in_front {
            notices::look(tell);
        } else {
            tell();
        }
    });
}

fn may(permission: &str) -> bool {
    match permission {
        LOCATION => place::allowed() == Some(true),
        STEPS => steps::allowed() == Some(true),
        NOTIFY => notices::allowed() == Some(true),
        _ => false,
    }
}

/// One question after the other, and one event at the end.
fn request(mut left: Vec<String>, granted: Vec<String>, refused: Vec<String>) {
    let Some(name) = left.pop() else {
        event(&json!({ "permissions": { "granted": granted, "refused": refused } }).to_string());
        return;
    };
    let next = {
        let name = name.clone();
        move |good: bool| {
            let (mut granted, mut refused) = (granted.clone(), refused.clone());
            if good { &mut granted } else { &mut refused }.push(name.clone());
            request(left.clone(), granted, refused);
        }
    };
    match name.as_str() {
        LOCATION => place::ask(next),
        STEPS => steps::ask(next),
        NOTIFY => notices::ask(next),
        _ => next(false),
    }
}

fn failed(why: &str) {
    event(&json!({ "health_read": { "count": 0, "failed": [{ "kind": "all", "why": why }] } }).to_string());
}

/// Two years the first time, and then a week more than what is new: a watch may hand in old values late.
fn read() {
    let work = || {
        let Ok(mut store) = Store::open(&data_dir()) else { return failed("the data could not be opened") };
        let last = store.get::<i64>(LAST).ok();
        let now = now_ms();
        let days = last.filter(|l| *l > 0).map_or(730, |l| (now - l) / DAY + 7).clamp(7, 730);
        // From noon to noon, so that no night is cut in two.
        let since = midnight(today()) - days * DAY + DAY / 2;
        let read = health::read(since, |batch| store.save_batch(&batch).is_ok());
        if read.count > 0 {
            let _ = store.put(LAST, &now);
        }
        let failed: Vec<Value> = read.failed.iter().map(|(kind, why)| json!({ "kind": kind, "why": why })).collect();
        event(&json!({ "health_read": { "count": read.count, "failed": failed } }).to_string());
    };
    let _ = std::thread::Builder::new().name("health".into()).spawn(work);
}

/// Gives one recording or one weight to the store.
fn write(what: &Value) {
    let id = what["id"].as_str().unwrap_or_default();
    let moment = |name: &str| what[name].as_i64().unwrap_or(0);
    let done = match what["kilograms"].as_f64() {
        Some(kilograms) => health::write_weight(id, moment("start"), kilograms),
        None => health::write_workout(&health::Workout {
            id: id.into(),
            sport: what["sport"].as_u64().unwrap_or(3000),
            start_ms: moment("start"),
            end_ms: moment("end"),
            meters: what["meters"].as_f64().unwrap_or(0.0),
            route: serde_json::from_value(what["route"].clone()).unwrap_or_default(),
        }),
    };
    let mut result = json!({ "id": id });
    if let Err(why) = done {
        result["error"] = why.into();
        // The store is closed while the phone is locked, for example.
        result["again"] = true.into();
    }
    event(&json!({ "health_written": result }).to_string());
}

static OTHERS: Mutex<sound::Others> = Mutex::new(sound::Others::Lower);

static PLAIN: AtomicBool = AtomicBool::new(false);

/// What music does while a voice speaks, and whether the lock screen tells values.
pub fn choose(profile: &Profile) {
    PLAIN.store(profile.plain_notices, Ordering::Relaxed);
    *OTHERS.lock().unwrap_or_else(PoisonError::into_inner) = match profile.other_sound {
        // Two kinds of music at once help nobody.
        _ if profile.cues.music != Music::None => sound::Others::Pause,
        OtherSound::Lower => sound::Others::Lower,
        OtherSound::Pause => sound::Others::Pause,
        OtherSound::Mix => sound::Others::Mix,
    };
}

/// Called each second with whether there is something to hear.
pub fn sound(before: &mut bool, on: bool) {
    if on && !*before {
        sound::begin(*OTHERS.lock().unwrap_or_else(PoisonError::into_inner));
    } else if !on && *before {
        sound::end();
    }
    *before = on;
}

/// The recording on the lock screen, told once a second.
pub fn show(shown: &mut Shown, host: &Host, ms: i64) {
    let note = host.note();
    let runs = !matches!(note.phase, Phase::Paused | Phase::Resting);
    let (title, text) =
        if PLAIN.load(Ordering::Relaxed) { ("Paceborne".to_string(), String::new()) } else { (note.title, note.text) };
    if shown.is_new(&title, &text, runs, note.moving_s, ms) {
        let since = ms as f64 / 1000.0 - note.moving_s;
        outside::run(&title, &text, note.moving_s as i64, if runs { since } else { 0.0 });
    }
}

/// Shows the watch among the sensors nearby when our app is on it, and the earphones when the system can
/// ask them. It does not tell which earphones there are.
pub fn find() {
    if ears::is_there() {
        let name = "Earphones with a heart sensor";
        let device = json!({ "address": ears::ADDRESS, "name": name, "signal": 0, "services": [0x180D] });
        event(&json!({ "device": device }).to_string());
    }
    static FOUND: Mutex<Option<wrist::Listening>> = Mutex::new(None);
    let listening = wrist::listen(|news| {
        if let wrist::News::State { installed: true, .. } = news {
            let device = json!({ "address": wrist::ADDRESS, "name": "Apple Watch", "signal": 0, "services": [0x180D] });
            event(&json!({ "device": device }).to_string());
        }
    });
    *FOUND.lock().unwrap_or_else(PoisonError::into_inner) = Some(listening);
}

/// Listens to the watch when it is among the addresses, and gives back the others.
pub fn watch(
    mut addresses: Vec<String>,
    tell: impl Fn(&str, ble::News) + Send + Sync + 'static,
) -> (Vec<String>, Option<wrist::Listening>) {
    let all = addresses.len();
    addresses.retain(|a| a != wrist::ADDRESS);
    if addresses.len() == all {
        return (addresses, None);
    }
    let was_open = Mutex::new(None);
    let listening = wrist::listen(move |news| match news {
        wrist::News::Value(number, bytes) => tell(wrist::ADDRESS, ble::News::Value(number, bytes.to_vec())),
        wrist::News::State { open, .. } => {
            let before = was_open.lock().unwrap_or_else(PoisonError::into_inner).replace(open);
            if before != Some(open) {
                tell(
                    wrist::ADDRESS,
                    match (open, before) {
                        (true, _) => ble::News::Connected,
                        (false, Some(_)) => ble::News::Lost,
                        (false, None) => ble::News::Searching,
                    },
                );
            }
        }
    });
    (addresses, Some(listening))
}

/// Listens to the earphones when they are among the addresses, and gives back the others.
pub fn ears(
    mut addresses: Vec<String>,
    tell: impl Fn(&str, ble::News) + Send + Sync + 'static,
) -> (Vec<String>, Option<ears::Hearing>) {
    let all = addresses.len();
    addresses.retain(|a| a != ears::ADDRESS);
    if addresses.len() == all {
        return (addresses, None);
    }
    tell(ears::ADDRESS, ble::News::Searching);
    let heard = AtomicBool::new(false);
    let hearing = ears::start(move |beats| {
        if !heard.swap(true, Ordering::Relaxed) {
            tell(ears::ADDRESS, ble::News::Connected);
        }
        // The flags of a heart-rate strap, and the beats in one byte.
        tell(ears::ADDRESS, ble::News::Value(0x2A37, vec![0, beats]));
    });
    (addresses, Some(hearing))
}

/// Position and steps of a recording. They stop when this is dropped.
pub struct Sensors {
    outdoor: bool,
    _steps: Option<steps::Steps>,
}

/// Has to be called on the main thread.
pub fn sensors(host: &Arc<Host>) -> Sensors {
    let sport = host.status().state.live.sport;
    let outdoor = host.uses_gps();
    if outdoor {
        let host = host.clone();
        place::start(move |ms, fix| {
            host.sensor(ms, Input::Fix(fix));
        });
    }
    let counts = sport.has_steps() && steps::is_there() && system::has(STEPS);
    let host = host.clone();
    let steps = counts.then(|| {
        steps::Steps::start(move |n| {
            host.sensor(now_ms(), Input::Steps(n));
        })
    });
    Sensors { outdoor, _steps: steps }
}

impl Drop for Sensors {
    fn drop(&mut self) {
        if self.outdoor {
            place::stop();
        }
    }
}
