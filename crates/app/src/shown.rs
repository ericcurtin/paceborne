// SPDX-License-Identifier: Apache-2.0
//! When the recording on the lock screen of an iPhone is drawn again. The system slows down an app
//! that asks for it each second.

/// The distance goes on this often, the clock counts by itself.
const TEXT_MS: i64 = 5000;
/// Without news for longer than two minutes the system calls it old.
const ALWAYS_MS: i64 = 60_000;

/// What stands there now.
#[derive(Debug, Default)]
pub struct Shown {
    at: Option<i64>,
    title: String,
    text: String,
    runs: bool,
    /// When the clock would have begun, in seconds.
    since: f64,
}

impl Shown {
    pub fn is_new(&mut self, title: &str, text: &str, runs: bool, moving_s: f64, ms: i64) -> bool {
        let since = ms as f64 / 1000.0 - moving_s;
        let old = self.at.map_or(i64::MAX, |at| ms - at);
        let new = title != self.title
            || runs != self.runs
            || (runs && (since - self.since).abs() > 1.5)
            || (text != self.text && old >= TEXT_MS)
            || old >= ALWAYS_MS;
        if new {
            *self = Shown { at: Some(ms), title: title.into(), text: text.into(), runs, since };
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_drawn_when_something_changes_and_not_each_second() {
        let mut shown = Shown::default();
        let drawn = (0..120).filter(|s| shown.is_new("Run", &format!("{s} m"), true, *s as f64, s * 1000)).count();
        assert_eq!(drawn, 24);
        // A break is shown at once, and the clock stands.
        assert!(shown.is_new("Paused", "119 m", false, 119.0, 120_000));
        assert_eq!((121..200).filter(|s| shown.is_new("Paused", "119 m", false, 119.0, s * 1000)).count(), 1);
        // Afterwards it begins again from another moment.
        assert!(shown.is_new("Run", "119 m", true, 119.0, 200_000));
        assert!(!shown.is_new("Run", "119 m", true, 120.0, 201_000));
        assert!(shown.is_new("Run", "119 m", true, 120.0, 203_000));
    }
}
