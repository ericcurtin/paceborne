// SPDX-License-Identifier: Apache-2.0
//! Says in the log of an Android phone how far the start has come. `cargo xtask speed` reads it.

use dioxus::prelude::*;

pub fn mark(name: &str) {
    if crate::system::IS_ANDROID {
        log(&format!("mark: {name}"));
    }
}

#[cfg(target_os = "android")]
fn log(text: &str) {
    use std::ffi::{c_char, c_int, CString};
    #[link(name = "log")]
    extern "C" {
        fn __android_log_write(level: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    const INFO: c_int = 4;
    if let Ok(text) = CString::new(text) {
        // SAFETY: both texts end with a zero and live until the call is over.
        unsafe { __android_log_write(INFO, c"Paceborne".as_ptr(), text.as_ptr()) };
    }
}

#[cfg(not(target_os = "android"))]
fn log(_: &str) {}

/// Tells when the first page was drawn.
pub fn use_first_page() {
    use_future(|| async {
        if !crate::system::IS_ANDROID {
            return;
        }
        let mut drawn = document::eval(
            "requestAnimationFrame(() => setTimeout(() => dioxus.send(Math.round(performance.now())), 0));
             await new Promise(() => {});",
        );
        if let Ok(page) = drawn.recv::<u64>().await {
            mark(&format!("first page drawn, {page} ms after the page began"));
        }
    });
}
