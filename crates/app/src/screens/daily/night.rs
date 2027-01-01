// SPDX-License-Identifier: Apache-2.0
//! The heart rate through a night or a day, the stages against the own month, and nights written by hand.

use super::{
    data::{now, Daily},
    diary::SaveButton,
    parts::{DayPick, Field, Why},
    scores::hours_text,
    sleep::{minute_of, time_field},
};
use crate::{
    model::{day_name, local, midnight, today, App, Screen},
    ui::{
        charts,
        icons::{Glyph, Icon},
        parts::{Sheet, Stat},
    },
};
use chrono::{Days, Local, NaiveDate, TimeZone as _, Timelike as _};
use dioxus::prelude::*;
use paceborne_health::{line::Line, peers, sleep::Night, Kind, Sleep, StageKind};
use paceborne_words::{rsx, say};

/// The name under which own entries are kept.
pub const OWN: &str = "paceborne";
const MINUTE: i64 = 60_000;
/// Nights that are needed for a mean of the stages.
const ENOUGH: usize = 7;

pub fn read(app: App, from_ms: i64, to_ms: i64, parts: usize) -> Line {
    let readings = app.store().borrow().readings_of(Kind::Heart, from_ms, to_ms).unwrap_or_default();
    Line::new(&readings, from_ms, to_ms, parts)
}

#[component]
fn HeartLine(
    line: Line,
    from_ms: i64,
    to_ms: i64,
    offset_min: i32,
    label: String,
    /// It shows the oxygen in per cent and not the heart rate.
    #[props(default)]
    oxygen: bool,
) -> Element {
    let at = |ms: i64| local(ms, offset_min).format("%H:%M").to_string();
    let (Some(low), Some(high)) = (line.lowest, line.highest) else { return rsx! {} };
    let (least, most) = if oxygen {
        ((low.1 / 5.0 - 0.1).floor() * 5.0, 100.0)
    } else {
        ((low.1 / 10.0).floor() * 10.0, (high.1 / 10.0).ceil() * 10.0)
    };
    let (unit, spoken, tone) = if oxygen { ("%", "per cent", "water") } else { ("bpm", "beats a minute", "heart") };
    rsx! {
        div { class: "heart-line",
            div { class: "heart-scale", "aria-hidden": "true", span { "{most:.0}" } span { "{least:.0}" } }
            charts::Line { values: line.values, label: "{label}, from {low.1:.0} to {high.1:.0} {spoken}", tone, low: least, high: most, height: 96, fill: false }
        }
        div { class: "chart-names", span { "{at(from_ms)}" } span { "{at(from_ms + (to_ms - from_ms) / 2)}" } span { "{at(to_ms)}" } }
        dl { class: "stats",
            Stat { name: "Lowest, at {at(low.0)}", value: "{low.1:.0}", unit }
            Stat { name: "Highest, at {at(high.0)}", value: "{high.1:.0}", unit }
        }
    }
}

/// The heart rate under the stages of a night.
#[component]
pub fn HeartNight(sleep: Sleep) -> Element {
    let app = use_context::<App>();
    let line = use_memo(use_reactive!(|sleep| {
        let _ = app.news.read();
        read(app, sleep.start_ms, sleep.end_ms, 100)
    }));
    let line = line.read().clone();
    if line.lowest.is_none() {
        return rsx! {
            section { class: "card", h2 { "Heart rate in the night" } p { class: "muted", "No source sent single heart rates for this night." } }
        };
    }
    rsx! {
        section { class: "card",
            h2 { "Heart rate in the night" }
            HeartLine { line: line.clone(), from_ms: sleep.start_ms, to_ms: sleep.end_ms, offset_min: sleep.offset_min, label: "Heart rate in the night" }
            p { class: "fine", "From {crate::system::origin_name(&line.origin)}. It usually falls through the night. A late meal, alcohol, hard training or an illness keep it up." }
        }
    }
}

/// The oxygen through a night, when a device sent more than the one value of the morning.
#[component]
pub fn OxygenNight(sleep: Sleep) -> Element {
    let app = use_context::<App>();
    let line = use_memo(use_reactive!(|sleep| {
        let _ = app.news.read();
        let readings = app.store().borrow().readings_of(Kind::Oxygen, sleep.start_ms, sleep.end_ms).unwrap_or_default();
        (readings.len() >= 12).then(|| Line::new(&readings, sleep.start_ms, sleep.end_ms, 60))
    }));
    let Some(line) = line.read().clone().filter(|l| l.lowest.is_some()) else { return rsx! {} };
    rsx! {
        section { class: "card",
            h2 { "Oxygen in the night" }
            HeartLine { line: line.clone(), from_ms: sleep.start_ms, to_ms: sleep.end_ms, offset_min: sleep.offset_min, label: "Oxygen in the night", oxygen: true }
            p { class: "fine", "From {crate::system::origin_name(&line.origin)}. Devices on the wrist or finger are often a few per cent off, and a single low value mostly comes from an arm that was lain on. This is no test for breathing that stops in sleep. If you snore loudly and are tired by day, ask a doctor." }
        }
    }
}

/// The heart rate over one day.
#[component]
pub fn HeartDay() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let (from_ms, to_ms) = (midnight(day), midnight(day + Days::new(1)));
    let line = use_memo(use_reactive!(|from_ms, to_ms| {
        let _ = app.news.read();
        read(app, from_ms, to_ms, 144)
    }));
    let line = line.read().clone();
    let offset_min = crate::system::offset_min();
    let beyond = daily.known.read().as_ref().and_then(|k| k.beyond).filter(|_| day == crate::model::today());
    let beyond = beyond.map(|b| {
        let since = local(b.from_ms, offset_min).format("%H:%M");
        let side = if b.high { "above" } else { "below" };
        say!(
            "At {since} it was {side} your limit for {} minutes while you were at rest, at about {:.0} bpm.",
            b.minutes(),
            b.bpm
        )
    });
    rsx! {
        DayPick { day: daily.day }
        section { class: "card",
            if line.lowest.is_some() {
                HeartLine { line: line.clone(), from_ms, to_ms, offset_min, label: "Heart rate of the day" }
                p { class: "fine", "From {crate::system::origin_name(&line.origin)}. Each place is the mean of ten minutes, so short peaks are lower than the highest value. It shows what has arrived, not your pulse now." }
                if let Some(text) = beyond { p { class: "note", "{text}" } }
            } else {
                p { class: "muted", "No source sent single heart rates for this day." }
            }
        }
    }
}

/// The stages of a night beside the mean of the thirty days before.
#[component]
pub fn StageCompare(night: Night, before: Vec<Night>) -> Element {
    let from = night.day - Days::new(30);
    let month: Vec<&Night> =
        before.iter().filter(|n| n.day >= from && n.day < night.day && n.sleep.has_stages()).collect();
    if !night.sleep.has_stages() {
        return rsx! {};
    }
    let part = |s: &Sleep, kind: StageKind| s.minutes(kind) / s.asleep().max(1.0) * 100.0;
    let mean = |kind: StageKind| month.iter().map(|n| part(&n.sleep, kind)).sum::<f64>() / month.len().max(1) as f64;
    rsx! {
        section { class: "card",
            h2 { "Stages against your month" }
            if month.len() < ENOUGH {
                p { class: "muted", "This needs {ENOUGH} nights with stages in the thirty days before. There are {month.len()}." }
            } else {
                table { class: "plain",
                    thead { tr { th { scope: "col", "Of the time asleep" } th { scope: "col", "This night" } th { scope: "col", "{month.len()} nights" } } }
                    tbody {
                        for (kind, name) in [(StageKind::Light, "Light"), (StageKind::Deep, "Deep"), (StageKind::Rem, "REM")] {
                            tr { key: "{name}", td { "{name}" } td { "{part(&night.sleep, kind):.0} %" } td { "{mean(kind):.0} %" } }
                        }
                    }
                }
                p { class: "fine", "Single nights differ a lot, and trackers mix stages up. Look at weeks, not at one night." }
            }
            Why { topic: "sleep-score" }
        }
    }
}

/// Deep, REM and awake as parts of the time from falling asleep to the last waking, the mean of some nights.
fn shares(nights: &[&Night]) -> Option<[f64; 3]> {
    let one = |n: &&Night| {
        let awake = n.awake_after()?;
        let whole = n.asleep() + awake;
        let part = |minutes: f64| minutes / whole * 100.0;
        (whole > 0.0)
            .then(|| [part(n.sleep.minutes(StageKind::Deep)), part(n.sleep.minutes(StageKind::Rem)), part(awake)])
    };
    let all: Vec<[f64; 3]> = nights.iter().filter_map(one).collect();
    let mean = |i: usize| all.iter().map(|s| s[i]).sum::<f64>() / all.len() as f64;
    (all.len() >= ENOUGH).then(|| [mean(0), mean(1), mean(2)])
}

/// The stages of the last month beside healthy people of the same age.
#[component]
pub fn StageAge(night: Night, before: Vec<Night>) -> Element {
    let app = use_context::<App>();
    let from = night.day - Days::new(30);
    let month: Vec<&Night> =
        before.iter().filter(|n| n.day > from && n.day <= night.day && n.sleep.has_stages()).collect();
    if month.is_empty() {
        return rsx! {};
    }
    let age = super::known::body(&app.profile.read(), today()).age;
    let mine = shares(&month);
    rsx! {
        section { class: "card",
            h2 { "Stages of people of your age" }
            match (age.map(|age| peers::stages(age as u32)), mine) {
                (None, _) => rsx! { p { class: "muted", "This needs your year of birth." } button { class: "button second small", onclick: move |_| app.open(Screen::Settings), "Enter it" } },
                (Some(None), _) => rsx! { p { class: "muted", "The study begins at 19 years." } },
                (_, None) => rsx! { p { class: "muted", "This needs {ENOUGH} nights with stages in thirty days. There are {month.len()}." } },
                (Some(Some(t)), Some(mine)) => rsx! {
                    table { class: "plain",
                        thead { tr { th { scope: "col", "Of the night" } th { scope: "col", "You, {month.len()} nights" } th { scope: "col", "Aged {t.ages}" } } }
                        tbody {
                            for (name, own, [middle, low, high]) in [("Deep", mine[0], t.deep), ("REM", mine[1], t.rem), ("Awake in between", mine[2], t.awake)] {
                                tr { key: "{name}", td { "{name}" } td { "{own:.0} %" } td { "{middle:.0} %" br {} small { class: "muted", "{low:.0} to {high:.0} %" } } }
                            }
                        }
                    }
                    p { class: "fine", "The middle of the group, and below it everybody from the lowest to the highest. They were measured with electrodes in a sleep laboratory; a tracker only guesses the stages, so a difference may come from the tracker." }
                },
            }
            Why { topic: "sleep-age", text: "Where these numbers come from" }
        }
    }
}

fn moment(day: NaiveDate, minute: u32) -> Option<i64> {
    let naive = day.and_hms_opt(minute / 60, minute % 60, 0)?;
    Local.from_local_datetime(&naive).earliest().map(|t| t.timestamp_millis())
}

/// The two moments of a sleep that ended on `day`, or what is wrong with them.
fn times(day: NaiveDate, from: &str, to: &str, now_ms: i64) -> Result<(i64, i64), &'static str> {
    let (Some(from), Some(to)) = (minute_of(from), minute_of(to)) else { return Err("Enter both times.") };
    let begin = if from >= to { day - Days::new(1) } else { day };
    let (Some(start), Some(end)) = (moment(begin, from), moment(day, to)) else {
        return Err("The clock was changed at this time. Choose another minute.");
    };
    if end > now_ms {
        return Err("This time is still to come.");
    }
    if end - start > 16 * 60 * MINUTE {
        return Err("That is more than 16 hours. Are the times the right way round?");
    }
    if end - start < 5 * MINUTE {
        return Err("That is less than five minutes.");
    }
    Ok((start, end))
}

/// Writes a sleep down, or changes the times of a known one.
#[component]
pub fn SleepSheet(old: Option<Sleep>, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let day = *daily.day.peek();
    let field = |ms: i64, offset: i32| {
        let t = local(ms, offset);
        time_field(t.hour() * 60 + t.minute())
    };
    let begin = old.as_ref().map(|s| (field(s.start_ms, s.offset_min), field(s.end_ms, s.offset_min)));
    let (a, b) = begin.unwrap_or_default();
    let from = use_signal(|| a);
    let to = use_signal(|| b);
    let own = old.as_ref().is_some_and(|s| s.origin == OWN);
    let found = times(day, &from.read(), &to.read(), now().0);
    let known = old.clone();
    let save = move |()| match times(day, &from.peek(), &to.peek(), now().0) {
        Err(why) => app.warn(why),
        Ok((start_ms, end_ms)) => {
            let record = known.as_ref().filter(|s| s.origin == OWN).map(|s| s.record.clone());
            let sleep = Sleep {
                record: record.unwrap_or_else(|| format!("own-{}", paceborne_store::new_id(now().0))),
                start_ms,
                end_ms,
                offset_min: crate::system::offset_min(),
                stages: Vec::new(),
                source: "manual".into(),
                origin: OWN.into(),
                device: String::new(),
            };
            if daily.save_sleep(&sleep) {
                onclose.call(());
            }
        }
    };
    rsx! {
        Sheet { title: if old.is_some() { "Change this sleep" } else { "Write down a sleep" }, onclose,
            p { class: "muted", "You got up: {day_name(day)}" }
            div { class: "pair",
                Field { label: "Fell asleep", kind: "time", value: from }
                Field { label: "Woke up", kind: "time", value: to }
            }
            if let Ok((start, end)) = found { p { "{hours_text((end - start) as f64 / 60_000.0)}" } }
            p { class: "fine",
                if own { "Your own entry counts before what a tracker sent." }
                else if old.is_some() { "Your times then count instead of those of the tracker. The stages of the tracker are not shown any more, because they no longer fit." }
                else { "Your own entry counts before what a tracker sent. It has no stages, so the score says what is missing." }
            }
            SaveButton { onclick: save }
            if let Some(old) = old {
                button { class: "button second full", onclick: move |_| { if daily.drop_sleep(&old) { onclose.call(()); } },
                    Glyph { icon: Icon::Trash, size: 20 } if own { "Delete it" } else { "I did not sleep then" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sleep_begins_the_evening_before_or_the_same_day() {
        let day = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let now = midnight(day) + 20 * 60 * MINUTE;
        let (a, b) = times(day, "23:30", "07:00", now).unwrap();
        assert_eq!((b - a) / MINUTE, 450);
        let (a, b) = times(day, "13:00", "13:25", now).unwrap();
        assert_eq!((b - a) / MINUTE, 25);
        assert!(times(day, "", "07:00", now).is_err());
        assert!(times(day, "07:00", "07:00", now).is_err());
        assert!(times(day, "13:00", "21:00", now).is_err());
        assert!(times(day, "10:00", "09:58", now).is_err());
    }
}
