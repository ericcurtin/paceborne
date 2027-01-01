// SPDX-License-Identifier: Apache-2.0
//! The process of the night. What it measures goes to the end of a file, line by line. The process of
//! the screen takes the file in when the night is over.

use crate::{
    safe,
    track::{give, text},
};
use jni::{
    objects::{JClass, JShortArray, JString},
    sys::{jboolean, jfloat, jint, jlong, jstring},
    JNIEnv,
};
use paceborne_app::night::FILE;
use paceborne_health::sleep::session::Session;
use serde_json::json;
use std::{
    io::Write as _,
    path::Path,
    sync::{Mutex, PoisonError},
};

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn with<T>(or: T, f: impl FnOnce(&mut Session) -> T) -> T {
    let mut session = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
    match session.as_mut() {
        Some(s) => safe(or, || f(s)),
        None => or,
    }
}

fn write(dir: &str, lines: &str) {
    if lines.is_empty() {
        return;
    }
    // A full disk must not end the night: the alarm still has to ring.
    if let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(Path::new(dir).join(FILE)) {
        let _ = file.write_all(lines.as_bytes());
    }
}

/// Goes on with the night in the file. The screen wrote the plan of it there.
#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_nightStart<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
    ms: jlong,
) -> jstring {
    let dir = text(&mut env, &dir);
    let session = safe(None, || {
        let lines = std::fs::read_to_string(Path::new(&dir).join(FILE)).ok()?;
        Session::resume(&lines, ms)
    });
    let out = json!({ "ready": session.is_some(), "sound": session.as_ref().is_some_and(|s| s.plan().sound) });
    *SESSION.lock().unwrap_or_else(PoisonError::into_inner) = session;
    give(&mut env, &out.to_string())
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_nightMove(
    _: JNIEnv,
    _: JClass,
    ms: jlong,
    x: jfloat,
    y: jfloat,
    z: jfloat,
) {
    with((), |s| s.acceleration(ms, [x, y, z]));
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_nightLight(_: JNIEnv, _: JClass, ms: jlong, lux: jfloat) {
    with((), |s| s.light(ms, lux));
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_nightScreen(
    _: JNIEnv,
    _: JClass,
    ms: jlong,
    on: jboolean,
) {
    with((), |s| s.screen(ms, on != 0));
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_nightSound(
    env: JNIEnv,
    _: JClass,
    ms: jlong,
    samples: JShortArray,
    rate: jint,
) {
    let mut frame = vec![0i16; env.get_array_length(&samples).unwrap_or(0).max(0) as usize];
    if frame.is_empty() || env.get_short_array_region(&samples, 0, &mut frame).is_err() {
        return;
    }
    with((), |s| s.sound(ms, &frame, rate.max(1) as u32));
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_nightTick<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
    ms: jlong,
) -> jstring {
    let dir = text(&mut env, &dir);
    let out = with(json!({ "over": true }), |s| {
        let tick = s.tick(ms);
        write(&dir, &tick.text);
        json!({
            "over": tick.over,
            "alarm": s.next_alarm().unwrap_or(0),
            "ringing": s.is_ringing(ms),
            "rang": s.last_ring().unwrap_or(0),
        })
    });
    give(&mut env, &out.to_string())
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_nightSnooze<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
    ms: jlong,
) {
    let dir = text(&mut env, &dir);
    with((), |s| write(&dir, &s.snooze(ms)));
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_nightStop<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
    ms: jlong,
) {
    let dir = text(&mut env, &dir);
    with((), |s| write(&dir, &s.stop(ms)));
}
