// SPDX-License-Identifier: Apache-2.0
use super::{Page, Training};
use crate::{
    model::{App, Screen},
    screens::{tags, train::ActivityRow},
    ui::{
        icons::{sport as sport_icon, Glyph, Icon},
        parts::{Empty, Head, Segments},
    },
};
use dioxus::prelude::*;
use paceborne_core::{units::duration, Activity, Sport};
use paceborne_diary::gear::Gear;
use paceborne_train::find::{words_of, Order, Wanted};
use paceborne_words::{meant, rsx, say};

const STEP: usize = 40;
const FIELD: &str = "find-text";

/// What is looked for. It outlives the page, so that a look at one activity leads back to the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub text: String,
    pub sport: Option<Sport>,
    pub order: Order,
    shown: usize,
}

/// Opens the page with these words in place.
pub fn look_for(app: App, mut training: Training, text: String, sport: Option<Sport>) {
    training.look.set(Look { text, sport, ..Look::default() });
    app.open(Screen::Training(Page::Find));
}

/// The way to the page, above the list of activities.
#[component]
pub fn FindButton() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    rsx! {
        button { class: "find-button", onclick: move |_| look_for(app, training, String::new(), None),
            Glyph { icon: Icon::Find, size: 20 } "Find an activity"
        }
    }
}

fn summed(list: &[&Activity], app: App) -> String {
    let meters: f64 = list.iter().map(|a| a.summary.meters).sum();
    let seconds: f64 = list.iter().map(|a| a.summary.moving_s).sum();
    let count = if list.len() == 1 { "1 activity".to_string() } else { say!("{} activities", list.len()) };
    let way = if meters >= 10.0 {
        say!(" \u{b7} {}", app.profile.read().units.distance_named(meters))
    } else {
        String::new()
    };
    let time = if seconds < 36_000.0 { duration(seconds) } else { say!("{:.0}\u{a0}h", seconds / 3600.0) };
    say!("{count}{way} \u{b7} {time}")
}

#[component]
pub fn Find() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let mut look = training.look;
    let words = use_memo(move || {
        let gear: Vec<Gear> = app.store().borrow().kept().unwrap_or_default();
        let activities = app.activities.read();
        activities
            .iter()
            .map(|a| {
                let mut more = tags::of(a);
                more.extend(gear.iter().filter(|g| Some(&g.id) == a.gear.as_ref()).map(|g| g.name.clone()));
                words_of(a, &more.iter().map(String::as_str).collect::<Vec<_>>())
            })
            .collect::<Vec<_>>()
    });
    let activities = app.activities.read();
    let words = words.read();
    let now = look.read();
    let wanted = Wanted::new(&now.text);
    let hits: Vec<&Activity> =
        activities.iter().zip(words.iter()).filter(|(_, w)| wanted.fits(w)).map(|(a, _)| a).collect();
    let mut sports: Vec<(Sport, usize)> = Vec::new();
    for a in &hits {
        match sports.iter_mut().find(|s| s.0 == a.sport) {
            Some(s) => s.1 += 1,
            None => sports.push((a.sport, 1)),
        }
    }
    sports.sort_by_key(|s| std::cmp::Reverse(s.1));
    if let Some(s) = now.sport.filter(|s| !sports.iter().any(|(have, _)| have == s)) {
        sports.insert(0, (s, 0));
    }
    let mut list: Vec<&Activity> = hits.into_iter().filter(|a| now.sport.is_none_or(|s| s == a.sport)).collect();
    let choices = Order::choices(now.sport);
    let chosen = choices.iter().position(|o| *o == now.order).unwrap_or(0);
    choices[chosen].sort(&mut list);
    let shown = now.shown.max(STEP);
    let mut change = move |change: &dyn Fn(&mut Look)| {
        let mut l = look.write();
        change(&mut l);
        l.shown = 0;
    };
    rsx! {
        Head { title: "Find an activity" }
        label { class: "field find-field",
            span { "Words, a month or a day" }
            input { id: FIELD, r#type: "search", enterkeyhint: "search", autocomplete: "off", spellcheck: "false", placeholder: "hills, November, race",
                initial_value: "{now.text}", oninput: move |e| change(&|l| l.text = e.value()),
                onmounted: move |_| {
                    if look.peek().text.is_empty() {
                        document::eval(&format!("document.getElementById('{FIELD}')?.focus({{preventScroll:true}})"));
                    }
                }
            }
        }
        if sports.len() > 1 || now.sport.is_some() {
            div { class: "chips", role: "group", "aria-label": "Sport",
                button { class: "chip", style: "padding-left:1rem", "aria-pressed": "{now.sport.is_none()}", onclick: move |_| change(&|l| l.sport = None), "All" }
                for (s, n) in sports {
                    button { key: "{s.key()}", class: "chip", "aria-pressed": "{now.sport == Some(s)}", onclick: move |_| change(&|l| l.sport = Some(s)),
                        Glyph { icon: sport_icon(s), size: 20 } "{s.name()}" small { "{n}" }
                    }
                }
            }
        }
        if list.is_empty() {
            div { class: "card",
                Empty { icon: Icon::Find, title: "Nothing found", text: "Names, notes, tags, sports, gear and dates are looked at. Fewer words find more.",
                    button { class: "button second", onclick: move |_| {
                        look.set(Look::default());
                        document::eval(&format!("const f = document.getElementById('{FIELD}'); f.value = ''; f.focus()"));
                    }, "Show all" }
                }
            }
        } else {
            Segments { label: meant("Order (of a list)"), options: choices.iter().map(|o| o.name().to_string()).collect::<Vec<_>>(), chosen, onchange: move |i: usize| change(&|l| l.order = choices[i]) }
            section {
                p { class: "muted find-sum", "aria-live": "polite", "{summed(&list, app)}" }
                div { class: "rows",
                    for a in list.iter().take(shown) { ActivityRow { key: "{a.id}", activity: (*a).clone() } }
                }
            }
            if list.len() > shown {
                button { class: "button second full", onclick: move |_| look.write().shown = shown + 60, "Show more" }
            }
        }
    }
}
