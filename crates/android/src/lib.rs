// SPDX-License-Identifier: Apache-2.0
//! The library inside the Android package. It is loaded by three processes: the screen, the service
//! that records, and the one that measures a night.
#![cfg(target_os = "android")]

mod night;
mod screen;
mod track;

/// The web view starts the app by this name.
#[no_mangle]
pub extern "C" fn main() {
    paceborne_app::run();
}

/// A panic must not reach Kotlin. The thing that failed is left out instead.
fn safe<T>(or: T, f: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(or)
}
