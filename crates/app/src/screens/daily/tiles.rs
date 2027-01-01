// SPDX-License-Identifier: Apache-2.0
//! Which values have a tile, and in which order.

use super::data::Daily;
use crate::{
    screens::health::TILES,
    ui::{
        icons::{Glyph, Icon},
        parts::Head,
    },
};
use dioxus::prelude::*;
use paceborne_health::Kind;
use paceborne_words::rsx;
use serde::{Deserialize, Serialize};

/// Both lists hold keys, so that a kind which is new in the app is shown at the end.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tiles {
    pub order: Vec<String>,
    pub hidden: Vec<String>,
}

fn sorted(t: &Tiles) -> Vec<Kind> {
    let mut all = TILES.to_vec();
    all.sort_by_key(|k| t.order.iter().position(|o| o == k.key()).unwrap_or(usize::MAX));
    all
}

pub fn chosen(t: &Tiles) -> Vec<Kind> {
    sorted(t).into_iter().filter(|k| !t.hidden.iter().any(|h| h == k.key())).collect()
}

/// Moves a kind by one place.
fn moved(t: &Tiles, kind: Kind, up: bool) -> Vec<String> {
    let mut all: Vec<String> = sorted(t).iter().map(|k| k.key().to_string()).collect();
    if let Some(i) = all.iter().position(|k| k == kind.key()) {
        let to = if up { i.saturating_sub(1) } else { (i + 1).min(all.len() - 1) };
        all.swap(i, to);
    }
    all
}

#[component]
pub fn TilesPage() -> Element {
    let daily = use_context::<Daily>();
    let t = daily.settings.read().tiles.clone();
    let all = sorted(&t);
    let last = all.len() - 1;
    rsx! {
        Head { title: "Your values",
            if t != Tiles::default() { button { class: "text-button", onclick: move |_| daily.set(|s| s.tiles = Tiles::default()), "As at first" } }
        }
        div { class: "rows",
            for (i, kind) in all.into_iter().enumerate() {
                div { key: "{kind.key()}", class: "row question",
                    button { class: "icon-button", role: "checkbox", "aria-checked": "{!t.hidden.iter().any(|h| h == kind.key())}", "aria-label": "Show {kind.name()}",
                        onclick: move |_| daily.set(|s| match s.tiles.hidden.iter().position(|h| h == kind.key()) {
                            Some(i) => { s.tiles.hidden.remove(i); }
                            None => s.tiles.hidden.push(kind.key().into()),
                        }),
                        if t.hidden.iter().any(|h| h == kind.key()) { span { class: "tick" } } else { span { class: "tick on", Glyph { icon: Icon::Check, size: 18 } } }
                    }
                    p { "{kind.name()}" }
                    button { class: "icon-button up", disabled: i == 0, "aria-label": "{kind.name()} further up", onclick: move |_| daily.set(|s| s.tiles.order = moved(&s.tiles, kind, true)), Glyph { icon: Icon::Back, size: 20 } }
                    button { class: "icon-button down", disabled: i == last, "aria-label": "{kind.name()} further down", onclick: move |_| daily.set(|s| s.tiles.order = moved(&s.tiles, kind, false)), Glyph { icon: Icon::Back, size: 20 } }
                }
            }
        }
        p { class: "fine", "A tile is only there on days with a value." }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_and_choice() {
        let mut t = Tiles::default();
        assert_eq!(chosen(&t), TILES);
        t.order = moved(&t, TILES[1], true);
        t.hidden.push(TILES[0].key().into());
        assert_eq!(chosen(&t)[..2], [TILES[1], TILES[2]]);
        assert_eq!(moved(&t, TILES[1], true), t.order, "already the first");
        let old = Tiles { order: vec![TILES[5].key().into()], ..Tiles::default() };
        assert_eq!(chosen(&old)[..2], [TILES[5], TILES[0]]);
    }
}
