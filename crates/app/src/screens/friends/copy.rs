// SPDX-License-Identifier: Apache-2.0
//! "I was there too": an activity of my own from what somebody else recorded.

use super::net::Friends;
use crate::{
    model::{App, Screen},
    ui::{
        icons::{Glyph, Icon},
        parts::Sheet,
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    geo::Pos,
    track::{summarize, Activity, Point, Summary},
};
use paceborne_social::{GetTrack, Item, Shared, Spot};
use paceborne_words::{rsx, say};

/// Slower than this between two points is standing still, in metres per second.
const STILL: f64 = 0.3;

/// The way, the time and the distance. Heart rate, energy and power belong to the other body.
fn copy(from: &Shared, by: &str, spots: &[Spot]) -> (Activity, Vec<Point>) {
    let mut points: Vec<Point> = Vec::with_capacity(spots.len());
    for s in spots {
        let (t, dist) = ((f64::from(s.t) * 1000.0) as u32, f64::from(s.d));
        let speed = points.last().filter(|b| t > b.t).map(|b| (dist - b.dist).max(0.0) * 1000.0 / f64::from(t - b.t));
        points.push(Point {
            t,
            pos: Some(Pos { lat: s.lat, lon: s.lon }),
            alt: s.alt,
            dist,
            speed: speed.map(|v| v as f32),
            moving: speed.is_none_or(|v| v > STILL),
            ..Point::default()
        });
    }
    let summary = Summary {
        meters: from.meters,
        moving_s: from.moving_s,
        elapsed_s: from.elapsed_s,
        avg_speed: (from.moving_s > 0.0).then_some(from.meters / from.moving_s),
        ascent: from.ascent,
        ..summarize(&points)
    };
    let activity = Activity {
        id: paceborne_store::new_id(from.start_ms),
        sport: from.sport,
        name: from.name.clone(),
        start_ms: from.start_ms,
        offset_min: from.offset_min,
        source: "friend".into(),
        origin: say!("{by}, a copy"),
        race: from.race,
        summary,
        ..Activity::default()
    };
    (activity, points)
}

/// A copy needs the hour and the way.
pub fn can(item: &Item) -> bool {
    !item.by.me && item.line.len() > 1 && item.activity.as_ref().is_some_and(|a| !a.hour_hidden)
}

#[component]
pub fn CopySheet(item: Item, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let mut busy = use_signal(|| false);
    let Some(shared) = item.activity.clone() else { return rsx! {} };
    let end = shared.start_ms + (shared.elapsed_s * 1000.0) as i64;
    let own = app.activities.read().iter().find(|a| a.start_ms < end && a.end_ms() > shared.start_ms).cloned();
    let (id, by) = (item.id.clone(), item.by.shown.clone());
    let keep = move |_| {
        let (id, by, shared) = (id.clone(), by.clone(), shared.clone());
        busy.set(true);
        spawn(async move {
            match friends.ask(GetTrack { id }).await {
                Ok(track) => {
                    let (activity, points) = copy(&shared, &by, &track.points);
                    let saved = app.store().borrow().save(&activity, Some(&points)).is_ok();
                    onclose.call(());
                    if saved {
                        app.reload();
                        app.open(Screen::Activity(activity.id));
                    } else {
                        app.warn("It could not be saved. Is the storage full?");
                    }
                }
                Err(e) => {
                    busy.set(false);
                    app.warn(e);
                }
            }
        });
    };
    rsx! {
        Sheet { title: "I was there too", onclose,
            div { class: "form",
                p { class: "muted", "The way, the time and the distance become an activity of yours. {item.by.shown}'s heart rate is left out, and only you see it." }
                if let Some(own) = own {
                    p { class: "warn-text", role: "status", "You already have \u{201c}{own.title()}\u{201d} from that time. Both would count." }
                }
                button { class: "button", disabled: *busy.read(), onclick: keep, Glyph { icon: Icon::Plus, size: 20 } "Put it among mine" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_has_the_way_and_nothing_of_the_body() {
        let spots: Vec<Spot> = (0..100)
            .map(|i| {
                // Ten seconds of standing at 150 m.
                let gone = if i < 50 { i } else { (i - 10).max(50) };
                Spot {
                    t: i as f32,
                    lat: 53.0 + f64::from(gone) * 3.0 / 111_195.0,
                    lon: -6.0,
                    d: gone as f32 * 3.0,
                    heart: Some(150),
                    ..Spot::default()
                }
            })
            .collect();
        let shared = Shared {
            name: "Along the canal".into(),
            start_ms: 5_000_000,
            meters: 267.0,
            moving_s: 89.0,
            elapsed_s: 99.0,
            avg_heart: Some(150.0),
            kcal: Some(20.0),
            ..Shared::default()
        };
        let (a, points) = copy(&shared, "Mara", &spots);
        assert_eq!((a.start_ms, a.summary.meters, a.summary.moving_s), (5_000_000, 267.0, 89.0));
        assert_eq!((a.summary.avg_heart, a.summary.kcal), (None, None));
        assert_eq!((a.name.as_str(), a.origin.as_str()), ("Along the canal", "Mara, a copy"));
        assert!(points.iter().all(|p| p.heart.is_none()));
        assert_eq!(points.iter().filter(|p| !p.moving).count(), 10);
    }
}
