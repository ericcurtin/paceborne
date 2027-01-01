// SPDX-License-Identifier: Apache-2.0
//! Changing what was recorded, adding what was not, and the gear.

pub mod change;
pub mod gear;
pub mod manual;

use crate::{
    model::{ago, local, App},
    ui::{
        icons::{sport, Icon},
        parts::{Empty, Head, Row},
    },
};
use dioxus::prelude::*;
use paceborne_core::Activity;
use paceborne_words::{rsx, say, Dated};

/// How long a deleted activity can be brought back.
pub const BIN_DAYS: i64 = 30;

/// Where and when, for a list that is not grouped by weeks.
pub fn when(a: &Activity) -> String {
    local(a.start_ms, a.offset_min).said("%-d %B %Y, %H:%M")
}

#[component]
pub fn Bin() -> Element {
    let app = use_context::<App>();
    let version = app.activities;
    let list = use_memo(move || {
        version.read();
        app.store().borrow().bin().unwrap_or_default()
    });
    let list = list.read();
    let units = app.profile.read().units;
    rsx! {
        Head { title: "Deleted activities", sub: "Kept for {BIN_DAYS} days" }
        if list.is_empty() {
            Empty { icon: Icon::Trash, title: "Nothing here", text: "What you delete, crop, divide or join can be brought back from here." }
        } else {
            p { class: "muted", "Touch one to bring it back." }
            div { class: "rows",
                for (a, at) in list.iter().cloned() {
                    Row {
                        key: "{a.id}",
                        icon: sport(a.sport),
                        title: a.title(),
                        text: say!("{} \u{b7} deleted {}", when(&a), ago(at)),
                        value: units.distance_named(a.summary.meters),
                        onclick: move |()| app.undo(&a.id),
                    }
                }
            }
        }
    }
}
