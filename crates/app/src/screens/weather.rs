// SPDX-License-Identifier: Apache-2.0
//! The weather of an activity and of the day. Both are off until they are switched on.

use crate::{
    model::{today, App},
    ui::parts::{Stat, Switch},
};
use dioxus::prelude::*;
use paceborne_core::{geo::Pos, Activity, Units};
use paceborne_map::net::{Ask, Fetch, Http};
use paceborne_train::weather::{address, days_address, read, read_days, Day, Weather, KEY, SOURCE};
use serde::{Deserialize, Serialize};

pub fn of(activity: &Activity) -> Option<Weather> {
    serde_json::from_value(activity.extra.get(KEY)?.clone()).ok()
}

#[component]
pub fn Setting() -> Element {
    let app = use_context::<App>();
    rsx! {
        Switch {
            title: "Weather of your activities",
            text: "When you open an outdoor activity, {SOURCE} gets its day and its place, rounded to about 10 km. Nothing else is sent.",
            on: app.profile.read().weather,
            onchange: move |on| app.set(|p| p.weather = on),
        }
    }
}

const DAYS: &str = "forecast";
/// A forecast that is older is asked for again.
const FRESH_MS: i64 = 3 * 3_600_000;

#[component]
pub fn DaySetting() -> Element {
    let app = use_context::<App>();
    rsx! {
        Switch {
            title: "Weather of the day",
            text: "The coach tells what the day brings. For that {SOURCE} gets the place of your last outdoor activity, rounded to about 10 km, at most every three hours.",
            on: app.profile.read().forecast,
            onchange: move |on| app.set(|p| p.forecast = on),
        }
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Asked {
    at_ms: i64,
    days: Vec<Day>,
}

#[derive(Clone, Default, PartialEq)]
pub struct Forecast {
    pub days: Vec<Day>,
    /// Why there is none, where somebody waits for it.
    pub missing: Option<&'static str>,
}

/// Never asked for the sample, which has a rainy day of its own.
fn made_up() -> Vec<Day> {
    let day = |n, low, high, rain, chance, code| Day {
        day: today() + chrono::Days::new(n),
        low,
        high,
        rain: Some(rain),
        chance: Some(chance),
        wind: Some(7.5),
        code: Some(code),
    };
    vec![day(0, 4.2, 9.1, 2.4, 70.0, 61), day(1, -1.4, 6.0, 0.6, 45.0, 3)]
}

/// Today and tomorrow, as they were asked for last.
pub fn use_forecast() -> Signal<Forecast> {
    let app = use_context::<App>();
    let on = use_memo(move || app.profile.read().forecast);
    let mut known = use_signal(Forecast::default);
    use_resource(move || async move {
        if !on() {
            return known.set(Forecast::default());
        }
        if *app.sample.peek() {
            return known.set(Forecast { days: made_up(), missing: None });
        }
        let now = chrono::Utc::now().timestamp_millis();
        let old: Asked = app.store().borrow().get(DAYS).unwrap_or_default();
        known.set(Forecast { days: old.days, missing: None });
        if (0..FRESH_MS).contains(&(now - old.at_ms)) {
            return;
        }
        let mut say = |why| known.write().missing = Some(why);
        let Some(pos) = crate::ways::last_place(app) else {
            return say("The weather needs one outdoor activity with a way, to know the area.");
        };
        let answer = tokio::task::spawn_blocking(move || {
            Http::default().fetch(&Ask { url: &days_address(pos), ..Ask::default() })
        });
        let days = match answer.await {
            Ok(Ok(a)) if a.status == 200 => read_days(&a.body),
            _ => Vec::new(),
        };
        if days.is_empty() {
            return say("The weather could not be loaded.");
        }
        let _ = app.store().borrow().put(DAYS, &Asked { at_ms: now, days: days.clone() });
        known.set(Forecast { days, missing: None });
    });
    known
}

/// Shows what is known, and asks once for what is not.
#[component]
pub fn WeatherCard(activity: Activity, first: Pos) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let known = of(&activity);
    let mut failed = use_signal(|| false);
    let (id, start, missing) = (activity.id.clone(), activity.start_ms, known.is_none());
    use_future(move || {
        let id = id.clone();
        async move {
            if !missing || !app.profile.peek().weather || *app.sample.peek() {
                return;
            }
            let Some(url) = address(first, start, chrono::Utc::now().timestamp_millis()) else { return };
            let answer =
                tokio::task::spawn_blocking(move || Http::default().fetch(&Ask { url: &url, ..Ask::default() })).await;
            let found = answer.ok().and_then(Result::ok).filter(|a| a.status == 200).and_then(|a| read(&a.body, start));
            let (Some(w), Some(mut now)) = (found, app.activity(&id)) else { return failed.set(true) };
            if let Ok(value) = serde_json::to_value(w) {
                now.extra.insert(KEY.into(), value);
                app.save_activity(now);
            }
        }
    });
    let Some(w) = known else {
        return rsx! {
            if failed() { p { class: "fine", "The weather could not be loaded. It is tried again when you come back to this page." } }
        };
    };
    let imperial = units == Units::Imperial;
    let (warmth, degree) = if imperial { (w.celsius * 1.8 + 32.0, "\u{b0}F") } else { (w.celsius, "\u{b0}C") };
    let speed = |v: f64| if imperial { v * 2.236_94 } else { v * 3.6 };
    rsx! {
        section { class: "card",
            h2 { "Weather at the start" }
            dl { class: "stats",
                Stat { name: w.sky().unwrap_or("Temperature"), value: "{warmth.round()}", unit: degree }
                if let Some(v) = w.wind {
                    Stat { name: w.wind_from().map_or_else(|| "Wind".to_string(), |n| format!("Wind from {n}")), value: "{speed(v).round()}", unit: if imperial { "mph" } else { "km/h" } }
                }
                if let Some(h) = w.humidity { Stat { name: "Humidity", value: "{h.round()}", unit: "%" } }
                if let Some(r) = w.rain.filter(|r| *r > 0.0) { Stat { name: "Rain in that hour", value: "{r:.1}", unit: "mm" } }
            }
            p { class: "fine", "From a weather model for the area, not measured where you were. Weather data by {SOURCE}, CC BY 4.0." }
        }
    }
}
