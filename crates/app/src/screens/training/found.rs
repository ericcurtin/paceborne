// SPDX-License-Identifier: Apache-2.0
//! A walk or a run that nobody recorded: keep it, change it or refuse it.

use crate::{
    model::{day_name, local, year, App, Screen},
    screens::daily::data::Daily,
    ui::{
        icons::{sport as sport_icon, Glyph},
        parts::{Sheet, Stepper, Switch},
    },
};
use chrono::{Local, Offset as _, TimeZone as _};
use dioxus::prelude::*;
use paceborne_core::{edit::BY_STEPS, recorder::step_length, splits::calories, units::count, Activity, Sport, Summary};
use paceborne_health::found::{Found, Least};
use paceborne_store::Profile;
use paceborne_words::{chosen, rsx, Lang};

const MIN: i64 = 60_000;
/// Who has just stopped may go on.
const REST: i64 = 10 * MIN;
const SPORTS: [Sport; 4] = [Sport::Walk, Sport::Hike, Sport::Run, Sport::TrailRun];

/// The start and the end as they were put right by hand.
#[derive(Clone, Copy, PartialEq)]
struct Kept {
    sport: Sport,
    from_ms: i64,
    to_ms: i64,
}

impl Kept {
    fn new(f: &Found) -> Kept {
        Kept { sport: if f.run { Sport::Run } else { Sport::Walk }, from_ms: f.from_ms, to_ms: f.to_ms }
    }

    fn minutes(self) -> i64 {
        (self.to_ms - self.from_ms) / MIN
    }
}

fn offset(ms: i64) -> i32 {
    Local.timestamp_millis_opt(ms).earliest().map_or(0, |t| t.offset().fix().local_minus_utc() / 60)
}

fn activity(p: &Profile, f: &Found, kept: Kept) -> Activity {
    let all = (kept.to_ms - kept.from_ms) as f64;
    let share = all / (f.to_ms - f.from_ms).max(MIN) as f64;
    let steps = f.steps * share;
    let moving_s = (f64::from(f.moving_min) * 60.0 * share).min(all / 1000.0);
    let own = p.step_cm.filter(|_| !f.run).map(|cm| f64::from(cm) / 100.0);
    let step = own.unwrap_or_else(|| {
        step_length(p.height_cm.unwrap_or(170.0), f.per_minute() as f32) * f64::from(p.stride_for(kept.sport))
    });
    let meters = (steps * step / 10.0).round() * 10.0;
    let speed = Some(meters / moving_s.max(1.0));
    let heart = f.heart.map(f64::round);
    Activity {
        id: paceborne_store::new_id(kept.from_ms),
        sport: kept.sport,
        start_ms: kept.from_ms,
        offset_min: offset(kept.from_ms),
        source: paceborne_diary::SOURCE.into(),
        origin: paceborne_diary::ORIGIN.into(),
        summary: Summary {
            meters,
            moving_s,
            elapsed_s: all / 1000.0,
            avg_speed: speed,
            avg_heart: heart,
            avg_cadence: Some(f.per_minute()),
            steps: Some(steps.round() as _),
            kcal: Some(calories(kept.sport, moving_s, speed, heart, p.body(year())).round()),
            ..Summary::default()
        },
        extra: [(BY_STEPS.to_string(), true.into())].into_iter().collect(),
        ..Activity::default()
    }
}

/// What is still open: not refused, not saved since, and over for some minutes.
fn open(all: &[Found], refused: &[(i64, i64)], known: &[Activity], now_ms: i64) -> Vec<Found> {
    let ends = |a: &Activity| a.start_ms + (a.summary.elapsed_s.max(a.summary.moving_s) * 1000.0) as i64;
    let free = |f: &&Found| {
        f.to_ms + REST <= now_ms
            && !refused.iter().any(|(a, b)| f.meets(*a, *b))
            && !known.iter().any(|a| f.meets(a.start_ms, ends(a)))
    };
    let mut out: Vec<Found> = all.iter().filter(free).cloned().collect();
    out.sort_by_key(|f| -f.from_ms);
    out
}

fn clock(ms: i64) -> String {
    local(ms, offset(ms)).format("%H:%M").to_string()
}

#[component]
pub fn FoundCard() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut changing = use_signal(|| None::<Found>);
    let list = daily.known.read().as_ref().map_or_else(Vec::new, |k| {
        open(&k.unrecorded, &daily.settings.read().refused, &app.activities.read(), paceborne_tracker::link::now_ms())
    });
    let units = app.profile.read().units;
    let keep = move |f: &Found, kept: Kept| {
        let new = activity(&app.profile.peek(), f, kept);
        if app.store().borrow().save(&new, None).is_err() {
            return app.warn("It could not be saved. Is the storage full?");
        }
        app.reload();
        app.open(Screen::Activity(new.id));
    };
    let refuse = move |f: &Found| {
        let one = (f.from_ms, f.to_ms);
        daily.set(|s| {
            // Older ones are never asked about again.
            s.refused.retain(|r| r.1 > one.0 - 30 * 1440 * MIN);
            s.refused.push(one);
        });
        app.say("Left out. It will not ask about this one again.");
    };
    rsx! {
        for f in list.into_iter().take(2) {
            section { key: "{f.from_ms}", class: "card",
                h2 { if f.run { "Did you go for a run?" } else { "Did you go for a walk?" } }
                p { class: "muted",
                    "{day_name(local(f.from_ms, offset(f.from_ms)).date_naive())}, {clock(f.from_ms)} to {clock(f.to_ms)}: {count(f.steps.round() as i64)} steps, about {units.distance_named(activity(&app.profile.read(), &f, Kept::new(&f)).summary.meters)}."
                }
                div { class: "actions",
                    button { class: "button small", onclick: { let f = f.clone(); move |_| keep(&f, Kept::new(&f)) }, "Keep it" }
                    button { class: "button small second", onclick: { let f = f.clone(); move |_| changing.set(Some(f.clone())) }, "Change" }
                    button { class: "button small second", onclick: { let f = f.clone(); move |_| refuse(&f) }, "No" }
                }
                p { class: "fine", "Your steps show it, but you did not record it. The distance is an estimate." }
            }
        }
        if let Some(f) = changing.read().clone() {
            Change { key: "{f.from_ms}", found: f.clone(), onclose: move |()| changing.set(None),
                onkeep: move |kept: Kept| { changing.set(None); keep(&f, kept) } }
        }
    }
}

#[component]
fn Change(found: Found, onclose: EventHandler<()>, onkeep: EventHandler<Kept>) -> Element {
    let app = use_context::<App>();
    let mut kept = use_signal(|| Kept::new(&found));
    let k = *kept.read();
    let meters = activity(&app.profile.read(), &found, k).summary.meters;
    rsx! {
        Sheet { title: "What was it?", onclose,
            div { class: "chips wrap", role: "group", "aria-label": "Sport",
                for s in SPORTS {
                    button { key: "{s.key()}", class: "chip", "aria-pressed": "{k.sport == s}", onclick: move |_| kept.write().sport = s,
                        Glyph { icon: sport_icon(s), size: 20 } "{s.name()}"
                    }
                }
            }
            Stepper { label: "Began at", text: if chosen() == Lang::English { format!("From {}", clock(k.from_ms)) } else { clock(k.from_ms) },
                onstep: move |d: i32| { let mut k = kept.write(); k.from_ms = (k.from_ms + i64::from(d) * MIN).min(k.to_ms - 5 * MIN); } }
            Stepper { label: "Ended at", text: "To {clock(k.to_ms)}",
                onstep: move |d: i32| {
                    let now = paceborne_tracker::link::now_ms();
                    let mut k = kept.write();
                    k.to_ms = (k.to_ms + i64::from(d) * MIN).min(now).max(k.from_ms + 5 * MIN);
                } }
            p { class: "muted", "{k.minutes()} minutes, about {app.profile.read().units.distance_named(meters)}. You can type in the real distance on the page of the activity." }
            button { class: "button full", onclick: move |_| onkeep.call(*kept.peek()), "Keep it" }
        }
    }
}

fn moved(now: u32, by: i32) -> u32 {
    (now as i32 + by * 5).clamp(5, 90) as u32
}

/// From how many minutes on somebody is asked.
#[component]
pub fn LeastCard() -> Element {
    let daily = use_context::<Daily>();
    let least = daily.settings.read().least;
    let usual = Least::default();
    rsx! {
        section { class: "card",
            h2 { "When you forgot to record" }
            p { class: "muted", "A long walk or run also shows in your steps. Paceborne then asks on the page Train whether to keep it." }
            div { class: "rows",
                Switch { title: "Look for walks", on: least.walk.is_some(), onchange: move |on: bool| daily.set(|s| s.least.walk = usual.walk.filter(|_| on)) }
            }
            if let Some(m) = least.walk {
                Stepper { label: "The shortest walk", text: "From {m} min", onstep: move |d: i32| daily.set(|s| s.least.walk = Some(moved(m, d))) }
            }
            div { class: "rows",
                Switch { title: "Look for runs", on: least.run.is_some(), onchange: move |on: bool| daily.set(|s| s.least.run = usual.run.filter(|_| on)) }
            }
            if let Some(m) = least.run {
                Stepper { label: "The shortest run", text: "From {m} min", onstep: move |d: i32| daily.set(|s| s.least.run = Some(moved(m, d))) }
            }
            p { class: "fine", "Rides leave no steps. They come from a tracker, when it writes them to Health Connect." }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk() -> Found {
        Found { from_ms: 0, to_ms: 40 * MIN, run: false, steps: 4000.0, moving_min: 38, heart: Some(104.6) }
    }

    #[test]
    fn a_kept_walk_has_an_estimated_distance_and_sets_no_records() {
        let p = Profile { height_cm: Some(180.0), ..Profile::default() };
        let a = activity(&p, &walk(), Kept::new(&walk()));
        assert_eq!((a.sport, a.summary.avg_heart), (Sport::Walk, Some(105.0)));
        assert!((2700.0..3100.0).contains(&a.summary.meters), "{}", a.summary.meters);
        assert!(a.extra.contains_key(BY_STEPS));
        let own = Profile { step_cm: Some(80.0), ..p };
        assert_eq!(activity(&own, &walk(), Kept::new(&walk())).summary.meters, 3200.0);
        let half = Kept { to_ms: 20 * MIN, ..Kept::new(&walk()) };
        assert_eq!(activity(&own, &walk(), half).summary.meters, 1600.0);
    }

    #[test]
    fn asks_once_and_only_when_it_is_over() {
        let all = [walk()];
        assert!(open(&all, &[], &[], 45 * MIN).is_empty());
        assert_eq!(open(&all, &[], &[], 60 * MIN).len(), 1);
        assert!(open(&all, &[(10 * MIN, 50 * MIN)], &[], 60 * MIN).is_empty());
        let kept = activity(&Profile::default(), &walk(), Kept::new(&walk()));
        assert!(open(&all, &[], &[kept], 60 * MIN).is_empty());
    }

    #[test]
    fn the_shortest_time_stays_sensible() {
        assert_eq!((moved(20, 1), moved(5, -1), moved(90, 1)), (25, 5, 90));
    }
}
