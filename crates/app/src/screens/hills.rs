// SPDX-License-Identifier: Apache-2.0
//! The ground around a place from the side, to turn around by hand.

use super::fly::{number, size};
use crate::{
    atlas::{Atlas, Scene},
    model::App,
    ui::{
        icons::{Glyph, Icon},
        map::Agree,
        parts::Stat,
    },
};
use dioxus::prelude::*;
use paceborne_core::geo::{Bounds, Pos};
use paceborne_map::fly::{Slant, DOWN, TALLER};
use paceborne_words::rsx;
use std::time::Duration;

/// As for a flight.
const TILES: u64 = 140;
/// Metres from the middle to the sides. Less than this has no hills, and more is a globe.
const REACH: std::ops::RangeInclusive<f64> = 700.0..=30_000.0;
/// How near and how far the eye can be, in parts of the reach.
const BACK: std::ops::RangeInclusive<f64> = 0.7..=3.2;
const WINDS: [&str; 8] = ["North", "North-east", "East", "South-east", "South", "South-west", "West", "North-west"];

fn wind(heading: f64) -> &'static str {
    WINDS[(heading.rem_euclid(360.0) / 45.0).round() as usize % 8]
}

/// The middle of the map that was open, and the metres to each side of it.
fn around(area: Bounds) -> (Pos, f64) {
    let middle = Pos::new((area.south + area.north) / 2.0, (area.west + area.east) / 2.0);
    let high = Pos::new(area.south, middle.lon).distance(Pos::new(area.north, middle.lon));
    let wide = Pos::new(middle.lat, area.west).distance(Pos::new(middle.lat, area.east));
    (middle, ((high * wide).sqrt() / 2.0).clamp(*REACH.start(), *REACH.end()))
}

/// What the hand has done to the look: degrees around, degrees down and parts of the reach.
#[derive(Clone, Copy, Debug, PartialEq)]
struct View {
    heading: f64,
    down: f64,
    back: f64,
}

impl View {
    fn turn(self, around: f64, down: f64) -> View {
        let heading = (self.heading + around).rem_euclid(360.0);
        View { heading, down: (self.down + down).clamp(*DOWN.start(), *DOWN.end()), ..self }
    }

    fn step(self, by: f64) -> View {
        View { back: (self.back * by).clamp(*BACK.start(), *BACK.end()), ..self }
    }
}

#[component]
pub fn HillsPage(area: Bounds) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let (middle, reach) = around(area);
    let mut asks = use_signal(|| false);
    let ground = use_resource(move || {
        let (theme, shelf, _) = (atlas.tint(), atlas.shelf(), atlas.turn.read());
        async move {
            let made = tokio::task::spawn_blocking(move || {
                let around = Bounds { south: middle.lat, west: middle.lon, north: middle.lat, east: middle.lon };
                let (ground, missing) = shelf.maps().ground(paceborne_map::tile::grow(around, reach), theme, TILES);
                let (number, range) = (number(), ground.range());
                let marks = range.iter().map(|r| r[0].0).collect();
                shelf.fly(Some((number, ground, Scene::Place { middle, marks })));
                (number, range.map(|r| r.map(|h| h.1)), missing.is_some())
            });
            made.await.ok()
        }
    });
    use_drop(move || atlas.shelf().fly(None));
    let mut room = use_signal(|| None::<(u32, u32)>);
    let first = View { heading: 0.0, down: 30.0, back: 1.7 };
    let mut want = use_signal(|| first);
    let mut shown = use_signal(|| first);
    // The last place of the finger while it is down.
    let mut hand = use_hook(|| CopyValue::new(None::<(f64, f64)>));
    // The next picture is asked for when the last one is there, so a slow phone shows fewer.
    let mut waits = use_hook(|| CopyValue::new(false));
    let mut to = move |change: &dyn Fn(View) -> View| {
        let old = *want.peek();
        let next = change(old);
        if next == old {
            return;
        }
        want.set(next);
        if !*waits.peek() {
            waits.set(true);
            shown.set(next);
        }
    };
    let next = move |_| {
        spawn(async move {
            tokio::time::sleep(Duration::from_millis(8)).await;
            let last = *want.peek();
            waits.set(*shown.peek() != last);
            if *waits.peek() {
                shown.set(last);
            }
        });
    };
    let ready = *ground.read();
    let credits = atlas.shelf().maps().credits().into_iter().map(|c| c.text).collect::<Vec<_>>().join(", ");
    let dark = atlas.tint() == paceborne_map::style::Theme::Dark;
    let (now, at) = (want(), shown());
    let slant = Slant { middle, heading: at.heading, down: at.down, back: at.back * reach };
    let flat = match ready {
        Some(Some((_, None, _))) if atlas.settings.read().heights.is_none() => {
            Some("Heights are switched off, so the ground is flat.")
        }
        Some(Some((_, None, _))) => Some("There are no heights for this place, so the ground is flat."),
        Some(Some((_, _, true))) => Some("Some of the map is missing here."),
        _ => None,
    };
    rsx! {
        div { class: if dark { "map-page fly hills dark" } else { "map-page fly hills" },
            div { class: "fly-view", role: "application", tabindex: "0",
                "aria-label": "The ground from the side. Left and right turn it, up and down tilt it, plus and minus go closer and away.",
                onresize: move |e| if let Ok(s) = e.data().get_content_box_size() {
                    let next = size(s.width, s.height);
                    if *room.peek() != Some(next) { room.set(Some(next)); }
                },
                onpointerdown: move |e| { let p = e.client_coordinates(); hand.set(Some((p.x, p.y))); },
                onpointermove: move |e| {
                    let Some((x, y)) = *hand.peek() else { return };
                    let p = e.client_coordinates();
                    hand.set(Some((p.x, p.y)));
                    to(&|v| v.turn((x - p.x) * 0.35, (p.y - y) * 0.15));
                },
                onpointerup: move |_| hand.set(None),
                onpointercancel: move |_| hand.set(None),
                onpointerleave: move |_| hand.set(None),
                onwheel: move |e| to(&|v| v.step(if e.delta().strip_units().y > 0.0 { 1.08 } else { 1.0 / 1.08 })),
                onkeydown: move |e| {
                    let view = *want.peek();
                    let next = match e.key() {
                        Key::ArrowLeft => view.turn(-10.0, 0.0),
                        Key::ArrowRight => view.turn(10.0, 0.0),
                        Key::ArrowUp => view.turn(0.0, 4.0),
                        Key::ArrowDown => view.turn(0.0, -4.0),
                        Key::Character(c) if c == "+" || c == "=" => view.step(1.0 / 1.2),
                        Key::Character(c) if c == "-" => view.step(1.2),
                        _ => return,
                    };
                    e.prevent_default();
                    to(&|_| next);
                },
                match (ready, room()) {
                    (Some(Some((number, ..))), Some((w, h))) => rsx! {
                        img { src: "/map/fly/{number}/{w}/{h}/{slant.heading:.1}/{slant.down:.1}/{slant.back:.0}", alt: "Hills around the middle of the map, seen towards the {wind(at.heading).to_lowercase()}", draggable: "false", onload: next, onerror: next }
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
                    input { r#type: "range", min: "0", max: "359", step: "1", value: "{now.heading:.0}", "aria-label": "Direction of the look", "aria-valuetext": "{wind(now.heading)}",
                        style: "--part:{now.heading / 3.59:.1}%",
                        oninput: move |e| if let Ok(v) = e.value().parse::<f64>() { to(&|view| View { heading: v, ..view }); } }
                    button { class: "round-button", "aria-label": "Farther away", disabled: now.back >= *BACK.end(), onclick: move |_| to(&|v| v.step(1.3)), Glyph { icon: Icon::Minus, size: 22 } }
                    button { class: "round-button", "aria-label": "Closer", disabled: now.back <= *BACK.start(), onclick: move |_| to(&|v| v.step(1.0 / 1.3)), Glyph { icon: Icon::Plus, size: 22 } }
                }
                dl { class: "stats tight",
                    Stat { name: "Looking", value: wind(now.heading) }
                    if let Some(Some((_, Some([high, low]), _))) = ready {
                        Stat { name: "Highest", value: units.height(high) }
                        Stat { name: "Lowest", value: units.height(low) }
                    }
                }
                if let Some(text) = flat { p { class: "fine", "{text}" } } else {
                    p { class: "fine", "Drag to turn and tilt. The dot is the highest place. Heights are drawn {TALLER} times as tall." }
                }
            }
            header { class: "map-head",
                button { class: "icon-button", "aria-label": "Back", onclick: move |_| { app.back(); }, Glyph { icon: Icon::Back } }
                div { class: "head-text", h1 { "Hills in 3D" } p { "{units.distance(reach * 2.0)} {units.long_name()} across" } }
            }
        }
        if *asks.read() { Agree { onclose: move |()| asks.set(false) } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_turns_and_stays_in_its_bounds() {
        let view = View { heading: 350.0, down: 30.0, back: 1.7 };
        assert_eq!(view.turn(20.0, 0.0).heading, 10.0);
        assert_eq!(view.turn(0.0, 90.0).down, *DOWN.end());
        assert_eq!(view.step(100.0).back, *BACK.end());
        assert_eq!((wind(0.0), wind(44.0), wind(338.0), wind(181.0)), ("North", "North-east", "North", "South"));
    }

    #[test]
    fn the_square_is_as_large_as_the_map_was() {
        let (middle, reach) = around(Bounds { south: 53.0, west: -6.4, north: 53.1, east: -6.2 });
        assert!((middle.lat - 53.05).abs() < 1e-9 && (middle.lon + 6.3).abs() < 1e-9);
        assert!((reach - 6100.0).abs() < 200.0, "{reach}");
        assert_eq!(around(Bounds { south: 40.0, west: 0.0, north: 50.0, east: 10.0 }).1, *REACH.end());
    }
}
