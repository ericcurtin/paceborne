// SPDX-License-Identifier: Apache-2.0
//! Our own app on a watch. It sends the heart rate with the standard service and has a service of
//! its own next to it: the phone writes to `TELL` what the watch shows, the watch sends a wish with `WISH`.
//!
//! The long numbers are `0000fa5x-7d1c-4b8e-9c55-61d2b0c4a7e3`, and x is 0 for the service.

use crate::{Driver, Reading};
use serde::{Deserialize, Serialize};

pub const TELL: u16 = 0xFA51;
pub const WISH: u16 = 0xFA52;
/// Everything after the first 32 bits.
pub const TAIL: u128 = 0x7d1c_4b8e_9c55_61d2_b0c4_a7e3;
/// A message fits into one packet of every phone and watch.
pub const LONGEST: usize = 180;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Wish {
    /// The watch listens and wants to know how things are.
    Hello,
    Start,
    Pause,
    Resume,
    Lap,
    Finish,
    /// Show others where I am, or stop showing it.
    Show,
}

pub struct Wrist;

impl Driver for Wrist {
    fn characteristics(&self) -> &'static [u16] {
        &[WISH]
    }

    fn value(&mut self, _: u16, bytes: &[u8]) -> Vec<Reading> {
        let all = [Wish::Hello, Wish::Start, Wish::Pause, Wish::Resume, Wish::Lap, Wish::Finish, Wish::Show];
        let wish = match bytes {
            [n] => all.get(usize::from(*n)),
            _ => None,
        };
        wish.map(|w| Reading::Wish(*w)).into_iter().collect()
    }
}

/// The lines of a message, cut where a letter ends.
pub fn message(lines: &[&str]) -> Vec<u8> {
    let mut text = lines.join("\n");
    let mut end = text.len().min(LONGEST);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wishes_are_one_byte() {
        assert_eq!(Wrist.value(WISH, &[0]), [Reading::Wish(Wish::Hello)]);
        assert_eq!(Wrist.value(WISH, &[5]), [Reading::Wish(Wish::Finish)]);
        assert_eq!(Wrist.value(WISH, &[6]), [Reading::Wish(Wish::Show)]);
        assert!(Wrist.value(WISH, &[7]).is_empty() && Wrist.value(WISH, &[1, 0]).is_empty());
    }

    #[test]
    fn a_long_message_is_cut_between_letters() {
        let long = "\u{e9}".repeat(200);
        let bytes = message(&["running", &long]);
        assert_eq!(bytes.len(), 180);
        assert!(String::from_utf8(bytes).is_ok());
        assert_eq!(message(&["ready", "Run"]), b"ready\nRun");
        assert!(String::from_utf8(message(&[&format!("x{long}")])).is_ok());
    }
}
