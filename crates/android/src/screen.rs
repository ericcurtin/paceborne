// SPDX-License-Identifier: Apache-2.0
//! The process of the screen.

use crate::safe;
use jni::{
    objects::{GlobalRef, JByteArray, JClass, JString, JValue},
    sys::{jboolean, jint, jlong, jstring},
    JNIEnv, JavaVM,
};
use paceborne_health::counter::Look;
use paceborne_store::Store;
use std::{path::Path, sync::OnceLock};

static BRIDGE: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_attach<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
    bridge: JClass<'a>,
) {
    let dir = text(&mut env, &dir);
    if let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(bridge)) {
        let _ = BRIDGE.set((vm, class));
    }
    paceborne_app::system::attach(dir.into(), call);
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_event<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    json: JString<'a>,
) {
    let json = text(&mut env, &json);
    safe((), || paceborne_app::system::event(&json));
}

#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_health<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
    json: JString<'a>,
) -> jboolean {
    let (dir, json) = (text(&mut env, &dir), text(&mut env, &json));
    let stored = safe(false, || {
        let Ok(batch) = paceborne_health::connect::read(&json) else { return false };
        Store::open(Path::new(&dir)).and_then(|mut s| s.save_batch(&batch)).is_ok()
    });
    jboolean::from(stored)
}

/// What the step counter of the phone shows. True when there are new steps.
#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_counted<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
    at_ms: jlong,
    total: jlong,
    boot_ms: jlong,
    boots: jint,
) -> jboolean {
    let dir = text(&mut env, &dir);
    let look = Look { at_ms, total, boot_ms, boots: boots.into() };
    let new = safe(false, || {
        let dir = Path::new(&dir);
        Store::open(dir).and_then(|s| s.count_steps(dir, look)).unwrap_or(false)
    });
    jboolean::from(new)
}

/// Brings the numbers of the widgets up to date.
#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_glance<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
) -> jboolean {
    let dir = text(&mut env, &dir);
    jboolean::from(safe(false, || paceborne_app::glance::refresh(Path::new(&dir))))
}

/// Writes down a glass of water.
#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_drink<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    dir: JString<'a>,
) -> jboolean {
    let dir = text(&mut env, &dir);
    jboolean::from(safe(false, || paceborne_app::glance::drink(Path::new(&dir))))
}

/// The digits of the barcode in a picture of the camera.
#[no_mangle]
extern "system" fn Java_io_github_ericcurtin_paceborne_Native_barcode<'a>(
    env: JNIEnv<'a>,
    _: JClass<'a>,
    grey: JByteArray<'a>,
    width: jint,
    height: jint,
    stride: jint,
) -> jstring {
    let code = safe(None, || {
        let grey = env.convert_byte_array(&grey).ok()?;
        paceborne_app::system::barcode(&grey, [width, height, stride].map(|n| usize::try_from(n).unwrap_or(0)))
    });
    env.new_string(code.unwrap_or_default()).map_or(std::ptr::null_mut(), JString::into_raw)
}

/// Asks Kotlin for something. Both sides speak JSON.
fn call(ask: &str) -> Option<String> {
    let (vm, class) = BRIDGE.get()?;
    let mut env = vm.attach_current_thread().ok()?;
    let ask = env.new_string(ask).ok()?;
    // SAFETY: the reference was made from a class and lives as long as the process.
    let class: &JClass = <&JClass>::from(class.as_obj());
    let answer =
        env.call_static_method(class, "call", "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&ask)]);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
        return None;
    }
    let answer: JString = answer.ok()?.l().ok()?.into();
    let answer = env.get_string(&answer).ok()?;
    Some(answer.into())
}
