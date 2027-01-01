// SPDX-License-Identifier: Apache-2.0
//! A flight along the way of an activity or a route, over the hills of the map.

use crate::{
    atlas::{Atlas, Scene},
    model::App,
    ui::{
        icons::{Glyph, Icon},
        map::Agree,
        parts::{Empty, Head, Stat},
    },
};
use dioxus::prelude::*;
use paceborne_core::{geo::Pos, units::clock, Point};
use paceborne_map::fly::Flight;
use paceborne_words::rsx;
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

/// So many map pictures are drawn for the ground. More are sharper and take longer.
const TILES: u64 = 140;
/// The most pixels of one picture. A phone makes about twenty of them in a second.
const PIXELS: f64 = 330_000.0;

/// Even pictures in the shape of the screen.
pub(super) fn size(wide: f64, high: f64) -> (u32, u32) {
    let scale = (PIXELS / (wide * high).max(1.0)).sqrt().min(1.5);
    let even = |v: f64| ((v * scale / 2.0).round() * 2.0).clamp(64.0, 2000.0) as u32;
    (even(wide), even(high))
}

/// A number for each ground, so that no picture of an older one is shown.
pub(super) fn number() -> u64 {
    static COUNT: AtomicU64 = AtomicU64::new(1);
    COUNT.fetch_add(1, Ordering::Relaxed)
}

/// The point after a part of the metres.
fn point_at(points: &[Point], part: f64) -> Option<&Point> {
    let dist = points.last()?.dist * part;
    points.get(points.partition_point(|p| p.dist < dist).min(points.len() - 1))
}

#[component]
pub fn FlyPage(id: String, route: bool) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let (title, points): (String, Arc<Vec<Point>>) = use_hook(|| {
        let found = if route {
            atlas.book.get(&id).map(|r| (r.course.name.clone(), super::segments::as_points(&r.course)))
        } else {
            let points = app.store().borrow().points(&id).unwrap_or_default();
            app.activity(&id).map(|a| (a.title(), points))
        };
        found.map(|(t, p)| (t, Arc::new(p))).unwrap_or_default()
    });
    let line: Arc<Vec<Pos>> = use_hook(|| Arc::new(points.iter().filter_map(|p| p.pos).collect()));
    let seconds = use_hook(|| Flight::new(&line).map_or(30.0, |f| f.seconds()));
    let mut asks = use_signal(|| false);
    // The number of the ground that is ready, and what was missing.
    let source = line.clone();
    let ground = use_resource(move || {
        let (line, theme, shelf, _) = (source.clone(), atlas.tint(), atlas.shelf(), atlas.turn.read());
        async move {
            let made = tokio::task::spawn_blocking(move || {
                let flight = Flight::new(&line)?;
                let (ground, missing) = shelf.maps().ground(flight.area(), theme, TILES);
                let number = number();
                shelf.fly(Some((number, ground, Scene::Flight(flight))));
                Some((number, missing.is_some()))
            });
            made.await.ok().flatten()
        }
    });
    // It takes many megabytes.
    use_drop(move || atlas.shelf().fly(None));
    let mut room = use_signal(|| None::<(u32, u32)>);
    let mut want = use_signal(|| 0.0f64);
    let mut shown = use_signal(|| 0.0f64);
    let mut playing = use_signal(|| false);
    let mut clocked = use_hook(|| CopyValue::new(Instant::now()));
    // The next picture is asked for when the last one is there, so a slow phone shows fewer.
    let next = move |_| {
        spawn(async move {
            let past = clocked.peek().elapsed();
            tokio::time::sleep(Duration::from_millis(33).saturating_sub(past)).await;
            let past = clocked.peek().elapsed().as_secs_f64().min(0.5);
            clocked.set(Instant::now());
            if *playing.peek() {
                let part = *want.peek() + past / seconds;
                want.set(part.min(1.0));
                if part >= 1.0 {
                    playing.set(false);
                }
            }
            let part = *want.peek();
            if *shown.peek() != part {
                shown.set(part);
            }
        });
    };
    let play = move |_| {
        if playing() {
            return playing.set(false);
        }
        if *want.peek() >= 1.0 {
            want.set(0.0);
        }
        playing.set(true);
        clocked.set(Instant::now());
        // The picture that is there gives no further sign.
        let part = *want.peek() + 0.0005;
        want.set(part);
        shown.set(part);
    };
    if line.len() < 2 {
        return rsx! {
            Head { title: "Fly over" }
            Empty { icon: Icon::Route, title: "No way to show", text: "It has no places, or it was deleted." }
        };
    }
    let ready = *ground.read();
    let credits = atlas.shelf().maps().credits().into_iter().map(|c| c.text).collect::<Vec<_>>().join(", ");
    let at = want();
    let here = point_at(&points, at).copied();
    let dark = atlas.tint() == paceborne_map::style::Theme::Dark;
    rsx! {
        div { class: if dark { "map-page fly dark" } else { "map-page fly" },
            div { class: "fly-view",
                onresize: move |e| if let Ok(s) = e.data().get_content_box_size() {
                    let next = size(s.width, s.height);
                    if *room.peek() != Some(next) { room.set(Some(next)); }
                },
                match (ready, room()) {
                    (Some(Some((number, _))), Some((w, h))) => rsx! {
                        img { src: "/map/fly/{number}/{w}/{h}/{shown():.5}", alt: "The way from the air", draggable: "false", onload: next, onerror: next }
                    },
                    (Some(None), _) => rsx! { p { class: "muted fly-wait", "The ground could not be drawn." } },
                    _ => rsx! { p { class: "muted fly-wait", role: "status", "Building the hills\u{2026}" } },
                }
                p { class: "map-credits", "{credits}" }
                if !atlas.online() {
                    div { class: "map-notice", p { "The map is switched off." } button { class: "button small", onclick: move |_| asks.set(true), "Show the map" } }
                }
            }
            div { class: "map-panel",
                div { class: "play",
                    button { class: "round-button lamp", "aria-label": if playing() { "Stop" } else { "Fly" }, disabled: !matches!(ground.read().as_ref(), Some(Some(_))), onclick: play,
                        Glyph { icon: if playing() { Icon::Pause } else { Icon::Go }, size: 22 }
                    }
                    input { r#type: "range", min: "0", max: "1000", step: "1", value: "{at * 1000.0:.0}", "aria-label": "Place on the way", "aria-valuetext": "{here.map_or(0.0, |p| p.dist).round()} m",
                        style: "--part:{at * 100.0:.1}%",
                        oninput: move |e| if let Ok(v) = e.value().parse::<f64>() {
                            let idle = !*playing.peek() && *want.peek() == *shown.peek();
                            playing.set(false);
                            want.set((v / 1000.0).clamp(0.0, 1.0));
                            if idle { let part = *want.peek(); shown.set(part); }
                        } }
                }
                if let Some(p) = here {
                    dl { class: "stats tight",
                        Stat { name: "Distance", value: units.distance(p.dist), unit: units.long_name() }
                        if !route { Stat { name: "Time", value: clock(f64::from(p.t) / 1000.0) } }
                        if let Some(h) = p.alt { Stat { name: "Height", value: units.height(f64::from(h)) } }
                        if let Some(h) = p.heart { Stat { name: "Heart rate", value: "{h}" } }
                    }
                }
            }
            header { class: "map-head",
                button { class: "icon-button", "aria-label": "Back", onclick: move |_| { app.back(); }, Glyph { icon: Icon::Back } }
                div { class: "head-text", h1 { "{title}" } p { "From the air" } }
            }
        }
        if *asks.read() { Agree { onclose: move |()| asks.set(false) } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_have_the_shape_of_the_screen_and_are_not_too_large() {
        for (w, h) in [(360.0, 600.0), (1240.0, 900.0), (820.0, 1000.0)] {
            let (x, y) = size(w, h);
            assert!(f64::from(x * y) < PIXELS * 1.02, "{x} {y}");
            assert!((f64::from(x) / f64::from(y) - w / h).abs() < 0.02);
        }
        assert_eq!(size(200.0, 100.0), (300, 150), "never more than one and a half pixels for one");
    }
}
