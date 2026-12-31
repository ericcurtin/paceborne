// SPDX-License-Identifier: Apache-2.0
//! The phone beside the bed. The screen writes the plan of the evening into a file, the process of
//! the night adds what it measured, and in the morning the app takes the file in.

use crate::{
    model::App,
    screens::daily::data::{now, FULL},
    system,
};
use chrono::{Local, NaiveDate, NaiveTime, TimeZone};
use paceborne_health::sleep::{
    alarm::Alarm,
    session::{Plan, Record},
};
use serde_json::json;
use std::path::Path;

pub const FILE: &str = "night.jsonl";

const MIN: i64 = 60_000;
/// Shorter than this it was only tried out.
const SHORT_MS: i64 = 20 * MIN;

/// The night in the file, if there is one.
pub(crate) fn read(dir: &Path) -> Option<Record> {
    Record::read(&std::fs::read_to_string(dir.join(FILE)).ok()?)
}

/// The next time that the clock shows this minute of the day.
fn next(minute: u32, now_ms: i64) -> Option<i64> {
    let clock = NaiveTime::from_hms_opt(minute / 60 % 24, minute % 60, 0)?;
    let today: NaiveDate = Local.timestamp_millis_opt(now_ms).earliest()?.date_naive();
    today
        .iter_days()
        .take(3)
        .filter_map(|d| Some(Local.from_local_datetime(&d.and_time(clock)).earliest()?.timestamp_millis()))
        .find(|at| *at > now_ms)
}

/// False when it could not begin, the reason is on the screen.
pub(crate) fn begin(app: App, alarm: Option<(u32, u32)>, sound: bool) -> bool {
    let (start_ms, offset_min) = now();
    let alarm =
        alarm.and_then(|(minute, window_min)| next(minute, start_ms).map(|at_ms| Alarm { at_ms, window_min }));
    let plan = Plan { start_ms, offset_min, alarm, sound };
    if std::fs::write(app.dir().join(FILE), plan.line()).is_err() {
        app.warn(FULL);
        return false;
    }
    tell("begin");
    true
}

pub(crate) fn tell(action: &str) {
    system::ask(json!({ "do": "night", "action": action }));
}

/// Keeps what a finished night has found. True when there was one.
pub(crate) fn take_in(app: App) -> bool {
    let path = app.dir().join(FILE);
    let Some(record) = read(&app.dir()) else { return false };
    let now_ms = now().0;
    if !record.may_go(now_ms) {
        let last = record.minutes.last().map_or(record.plan.start_ms, |m| m.start_ms + MIN);
        if system::IS_ANDROID && now_ms - last > 5 * MIN {
            tell("resume");
        }
        return false;
    }
    let room = record.room();
    if room.end_ms - room.start_ms >= SHORT_MS {
        let store = app.store();
        let mut store = store.borrow_mut();
        let slept = record.sleep().map_or(Ok(()), |s| store.add_sleep(&s));
        if slept.is_err() || store.keep(&room).is_err() {
            app.warn(FULL);
            return false;
        }
    }
    let _ = std::fs::remove_file(path);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alarm_is_the_next_time_of_that_clock() {
        let at = |d: u32, h: u32, m: u32| {
            Local.with_ymd_and_hms(2026, 6, d, h, m, 0).earliest().unwrap().timestamp_millis()
        };
        assert_eq!(next(6 * 60 + 30, at(3, 22, 40)), Some(at(4, 6, 30)));
        assert_eq!(next(6 * 60 + 30, at(4, 0, 10)), Some(at(4, 6, 30)));
        assert_eq!(next(6 * 60 + 30, at(4, 6, 30)), Some(at(5, 6, 30)));
    }
}
