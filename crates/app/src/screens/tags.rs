// SPDX-License-Identifier: Apache-2.0
//! Words on an activity: a few ready ones, and any that the user makes up.

use crate::{
    model::App,
    ui::icons::{Glyph, Icon},
};
use dioxus::prelude::*;
use paceborne_core::Activity;
use paceborne_words::rsx;

const KEY: &str = "tags";
const READY: [&str; 6] = ["Long run", "Workout", "Recovery", "With a dog", "With a child", "For a good cause"];
pub const RACE: &str = "Race";
const COMMUTE: &str = "Commute";
const FIELD: &str = "new-tag";

pub fn of(a: &Activity) -> Vec<String> {
    let mut tags = Vec::new();
    tags.extend(a.race.then(|| RACE.to_string()));
    tags.extend(a.commute.then(|| COMMUTE.to_string()));
    tags.extend(own(a));
    tags
}

fn own(a: &Activity) -> Vec<String> {
    a.extra.get(KEY).and_then(|t| serde_json::from_value(t.clone()).ok()).unwrap_or_default()
}

/// Race and commute are known to other files and to the analysis, so they have their own place.
pub fn set(a: &mut Activity, tags: &[String]) {
    a.race = tags.iter().any(|t| t == RACE);
    a.commute = tags.iter().any(|t| t == COMMUTE);
    let rest: Vec<&String> = tags.iter().filter(|t| *t != RACE && *t != COMMUTE).collect();
    if rest.is_empty() {
        a.extra.remove(KEY);
    } else {
        a.extra.insert(KEY.into(), serde_json::json!(rest));
    }
}

/// Every tag in use, those used most first.
pub fn used(all: &[Activity]) -> Vec<String> {
    let mut count: Vec<(String, usize)> = Vec::new();
    for tag in all.iter().flat_map(of) {
        match count.iter_mut().find(|c| c.0 == tag) {
            Some(c) => c.1 += 1,
            None => count.push((tag, 1)),
        }
    }
    count.sort_by_key(|c| std::cmp::Reverse(c.1));
    count.into_iter().map(|c| c.0).collect()
}

/// Adds a tag, unless it is there in other letters.
fn add(tags: &mut Vec<String>, new: &str) {
    let new = new.split_whitespace().collect::<Vec<_>>().join(" ");
    if !new.is_empty() && !tags.iter().any(|t| t.to_lowercase() == new.to_lowercase()) {
        tags.push(new);
    }
}

#[component]
pub fn TagInput(tags: Signal<Vec<String>>) -> Element {
    let app = use_context::<App>();
    let known = use_hook(|| {
        let mut all: Vec<String> = [RACE, COMMUTE].into_iter().chain(READY).map(str::to_string).collect();
        for tag in used(&app.activities.peek()).iter().take(12) {
            add(&mut all, tag);
        }
        all
    });
    let mut new = use_signal(String::new);
    let mut list = known.clone();
    for tag in tags.read().iter() {
        add(&mut list, tag);
    }
    let mut enter = move || {
        // A ready one keeps its spelling.
        let mut every = known.clone();
        add(&mut every, &new.peek());
        let word = new.peek().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        if let Some(tag) = every.iter().find(|t| t.to_lowercase() == word) {
            add(&mut tags.write(), tag);
        }
        new.set(String::new());
        crate::ui::put(FIELD, "");
    };
    let mut enter_too = enter.clone();
    rsx! {
        div { class: "field", span { "Tags" }
            div { class: "chips",
                for tag in list {
                    button { key: "{tag}", class: "chip", style: "padding-left:1rem", "aria-pressed": "{tags.read().contains(&tag)}",
                        onclick: move |_| {
                            let mut tags = tags.write();
                            match tags.iter().position(|t| *t == tag) {
                                Some(i) => { tags.remove(i); }
                                None => tags.push(tag.clone()),
                            }
                        }, "{tag}" }
                }
            }
            div { class: "say",
                input { id: FIELD, "aria-label": "Another tag", placeholder: "Another tag", maxlength: "30", initial_value: "",
                    oninput: move |e| new.set(e.value()),
                    onkeydown: move |e| if e.key() == Key::Enter { enter() } }
                button { class: "icon-button", "aria-label": "Add the tag", disabled: new.read().trim().is_empty(), onclick: move |_| enter_too(), Glyph { icon: Icon::Plus } }
            }
        }
    }
}

#[component]
pub fn Tags(activity: Activity) -> Element {
    let tags = of(&activity);
    if tags.is_empty() {
        return rsx! {};
    }
    rsx! { div { class: "tags", for tag in tags { span { key: "{tag}", "{tag}" } } } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_come_back_as_they_were_set() {
        let mut a = Activity::default();
        let mut tags = vec!["Race".to_string()];
        add(&mut tags, "  with   Ada ");
        add(&mut tags, "race");
        set(&mut a, &tags);
        assert!(a.race && !a.commute);
        assert_eq!(of(&a), ["Race", "with Ada"]);
        assert_eq!(used(&[a.clone(), Activity { race: true, ..Activity::default() }]), ["Race", "with Ada"]);
        set(&mut a, &[]);
        assert!(!a.race && a.extra.is_empty());
    }
}
