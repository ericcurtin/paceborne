// SPDX-License-Identifier: Apache-2.0
//! Who sent what, when it last did, and whom to trust first for each kind of value.

use super::{
    data::Daily,
    parts::{Wait, Why},
};
use crate::{
    model::{ago, App, Screen},
    screens::fresh::use_sent,
    system::origin_name,
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row},
    },
};
use dioxus::prelude::*;
use paceborne_health::{merge, Kind};
use paceborne_words::{rsx, say};
use std::collections::BTreeMap;

/// The name under which the order of the nights is kept.
pub const SLEEP: &str = "sleep";

fn name_of(key: &str) -> &'static str {
    if key == SLEEP {
        return "Sleep";
    }
    Kind::from_key(key).map_or("Other", Kind::name)
}

/// Puts `origin` one place higher.
fn higher(names: &[String], origin: &str) -> Vec<String> {
    let mut names = names.to_vec();
    if let Some(i) = names.iter().position(|n| n == origin).filter(|i| *i > 0) {
        names.swap(i, i - 1);
    }
    names
}

/// The sources of each kind with the end of their newest value. All origins of the phone are one source.
fn by_kind(sent: &[(String, String, i64)]) -> BTreeMap<String, Vec<(String, i64)>> {
    let mut kinds: BTreeMap<String, Vec<(String, i64)>> = BTreeMap::new();
    for (kind, origin, ms) in sent {
        let list = kinds.entry(kind.clone()).or_default();
        let origin = merge::source(origin);
        match list.iter_mut().find(|o| o.0 == origin) {
            Some(known) => known.1 = known.1.max(*ms),
            None => list.push((origin.into(), *ms)),
        }
    }
    kinds
}

fn sort(names: &mut [(String, i64)], order: &[String]) {
    names.sort_by_key(|o| (merge::rank(order, &o.0), -o.1));
}

#[component]
pub fn SourcesPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let sent = use_sent(app);
    let sent = sent.read();
    let Some(sent) = sent.as_ref() else { return rsx! { Head { title: "Sources" } Wait {} } };
    let kinds = by_kind(sent);
    let mut origins: BTreeMap<String, (i64, Vec<&'static str>)> = BTreeMap::new();
    for (kind, list) in &kinds {
        for (origin, ms) in list {
            let o = origins.entry(origin.clone()).or_default();
            o.0 = o.0.max(*ms);
            o.1.push(name_of(kind));
        }
    }
    let general = app.profile.read().origins.clone();
    let mut all: Vec<(String, i64)> = origins.iter().map(|(o, v)| (o.clone(), v.0)).collect();
    sort(&mut all, &general);
    let names: Vec<String> = all.iter().map(|o| o.0.clone()).collect();
    let own = daily.settings.read().order.clone();
    let several: Vec<_> = kinds
        .into_iter()
        .filter(|(_, o)| o.len() > 1)
        .map(|(kind, mut o)| {
            let order = own.get(&kind).unwrap_or(&general);
            sort(&mut o, order);
            (kind, o, !order.is_empty())
        })
        .collect();
    rsx! {
        Head { title: "Sources" }
        if all.is_empty() {
            section { class: "card", Empty { icon: Icon::Link, title: "No source yet", text: "Values that you write down yourself and those of your trackers are listed here." } }
        } else {
            section {
                div { class: "section-head sub", h2 { "For all values" } }
                div { class: "rows",
                    for (i, (origin, ms)) in all.iter().enumerate() {
                        div { key: "{origin}", class: "row",
                            span { class: "row-text", b { "{origin_name(origin)}" } span { "Newest value {ago(*ms)}" } span { "{list(&origins[origin].1)}" } }
                            if i > 0 {
                                button { class: "icon-button up", "aria-label": "Trust {origin_name(origin)} more", onclick: {
                                    let new = higher(&names, origin);
                                    move |_| { let new = new.clone(); app.set(|p| p.origins = new); app.reload(); }
                                }, Glyph { icon: Icon::Back, size: 20 } }
                            }
                        }
                    }
                }
                p { class: "fine after", "When several sources saw the same walk, only the upper one is counted for that quarter of an hour. The arrow moves a source up. As long as you have not chosen, a tracker comes before the phone, then the source that saw more of the day, and for single values the newest one." }
                Why { topic: "sources", text: "How sources are joined" }
            }
            for (kind, list, chosen) in several {
                section { key: "{kind}",
                    div { class: "section-head sub",
                        h2 { "{name_of(&kind)}" }
                        if own.contains_key(&kind) {
                            button { class: "text-button", onclick: { let kind = kind.clone(); move |_| { daily.set(|s| { s.order.remove(&kind); }); app.reload(); } }, "As above" }
                        }
                    }
                    div { class: "rows",
                        for (i, (origin, ms)) in list.iter().enumerate() {
                            div { key: "{origin}", class: "row",
                                span { class: "row-text", b { if chosen { "{i + 1}. " } "{origin_name(origin)}" } span { "Newest value {ago(*ms)}" } }
                                if i > 0 {
                                    button { class: "icon-button up", "aria-label": "Trust {origin_name(origin)} more for this value", onclick: {
                                        let kind = kind.clone();
                                        let new = higher(&list.iter().map(|l| l.0.clone()).collect::<Vec<_>>(), origin);
                                        move |_| { let (kind, new) = (kind.clone(), new.clone()); daily.set(|s| { s.order.insert(kind, new); }); app.reload(); }
                                    }, Glyph { icon: Icon::Back, size: 20 } }
                                }
                            }
                        }
                    }
                }
            }
        }
        if crate::system::IS_ANDROID {
            div { class: "rows", Row { icon: Icon::Link, title: "Trackers and Health Connect", onclick: move |()| app.open(Screen::Connect) } }
        }
    }
}

fn list(kinds: &[&str]) -> String {
    let mut kinds = kinds.to_vec();
    kinds.dedup();
    match kinds.len() {
        0..=4 => kinds.join(", "),
        n => say!("{} and {} more", kinds[..3].join(", "), n - 3),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phone_is_one_source() {
        let sent = |origin: &str, ms: i64| ("steps".to_string(), origin.to_string(), ms);
        let all =
            [sent("android", 5), sent("com.maker", 7), sent("com.android.healthconnect.phone.0123456789abcdef", 9)];
        assert_eq!(by_kind(&all)["steps"], [("android".to_string(), 9), ("com.maker".to_string(), 7)]);
    }

    #[test]
    fn moves_one_source_up() {
        let names: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(higher(&names, "c"), ["a", "c", "b"]);
        assert_eq!(higher(&names, "a"), ["a", "b", "c"]);
        assert_eq!(higher(&names, "x"), ["a", "b", "c"]);
    }
}
