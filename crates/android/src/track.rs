// SPDX-License-Identifier: Apache-2.0
//! The process of the recording. It has no screen and calls the same tracker as every platform.

use crate::safe;
use jni::{
    objects::{JByteArray, JClass, JShortArray, JString},
    sys::{jboolean, jdouble, jfloat, jint, jlong, jstring},
    JNIEnv,
};
use paceborne_core::{filter::Fix, geo::Pos, Command, Input, Phase};
use paceborne_session::Music;
use paceborne_store::profile::Headset;
use paceborne_tracker::{
    link::{now_ms, socket},
    steps::Paces,
    Device, DeviceState, Host, Launch, Order,
};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock, PoisonError,
    },
};

static HOST: Mutex<Option<Arc<Host>>> = Mutex::new(None);

fn host() -> Option<Arc<Host>> {
    HOST.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub(crate) fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

/// The notification shows no values.
static PLAIN: AtomicBool = AtomicBool::new(false);

/// What the button of the headset does in this run.
static HEADSET: Mutex<Headset> = Mutex::new(Headset::Music);

fn headset() -> Headset {
    *HEADSET.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes this the run that the screen talks to.
fn set(dir: &Path, host: Host) -> bool {
    static SERVED: OnceLock<bool> = OnceLock::new();
    let launch = Launch::read(dir).unwrap_or_default();
    PLAIN.store(launch.plain, Ordering::Relaxed);
    *HEADSET.lock().unwrap_or_else(PoisonError::into_inner) = launch.headset;
    let host = Arc::new(host);
    paceborne_app::sending::serve(dir, &host);
    *HOST.lock().unwrap_or_else(PoisonError::into_inner) = Some(host);
    SERVED.get_or_init(|| socket::serve(dir, self::host).is_ok());
    true
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_begin<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
) -> jboolean {
    let dir = text(&mut env, &dir);
    let begun = safe(false, || {
        let dir = Path::new(&dir);
        let Some(launch) = Launch::read(dir) else { return false };
        paceborne_app::glance::speak(dir);
        let ms = now_ms();
        let Ok(host) = Host::begin(dir, launch.plan, ms) else { return false };
        host.command(ms, Command::Start);
        set(dir, host)
    });
    jboolean::from(begun)
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_room(_: JNIEnv, _: JClass) -> jboolean {
    let free = safe(false, || host().is_none_or(|h| h.make_room(now_ms())));
    if free {
        *HOST.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
    jboolean::from(free)
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_resume<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
) -> jboolean {
    let dir = text(&mut env, &dir);
    let resumed = safe(false, || {
        let dir = Path::new(&dir);
        paceborne_app::glance::speak(dir);
        match Host::resume(dir) {
            Ok(Some(host)) => set(dir, host),
            _ => false,
        }
    });
    jboolean::from(resumed)
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_launch<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
) -> jstring {
    let dir = text(&mut env, &dir);
    let launch = Launch::read(Path::new(&dir)).unwrap_or_default();
    let own = launch.plan.cues.music != Music::None;
    // The plan itself is of no use to Kotlin and can be long.
    let json = serde_json::json!({
        "gps": launch.plan.settings.by_gps(),
        "devices": launch.devices,
        "other_sound": if own { serde_json::json!("own") } else { serde_json::json!(launch.other_sound) },
        "share_heart": launch.share_heart,
    });
    give(&mut env, &json.to_string())
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_unrecorded(mut env: JNIEnv, _: JClass) -> jstring {
    let lines = safe(Vec::new(), || host().map(|h| h.unrecorded()).unwrap_or_default());
    let json = serde_json::to_string(&lines).unwrap_or_else(|_| "[]".into());
    give(&mut env, &json)
}

pub(crate) fn give(env: &mut JNIEnv, text: &str) -> jstring {
    env.new_string(text).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_fix(
    _: JNIEnv,
    _: JClass,
    ms: jlong,
    lat: jdouble,
    lon: jdouble,
    alt: jdouble,
    accuracy: jfloat,
    speed: jfloat,
) {
    let fix = Fix {
        pos: Pos::new(lat, lon),
        alt: alt.is_finite().then_some(alt as f32),
        accuracy,
        speed: speed.is_finite().then_some(speed),
    };
    sensor(ms, Input::Fix(fix));
}

fn sensor(ms: i64, input: Input) {
    if let Some(host) = host() {
        safe((), || host.sensor(ms, input));
    }
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_steps(_: JNIEnv, _: JClass, count: jint) {
    sensor(now_ms(), Input::Steps(count.max(0) as u32));
}

/// The acceleration with its time, from a phone without a step sensor.
#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_moved(
    _: JNIEnv,
    _: JClass,
    nanos: jlong,
    x: jfloat,
    y: jfloat,
    z: jfloat,
) {
    static PACES: Mutex<Option<Paces>> = Mutex::new(None);
    let steps = safe(0, || {
        let mut paces = PACES.lock().unwrap_or_else(PoisonError::into_inner);
        paces.get_or_insert_with(Paces::default).feel(nanos as f64 / 1e9, [x, y, z].map(f64::from))
    });
    if steps > 0 {
        sensor(now_ms(), Input::Steps(steps));
    }
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_pressure(_: JNIEnv, _: JClass, hpa: jfloat) {
    sensor(now_ms(), Input::Pressure(hpa));
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_bytes<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    address: JString<'a>,
    characteristic: jint,
    value: JByteArray<'a>,
) {
    let address = text(&mut env, &address);
    let Ok(bytes) = env.convert_byte_array(&value) else { return };
    if let Some(host) = host() {
        safe((), || host.bytes(now_ms(), &address, characteristic as u16, &bytes));
    }
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_device<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    address: JString<'a>,
    name: JString<'a>,
    state: jint,
) {
    let (address, name) = (text(&mut env, &address), text(&mut env, &name));
    let state = match state {
        1 => DeviceState::Connected,
        2 => DeviceState::Lost,
        _ => DeviceState::Searching,
    };
    if let Some(host) = host() {
        safe((), || host.device(Device { address, name, state, battery: None }));
    }
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_command<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    name: JString<'a>,
) {
    let name = text(&mut env, &name);
    if let Some(times) = name.strip_prefix("press:") {
        if let (Some(host), Ok(times)) = (host(), times.parse()) {
            safe((), || host.pressed(now_ms(), times, headset()));
        }
        return;
    }
    let command = match name.as_str() {
        "pause" => Command::Pause,
        "resume" => Command::Resume,
        "lap" => Command::Lap,
        "finish" => Command::Finish,
        _ => return,
    };
    sensor(now_ms(), Input::Do(command));
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_tick(mut env: JNIEnv, _: JClass) -> jstring {
    let json = safe(String::from("{}"), || {
        let Some(host) = host() else { return "{}".into() };
        let ms = now_ms();
        let orders = host.tick(ms);
        if orders.contains(&Order::Close) {
            *HOST.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
        let mut note = host.note();
        if PLAIN.load(Ordering::Relaxed) {
            (note.title, note.text) = ("Paceborne".into(), String::new());
        }
        serde_json::json!({
            "orders": orders,
            "sound": host.wants_sound(),
            "button": host.wants_button(headset()),
            "heart": host.heart(),
            "title": note.title,
            "text": note.text,
            "phase": match note.phase { Phase::Paused | Phase::Resting => "paused", _ => "running" },
            // The notification counts by itself from here.
            "since": ms - (note.moving_s * 1000.0) as i64,
        })
        .to_string()
    });
    give(&mut env, &json)
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_fill(
    env: JNIEnv,
    _: JClass,
    buffer: JShortArray,
) -> jboolean {
    let Some(host) = host() else { return 0 };
    let length = env.get_array_length(&buffer).unwrap_or(0) as usize;
    let mut sound = vec![0i16; length];
    let more = safe(false, || host.fill(&mut sound));
    let _ = env.set_short_array_region(&buffer, 0, &sound);
    jboolean::from(more)
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_hold(_: JNIEnv, _: JClass, held: jboolean) {
    if let Some(host) = host() {
        host.hold(held != 0);
    }
}
