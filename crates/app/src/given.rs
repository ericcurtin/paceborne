// SPDX-License-Identifier: Apache-2.0
//! Gives the own recordings and weights to the health store of the phone, one after the other.

use crate::{model::App, system};
use dioxus::prelude::*;
use paceborne_core::track::{Activity, Point};
use paceborne_health::{Kind, Reading};
use serde_json::{json, Value};
use std::sync::{Mutex, PoisonError};

/// Everything up to this moment was given, or is older than the switch.
const MARK: &str = "health-written";
/// The system takes a route in one piece, and a piece has a limit.
const PLACES: usize = 5000;
/// What the system is writing now, and the mark that holds when it is done.
static WAITS: Mutex<Option<(String, i64)>> = Mutex::new(None);

fn waits() -> std::sync::MutexGuard<'static, Option<(String, i64)>> {
    WAITS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Looks for something new whenever the data was read again.
pub fn follow(app: App) {
    if !system::IS_PHONE {
        return;
    }
    use_effect(move || {
        let _ = (app.activities.read(), app.origins.read());
        if app.profile.read().health_write {
            next(app);
        }
    });
}

/// Only what comes from now on is given.
pub fn begin(app: App) {
    let _ = app.store().borrow().put(MARK, &chrono::Utc::now().timestamp_millis());
}

fn next(app: App) {
    let mut waits = waits();
    if *app.sample.peek() || waits.is_some() {
        return;
    }
    let store = app.store();
    let store = store.borrow();
    let mark = store.get::<i64>(MARK).unwrap_or(0);
    if mark == 0 {
        return;
    }
    let activities = app.activities.peek();
    let run = activities
        .iter()
        .filter(|a| a.source == "paceborne" && a.end_ms() > mark && a.summary.elapsed_s >= 1.0)
        .min_by_key(|a| a.end_ms());
    let weights = store.readings_of(Kind::Weight, mark + 1, i64::MAX).unwrap_or_default();
    let weight =
        weights.iter().filter(|r| r.source == paceborne_diary::SOURCE && r.start_ms > mark).min_by_key(|r| r.start_ms);
    let (id, until, what) = match (run, weight) {
        (Some(a), w) if w.is_none_or(|w| a.end_ms() <= w.start_ms) => {
            (a.id.clone(), a.end_ms(), activity(a, &store.points(&a.id).unwrap_or_default()))
        }
        (_, Some(w)) => (w.record.clone(), w.start_ms, weighed(w)),
        _ => return,
    };
    *waits = Some((id, until));
    drop(waits);
    system::ask(json!({ "do": "health-write", "activity": what }));
}

fn activity(a: &Activity, points: &[Point]) -> Value {
    let sport = if system::IS_IPHONE {
        paceborne_health::apple::sport_number(a.sport)
    } else {
        i64::from(paceborne_health::connect::sport_number(a.sport))
    };
    json!({
        "id": a.id,
        "start": a.start_ms,
        "end": a.end_ms(),
        "sport": sport,
        "title": a.title(),
        "meters": a.summary.meters,
        "route": route(a, points),
    })
}

/// Moment, latitude, longitude and height, all within the activity and in order.
fn route(a: &Activity, points: &[Point]) -> Vec<(i64, f64, f64, Option<f32>)> {
    let (start, end) = (a.start_ms, a.end_ms());
    let mut last = start;
    let mut all: Vec<_> = points
        .iter()
        .filter_map(|p| {
            let at = start + i64::from(p.t);
            let pos = p.pos?;
            (at > last && at < end).then(|| {
                last = at;
                (at, pos.lat, pos.lon, p.alt)
            })
        })
        .collect();
    let every = all.len().div_ceil(PLACES).max(1);
    let mut n = 0;
    all.retain(|_| {
        n += 1;
        (n - 1) % every == 0
    });
    all
}

fn weighed(r: &Reading) -> Value {
    json!({ "id": r.record, "start": r.start_ms, "end": r.start_ms, "kilograms": r.value })
}

/// The answer of the system. When the store was busy, the next change of the data tries again.
pub fn written(app: App, result: &Value) {
    let Some((id, until)) = waits().take() else { return };
    if result["id"].as_str() != Some(id.as_str()) || result["again"] == true {
        return;
    }
    if app.store().borrow().put(MARK, &until).is_ok() {
        next(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::{geo::Pos, track::Summary};

    #[test]
    fn a_route_stays_within_its_activity() {
        let a = Activity {
            start_ms: 1_000,
            summary: Summary { elapsed_s: 10_000.0, ..Summary::default() },
            ..Activity::default()
        };
        let at = |t: u32| Point { t, pos: Some(Pos { lat: 53.0, lon: -6.0 }), ..Point::default() };
        let points: Vec<Point> = (0..=10_000).map(|s| at(s * 1000)).chain([at(5_000)]).collect();
        let route = route(&a, &points);
        assert!(route.len() <= PLACES && route.len() > PLACES / 2);
        assert!(route.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(route[0].0 > a.start_ms && route[route.len() - 1].0 < a.end_ms());
    }
}
