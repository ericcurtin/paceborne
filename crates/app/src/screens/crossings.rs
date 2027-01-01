// SPDX-License-Identifier: Apache-2.0
//! Places to cross a road. No chase begins near them.

use super::maps::MapPage;
use crate::{
    model::App,
    ui::map::{use_chart, Layers, Tap},
    ways,
};
use dioxus::prelude::*;
use paceborne_core::geo::{Bounds, Pos};
use paceborne_map::Overlay;
use paceborne_words::rsx;

const KEY: &str = "crossings";
/// The size of the circle on the map, in metres.
const SHOWN: f64 = 25.0;

pub fn crossings(app: App) -> Vec<Pos> {
    app.store().borrow().get(KEY).unwrap_or_default()
}

#[component]
pub fn Crossings() -> Element {
    let app = use_context::<App>();
    let chart = use_chart();
    let mut all = use_signal(|| crossings(app));
    use_hook(|| match (Bounds::of(all.peek().iter().copied()), ways::last_place(app)) {
        (Some(area), _) if all.peek().len() > 1 => chart.fit(Some(area)),
        (Some(_), _) => chart.go(all.peek()[0], 15.6),
        (_, Some(pos)) => chart.go(pos, 15.6),
        _ => chart.go(Pos::new(48.0, 9.0), 4.2),
    });
    let layers = use_memo(move || {
        let circle = |&pos: &Pos| Overlay::Circle { pos, radius: SHOWN };
        let pin = |&pos: &Pos| Overlay::Pin { pos, text: String::new() };
        Layers::new(all.read().iter().flat_map(|p| [circle(p), pin(p)]).collect())
    });
    let mut keep = move |next: Vec<Pos>, text: &str| {
        if app.store().borrow().put(KEY, &next).is_err() {
            return app.warn("The crossing could not be saved. Is the storage full?");
        }
        all.set(next);
        app.say(text);
    };
    let tap = move |tap: Tap| {
        let mut next = all.peek().clone();
        match next.iter().position(|c| c.distance(tap.pos) < tap.reach.max(SHOWN)) {
            Some(i) => {
                next.remove(i);
                keep(next, "Crossing removed.");
            }
            None => {
                next.push(tap.pos);
                keep(next, "Crossing marked.");
            }
        }
    };
    let count = all.read().len();
    rsx! {
        MapPage { chart, title: "Crossings", label: "Map of the crossings. Enter marks the middle, or removes the crossing there.", layers: layers(), ontap: tap,
            p { class: "muted",
                if count == 0 { "Touch the map where you cross a road." }
                else if count == 1 { "1 crossing. Touch it to remove it, or the map to mark another one." }
                else { "{count} crossings. Touch one to remove it, or the map to mark another one." }
            }
            p { class: "fine", "No chase begins within 150 m of a crossing. One that is going on ends when you come to it, and you got away. They stay on this device." }
        }
    }
}
