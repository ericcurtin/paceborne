// SPDX-License-Identifier: Apache-2.0
//! Thin glue to the frameworks of an iPhone. What the values mean is decided in other crates, which
//! run and are tested everywhere. On other systems this crate is empty.
#![cfg(target_os = "ios")]

pub mod ears;
pub mod health;
pub mod lock;
pub mod notices;
pub mod outside;
pub mod place;
pub mod print;
pub mod sheets;
pub mod sound;
pub mod steps;
pub mod wrist;

use objc2_foundation::{NSDate, NSLocale};

/// The languages of the phone, the most wanted first.
pub fn languages() -> Vec<String> {
    NSLocale::preferredLanguages().iter().map(|l| l.to_string()).collect()
}

fn ms(date: &NSDate) -> i64 {
    (date.timeIntervalSince1970() * 1000.0) as i64
}
