// SPDX-License-Identifier: Apache-2.0
//! The recording on the lock screen and the numbers of the widgets. Only Swift reaches the
//! frameworks for them, so a small library of it lies beside the app. Systems that are too old for
//! it do not load it, and then nothing is shown.

use std::{
    ffi::{c_char, c_int, c_void, CString},
    sync::OnceLock,
};

const LIBRARY: &str = "Frameworks/PaceborneLive.framework/PaceborneLive";
const NOW: c_int = 2;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

struct Calls {
    run: extern "C" fn(*const c_char, *const c_char, i64, f64),
    end: extern "C" fn(),
    glance: extern "C" fn(*const c_char),
}

fn load() -> Option<Calls> {
    let path = std::env::current_exe().ok()?.parent()?.join(LIBRARY);
    let path = CString::new(path.to_str()?).ok()?;
    // SAFETY: the path ends with a zero, and the types are those in apple/phone/Live.swift.
    unsafe {
        let library = dlopen(path.as_ptr(), NOW);
        if library.is_null() {
            let why = dlerror();
            let why = if why.is_null() { "".into() } else { std::ffi::CStr::from_ptr(why).to_string_lossy() };
            eprintln!("Nothing outside of the app: {why}");
        }
        let find = |name: &std::ffi::CStr| {
            let found = if library.is_null() { library } else { dlsym(library, name.as_ptr()) };
            (!found.is_null()).then_some(found)
        };
        Some(Calls {
            run: std::mem::transmute::<*mut c_void, extern "C" fn(*const c_char, *const c_char, i64, f64)>(find(
                c"paceborne_run",
            )?),
            end: std::mem::transmute::<*mut c_void, extern "C" fn()>(find(c"paceborne_run_end")?),
            glance: std::mem::transmute::<*mut c_void, extern "C" fn(*const c_char)>(find(c"paceborne_glance")?),
        })
    }
}

fn calls() -> Option<&'static Calls> {
    static CALLS: OnceLock<Option<Calls>> = OnceLock::new();
    CALLS.get_or_init(load).as_ref()
}

/// `since` is where the clock began, in seconds since 1970, or 0 while it stands.
pub fn run(title: &str, text: &str, seconds: i64, since: f64) {
    if let (Some(calls), Ok(title), Ok(text)) = (calls(), CString::new(title), CString::new(text)) {
        (calls.run)(title.as_ptr(), text.as_ptr(), seconds, since);
    }
}

pub fn end() {
    if let Some(calls) = calls() {
        (calls.end)();
    }
}

pub fn glance(json: &str) -> bool {
    let (Some(calls), Ok(json)) = (calls(), CString::new(json)) else { return false };
    (calls.glance)(json.as_ptr());
    true
}
