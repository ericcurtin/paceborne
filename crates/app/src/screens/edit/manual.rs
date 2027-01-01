// SPDX-License-Identifier: Apache-2.0
use crate::{
    model::{midnight, today, year, App, Screen},
    ui::parts::Head,
};
use chrono::{Local, NaiveDate, NaiveTime, Offset as _, TimeZone as _, Timelike as _};
use dioxus::prelude::*;
use paceborne_core::{splits::calories, sport::Rate, Activity, Sport, Summary};
use paceborne_words::{rsx, say};

/// `45` are minutes, `1:05` hours and minutes, `42:10` minutes and seconds, `1:02:30` all three.
pub fn seconds(text: &str) -> Option<f64> {
    let parts: Vec<u32> = text.trim().split(':').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let s = match parts[..] {
        [m] => m.checked_mul(60)?,
        // Nobody types 42 hours. Up to nine it is hours; the page says how it was read.
        [m, s] if m > 9 && s < 60 => m.checked_mul(60)? + s,
        [h, m] if m < 60 => h.checked_mul(3600)? + m * 60,
        [h, m, s] if m < 60 && s < 60 => h.checked_mul(3600)? + m * 60 + s,
        _ => return None,
    };
    (1..=7 * 86_400).contains(&s).then_some(f64::from(s))
}

fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite() && *v >= 0.0)
}

/// An activity that was not recorded.
#[component]
pub fn Manual() -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let mut sport = use_signal(|| app.profile.peek().last_sport);
    // An hour ago, as the first guess for the start: what is typed in later has ended by now.
    let guess = use_hook(|| Local::now() - chrono::TimeDelta::hours(1));
    let mut day = use_signal(|| guess.date_naive().to_string());
    let mut time = use_signal(|| guess.format("%H:%M").to_string());
    let mut length = use_signal(String::new);
    let mut way = use_signal(String::new);
    let mut heart = use_signal(String::new);
    let mut name = use_signal(String::new);
    let mut note = use_signal(String::new);
    let mut felt = use_signal(|| None::<u8>);
    let mut wrong = use_signal(|| None::<String>);
    let has_way = sport.read().rate() != Rate::None;
    let build = move || -> Result<Activity, String> {
        let date: NaiveDate = day.read().parse().map_err(|_| "Choose the day.")?;
        let clock = NaiveTime::parse_from_str(&time.read(), "%H:%M")
            .or_else(|_| NaiveTime::parse_from_str(&time.read(), "%H:%M:%S"))
            .map_err(|_| "Choose the time it began.")?;
        let start_ms = Local.from_local_datetime(&date.and_time(clock)).earliest().map_or_else(
            || midnight(date) + i64::from(clock.num_seconds_from_midnight()) * 1000,
            |t| t.timestamp_millis(),
        );
        let moving_s = seconds(&length.read()).ok_or("Write the time as minutes, or as 1:05:00.")?;
        let now = paceborne_tracker::link::now_ms();
        if start_ms + (moving_s * 1000.0) as i64 > now + 60_000 {
            return Err("It cannot end in the future.".into());
        }
        let sport = *sport.read();
        let meters = match way.read().trim() {
            text if text.is_empty() || !has_way => 0.0,
            text => number(text).ok_or("The distance is not a number.")? * units.long(),
        };
        let speed = (meters > 0.0).then_some(meters / moving_s);
        if speed.is_some_and(|v| v > f64::from(sport.top_speed())) {
            return Err(say!(
                "That is too fast for {}. Look at the time and the distance.",
                sport.name().to_lowercase()
            ));
        }
        let avg_heart = match heart.read().trim() {
            "" => None,
            text => {
                Some(number(text).filter(|h| (30.0..=230.0).contains(h)).ok_or("A heart rate is between 30 and 230.")?)
            }
        };
        let body = app.profile.read().body(year());
        Ok(Activity {
            id: paceborne_store::new_id(start_ms),
            sport,
            name: name.read().trim().into(),
            note: note.read().trim().into(),
            start_ms,
            offset_min: Local
                .timestamp_millis_opt(start_ms)
                .earliest()
                .map_or(0, |t| t.offset().fix().local_minus_utc() / 60),
            source: paceborne_diary::SOURCE.into(),
            origin: paceborne_diary::ORIGIN.into(),
            felt: *felt.read(),
            summary: Summary {
                meters,
                moving_s,
                elapsed_s: moving_s,
                avg_speed: speed,
                avg_heart,
                kcal: Some(calories(sport, moving_s, speed, avg_heart, body).round()),
                ..Summary::default()
            },
            ..Activity::default()
        })
    };
    let save = move |_| match build() {
        Err(why) => wrong.set(Some(why)),
        Ok(activity) => {
            if app.store().borrow().save(&activity, None).is_err() {
                return app.warn("It could not be saved. Is the storage full?");
            }
            app.reload();
            app.back();
            app.open(Screen::Activity(activity.id));
        }
    };
    let words = ["Very easy", "Easy", "Moderate", "Hard", "All out"];
    rsx! {
        Head { title: "Add an activity", sub: "One that you did not record" }
        section { class: "card form",
            label { class: "field", span { "Sport" }
                select { onchange: move |e| if let Some(s) = Sport::from_key(&e.value()) { sport.set(s) },
                    for &s in Sport::ALL { option { key: "{s.key()}", value: "{s.key()}", selected: *sport.read() == s, "{s.name()}" } }
                }
            }
            div { class: "pair",
                label { class: "field", span { "Day" }
                    input { r#type: "date", max: "{today()}", value: "{day}", oninput: move |e| day.set(e.value()) }
                }
                label { class: "field", span { "Began at" }
                    input { r#type: "time", value: "{time}", oninput: move |e| time.set(e.value()) }
                }
            }
            div { class: "pair",
                label { class: "field", span { "Time" }
                    input { inputmode: "numeric", placeholder: "45 or 1:05:00", initial_value: "{length}", oninput: move |e| length.set(e.value()) }
                    if let Some(s) = seconds(&length.read()) { small { "{paceborne_core::units::clock(s)}" } }
                }
                if has_way {
                    label { class: "field", span { "Distance, {units.long_name()}" }
                        input { inputmode: "decimal", placeholder: "optional", initial_value: "{way}", oninput: move |e| way.set(e.value()) }
                    }
                }
            }
            label { class: "field", span { "Average heart rate" }
                input { inputmode: "numeric", placeholder: "optional", initial_value: "{heart}", oninput: move |e| heart.set(e.value()) }
            }
            div { class: "field", span { "How did it feel?" }
                div { class: "chips",
                    for (i, word) in words.iter().enumerate() {
                        button { key: "{word}", class: "chip", style: "padding-left:1rem", "aria-pressed": "{*felt.read() == Some(i as u8 * 2 + 2)}",
                            onclick: move |_| felt.set(Some(i as u8 * 2 + 2)), "{word}" }
                    }
                }
            }
            label { class: "field", span { "Name" }
                input { initial_value: "{name}", placeholder: "optional", maxlength: "80", oninput: move |e| name.set(e.value()) }
            }
            label { class: "field", span { "Note" }
                textarea { rows: "3", initial_value: "{note}", maxlength: "2000", oninput: move |e| note.set(e.value()) }
            }
            if let Some(why) = wrong.read().as_ref() { p { class: "failure", role: "alert", "{why}" } }
            button { class: "button full", onclick: save, "Save" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_time() {
        assert_eq!(seconds("45"), Some(2700.0));
        assert_eq!(seconds("1:05"), Some(3900.0));
        assert_eq!((seconds("42:10"), seconds("9:30")), (Some(2530.0), Some(34_200.0)));
        assert_eq!(seconds("1:02:30"), Some(3750.0));
        assert_eq!((seconds("1:75"), seconds(""), seconds("0"), seconds("99999999999")), (None, None, None, None));
        assert_eq!((number("5,25"), number("-1"), number("nan")), (Some(5.25), None, None));
    }
}
