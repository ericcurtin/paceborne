// SPDX-License-Identifier: Apache-2.0
//! How new the values are: the looks into the health store while the app is open, the age of what
//! the sources sent, and what to do when one of them went silent.

use super::daily::parts::Wait;
use crate::{
    model::{ago, day_name, local_day, App, Screen},
    system::{self, origin_name, HealthRead},
    ui::icons::{Glyph, Icon},
};
use dioxus::prelude::*;
use paceborne_health::{
    merge,
    sharing::{only_the_phone, sharing, Sharing},
};
use paceborne_tracker::link::now_ms;
use paceborne_words::{rsx, say, value};
use serde_json::json;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const EVERY: Duration = Duration::from_secs(30);

/// Somebody touched "Read now" and waits for an answer.
static BY_HAND: AtomicBool = AtomicBool::new(false);

/// Asks for what is new since the last time. Without news this is one short question.
pub fn look(mut app: App, by_hand: bool) {
    if *app.sample.peek() || (*app.reading.peek() && !by_hand) || !super::connect::may_read(app) {
        return;
    }
    if by_hand {
        BY_HAND.store(true, Ordering::Relaxed);
    }
    app.reading.set(true);
    system::ask(json!({ "do": "health-read", "force": by_hand }));
}

/// The answer to a look.
pub fn take(mut app: App, read: &HealthRead) {
    app.reading.set(false);
    app.looked.set(true);
    let by_hand = BY_HAND.swap(false, Ordering::Relaxed);
    if read.count > 0 {
        app.reload();
    }
    if !read.failed.is_empty() && read.count == 0 && (by_hand || system::IS_IPHONE) {
        app.warn(if system::IS_IPHONE {
            "The iPhone gave no health data. A copy of Paceborne that was signed without the right to read it cannot do so."
        } else {
            "Health Connect did not answer. Paceborne tries again later."
        });
    } else if by_hand && read.count == 0 {
        app.say("There is nothing new.");
    }
}

/// Pages that show the values of a day.
fn has_values(screen: &Screen) -> bool {
    matches!(screen, Screen::Today | Screen::Health | Screen::Kind(_) | Screen::Sleep | Screen::Daily(_))
}

/// Looks every half a minute while such a page is seen.
pub fn use_looks(app: App) {
    let seen = use_memo(move || *app.awake.read() && has_values(&app.screen()));
    use_resource(move || {
        let on = system::IS_PHONE && *seen.read();
        async move {
            if !on {
                return;
            }
            loop {
                tokio::time::sleep(EVERY).await;
                look(app, false);
                super::connect::count(app);
            }
        }
    });
}

/// The newest value of the sources that sent something lately, and a button to read now.
#[component]
pub fn Newest() -> Element {
    let app = use_context::<App>();
    if !system::IS_PHONE {
        return rsx! {};
    }
    // The ages are written anew after every look.
    let reading = *app.reading.read();
    let text = ages(&app.origins.read(), now_ms());
    if text.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "newest",
            button { class: "text-button", onclick: move |_| app.open(Screen::Connect), "{text}" }
            button { class: "icon-button", "aria-label": "Read the health data now", disabled: reading, onclick: move |_| look(app, true), Glyph { icon: Icon::Loop, size: 18 } }
        }
    }
}

/// `Tracker 12 min ago, This phone just now`, for the two newest of the last month.
fn ages(origins: &[(String, i64)], now_ms: i64) -> String {
    let lately = |o: &&(String, i64)| o.0 != "paceborne" && now_ms - o.1 < 31 * 86_400_000;
    let mut two: Vec<(&str, i64)> = Vec::new();
    for (origin, ms) in origins.iter().filter(lately) {
        let origin = merge::source(origin);
        if two.len() < 2 && two.iter().all(|o| o.0 != origin) {
            two.push((origin, *ms));
        }
    }
    two.iter().map(|(o, ms)| format!("{} {}", value(&origin_name(o)), ago(*ms))).collect::<Vec<_>>().join(", ")
}

/// Kind of value, source and end of the newest record, read again whenever new values came in. Years of
/// values take more than a second to go through, so nothing waits for it.
pub fn use_sent(app: App) -> Resource<Vec<(String, String, i64)>> {
    use_resource(move || {
        let _ = app.news.read();
        async move { app.aside(|store| store.deliveries().unwrap_or_default()).await.unwrap_or_default() }
    })
}

/// What each tracker passed on last. It says so when one stopped.
#[component]
pub fn Shared(others: bool) -> Element {
    let app = use_context::<App>();
    let sent = use_sent(app);
    let sent = sent.read();
    let Some(sent) = sent.as_deref() else { return rsx! { Wait {} } };
    let now = now_ms();
    let list = sharing(sent, now);
    let phone = only_the_phone(sent, now);
    rsx! {
        if phone {
            section { class: "card notice",
                span { class: "tile-name", Glyph { icon: Icon::Alert, size: 18 } "Only this phone counts your steps" }
                p { if list.is_empty() && !others { "No tracker has sent steps yet. If you wear one, install the app of its maker and connect it as told below." } else { "No tracker has sent steps for two days or more. What you see comes from the phone in your pocket." } }
            }
        }
        for s in list {
            section { key: "{s.origin}", class: if s.stopped(now) { "card notice" } else { "card" },
                h2 { "{origin_name(&s.origin)}" }
                if s.stopped(now) { p { "It has stopped sharing." } }
                ul { class: "newest-list",
                    for l in s.lines.iter() {
                        li { key: "{l.name}", b { "{l.name}: " } if l.silent { "last one {day_name(local_day(l.newest_ms))}" } else { "{ago(l.newest_ms)}" } }
                    }
                }
                if let Some(text) = advice(&s, now) { p { "{text}" } }
                if s.silent().next().is_some() && system::IS_ANDROID {
                    button { class: "button small", onclick: {
                        let package = s.origin.clone();
                        move |_| { system::ask(json!({ "do": "open-app", "package": package.clone() })); }
                    }, "Open {origin_name(&s.origin)}" }
                }
            }
        }
    }
}

fn advice(s: &Sharing, now_ms: i64) -> Option<String> {
    let silent: Vec<String> = s.silent().map(|l| l.name.to_lowercase()).collect();
    if s.stopped(now_ms) {
        Some("Open the app of the maker and finish its Health Connect set-up. Look there for a page that is still open or a switch that is off, then let it fetch the tracker.".into())
    } else if silent.is_empty() {
        None
    } else {
        Some(say!(
            "Other values still come. If you wore the tracker, open the app of the maker and allow it to share {} too.",
            listed(&silent)
        ))
    }
}

/// `steps, heart rate and sleep`
fn listed(names: &[String]) -> String {
    match names {
        [first @ .., last] if !first.is_empty() => say!("{} and {last}", first.join(", ")),
        _ => names.concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_newest_sources_tell_their_age() {
        let now = now_ms();
        let minutes = |m: i64| now - m * 60_000;
        let all = [
            ("com.android.healthconnect.phone.0123456789abcdef".to_string(), minutes(0)),
            ("android".to_string(), minutes(1)),
            ("paceborne".to_string(), minutes(1)),
            ("Tracker".to_string(), minutes(12)),
            ("Scales".to_string(), minutes(300)),
        ];
        assert_eq!(ages(&all, now), "This phone just now, Tracker 12 min ago");
        assert_eq!(ages(&all[3..4], now + 40 * 86_400_000), "", "too long ago to be worth a line");
        assert_eq!(ages(&[], now), "");
    }

    #[test]
    fn looks_only_while_values_are_seen() {
        assert!(has_values(&Screen::Today) && has_values(&Screen::Health) && has_values(&Screen::Sleep));
        assert!(!has_values(&Screen::Live) && !has_values(&Screen::Settings) && !has_values(&Screen::Connect));
    }

    #[test]
    fn says_what_to_do_about_a_silent_tracker() {
        let now = 1_000_000_000_000;
        let sent = |kind: &str, days: i64| (kind.to_string(), "com.maker".to_string(), now - days * 86_400_000);
        let one = |all: &[_]| advice(&sharing(all, now)[0], now);
        assert!(one(&[sent("heart", 200)]).unwrap().contains("finish its Health Connect set-up"));
        assert!(one(&[sent("heart", 200), sent("steps", 0)]).unwrap().contains("share heart rate too"));
        assert_eq!(one(&[sent("heart", 0), sent("steps", 0)]), None);
        assert_eq!(listed(&["steps", "heart rate", "sleep"].map(String::from)), "steps, heart rate and sleep");
    }
}
