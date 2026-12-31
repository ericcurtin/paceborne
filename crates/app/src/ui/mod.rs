// SPDX-License-Identifier: Apache-2.0
pub mod body;
pub mod charts;
pub mod icons;
pub mod map;
pub mod parts;
pub mod pictures;

pub const CSS: &str = concat!(
    include_str!("../../assets/app.css"),
    include_str!("../../assets/training.css"),
    include_str!("../../assets/map.css"),
    include_str!("../../assets/daily.css"),
    include_str!("../../assets/data.css"),
    include_str!("../../assets/friends.css")
);

/// A number with its word: "1 day", "3 days".
pub fn counted(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// Writes into a text input. Its own value belongs to the person who types: drawing it again after
/// every letter loses some of them on a busy device.
pub fn put(id: &str, text: &str) {
    let (id, text) = (serde_json::json!(id), serde_json::json!(text));
    dioxus::prelude::document::eval(&format!("const e = document.getElementById({id}); if (e) e.value = {text};"));
}
