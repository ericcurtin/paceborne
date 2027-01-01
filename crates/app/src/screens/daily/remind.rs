// SPDX-License-Identifier: Apache-2.0
//! Reminders: what is planned, handing it to the system, and the screen to choose them.

use super::{
    data::Daily,
    diary::medicine::due_now,
    parts::Field,
    sleep::{minute_of, time_field, WeekdayPick},
};
use crate::{
    model::{day_name, midnight, today, App, Screen},
    system,
    ui::{
        icons::Icon,
        parts::{Empty, Head, Row, Stepper, Switch},
    },
};
use chrono::{Datelike as _, Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_diary::{
    cycle,
    medicine::{self, State},
    water, Item,
};
use paceborne_drive::{
    reminders::{plan, usual_training, Day, Kind, Quiet, Reminder},
    What,
};
use paceborne_health::{active::HOUR_STEPS, usual, Kind as Value};
use paceborne_words::{rsx, t, value};
use serde_json::json;
use std::time::Duration;

/// Handed to the phone in advance, for the days on which nobody opens the app.
const AHEAD: u64 = 30;
/// Minutes in which a reminder that came due may still be shown.
const LATE: u32 = 15;

/// Where a tap on a reminder leads.
fn screen(kind: Kind) -> &'static str {
    match kind {
        Kind::Medicine => "daily:medicines",
        Kind::Bed => "sleep",
        Kind::Train => "train",
        Kind::Streak => "daily:aims",
        Kind::Move => "daily:active",
        Kind::Water => "daily:water",
        Kind::Weigh => "daily:weight",
        Kind::Journal => "daily:mood",
        Kind::Calm => "daily:calm",
        Kind::Cycle => "daily:cycle",
        Kind::Range => "health",
        Kind::Pulse => "kind:heart",
    }
}

fn icon(kind: Kind) -> Icon {
    match kind {
        Kind::Medicine => Icon::Alert,
        Kind::Bed => Icon::Moon,
        Kind::Train => Icon::Run,
        Kind::Streak => Icon::Flame,
        Kind::Move => Icon::Steps,
        Kind::Water => Icon::Water,
        Kind::Weigh => Icon::Scale,
        Kind::Journal => Icon::Edit,
        Kind::Calm => Icon::Lungs,
        Kind::Cycle => Icon::Moon,
        Kind::Range | Kind::Pulse => Icon::Pulse,
    }
}

/// Values that are measured in the night and stay much the same in one person.
const NIGHT: [Value; 5] = [Value::RestingHeart, Value::Hrv, Value::Breathing, Value::Oxygen, Value::SkinTemperature];

fn about(kind: Kind) -> &'static str {
    match kind {
        Kind::Medicine => "At the times of each medicine, also in quiet hours",
        Kind::Bed => "Half an hour before your bedtime, or the one that fits your need for sleep",
        Kind::Train => "Learned from your last eight weeks, half an hour before",
        Kind::Streak => "At 18:30, when a goal is still open after days in a row",
        Kind::Move => "Ten minutes before the hour ends. Only while the app is open",
        Kind::Water => "Every few hours until the goal is reached",
        Kind::Weigh => "In the morning on the days you choose",
        Kind::Journal => "In the evening, when nothing is written yet",
        Kind::Calm => "One minute of slow breathing",
        Kind::Range => {
            "At 10:00, when a value of the night left your usual range for two days or more. This is not an alarm"
        }
        Kind::Pulse => {
            "When values arrive that were beyond your limits at rest for ten minutes or more. That can be hours later: this is not an alarm"
        }
        Kind::Cycle => "Two days ahead, when the calendar has enough cycles. The notice does not say what it is about",
    }
}

/// The reminders of one day, today or later.
pub fn on(app: App, daily: Daily, day: NaiveDate) -> Vec<Reminder> {
    let settings = daily.settings.read();
    if settings.reminders.on.is_empty() {
        return Vec::new();
    }
    let known = daily.known.read();
    let diary = daily.diary.read();
    let now = due_now();
    let medicines = medicine::day(&diary.medicines, &diary.entries, day, now)
        .into_iter()
        .filter(|p| matches!(p.state, State::Later | State::Now))
        .map(|p| (p.due.minute, p.name))
        .collect();
    let mut d = Day { medicines, ..Day::default() };
    if let Some(k) = known.as_ref() {
        let bed = settings.bed.unwrap_or(k.bedtime.lights_out.rem_euclid(1440.0) as u32);
        d.bed = Some(if bed < 720 { bed + 1440 } else { bed });
        if settings.reminders.on.contains(&Kind::Cycle) {
            let warmth = k.numbers(Value::BodyTemperature);
            d.period =
                cycle::outlook(&diary.entries, &warmth, settings.cycle, false, today()).ok().map(|o| o.next.from);
        }
        d.train = usual_training(&k.trainings, day.weekday(), today());
        if day == today() {
            let units = app.profile.read().units;
            let wrote = |f: fn(&Item) -> bool| diary.entries.iter().any(|e| e.day() == day && f(&e.item));
            let male = super::known::body(&app.profile.read(), day).male;
            let aim = settings.water_ml.or(water::goal(male, 0.0).value).unwrap_or(2000.0);
            let streak = |g: &paceborne_drive::goals::Goal| {
                let open = !g.progress(&k.facts, super::aims::WEEK, day).is_reached();
                let n = g.streak(&k.facts, super::aims::WEEK, day).now;
                (open && n > 1 && g.every == paceborne_drive::goals::Every::Day)
                    .then(|| (g.what.text(g.target, units), n))
            };
            d.outside = NIGHT
                .into_iter()
                .filter(|kind| {
                    let n = usual::notice(*kind, &k.numbers(*kind), day);
                    n.is_ok_and(|n| n.place != usual::Place::Within && n.in_a_row >= 2)
                })
                .map(|kind| kind.name().to_string())
                .collect();
            if let (Some(b), Some((from, at))) = (k.beyond, settings.reminders.pulse_told) {
                if b.from_ms == from && at >= midnight(day) {
                    d.pulse = Some((((at - midnight(day)) / 60_000) as u32, b.high, b.minutes()));
                }
            }
            d.trained = k.trainings.iter().any(|t| t.0 == day);
            d.streak = settings.goals.iter().filter_map(streak).max_by_key(|s| s.1);
            d.drunk = k.facts.on(What::Water, day) >= aim;
            d.calm_done = k.facts.on(What::Calm, day) > 0.0;
            d.journal_done = wrote(|i| matches!(i, Item::Mood(_)));
            d.weighed = k.histories.get(&Value::Weight).is_some_and(|h| h.days.contains_key(&day));
            let hour = now.minute / 60;
            let steps = k.hours.get(&day).and_then(|h| h.get(hour as usize)).copied();
            d.sat = steps.filter(|s| *s < HOUR_STEPS && (8..20).contains(&hour)).map(|_| hour).into_iter().collect();
        }
    }
    // What came due while the app was opened stays: the system may be some minutes late to show it.
    plan(&settings.reminders, &d, day).into_iter().filter(|r| day > now.day || r.minute + LATE >= now.minute).collect()
}

/// Keeps the plan up to date: the phone wakes itself for it, on a computer the open app shows it.
pub fn follow(app: App, daily: Daily) {
    let mut last = use_signal(|| None::<String>);
    // Each time beyond the limits is told once, soon after its values came.
    use_effect(move || {
        let new = daily.known.read().as_ref().and_then(|k| k.beyond).map(|b| b.from_ms);
        let told = daily.settings.peek().reminders.pulse_told.map(|t| t.0);
        if let Some(from) = new.filter(|n| told != Some(*n)) {
            daily.set(|s| s.reminders.pulse_told = Some((from, super::data::now().0 + 120_000)));
        }
    });
    use_effect(move || {
        if !system::IS_PHONE || *app.sample.read() || daily.known.read().is_none() {
            return;
        }
        let plain = app.profile.read().plain_notices;
        let days = today().iter_days().take(AHEAD as usize);
        let list: Vec<_> = days
            .flat_map(|day| on(app, daily, day).into_iter().map(move |r| (day, r)))
            .map(|(day, r)| {
                // After midnight it is the next day.
                let day = day + Days::new(u64::from(r.minute / 1440));
                json!({ "day": day.to_string(), "minute": r.minute % 1440, "title": if plain { "Paceborne" } else { t(r.kind.title(daily.settings.peek().reminders.neutral)) }, "text": if plain { t("A reminder").into() } else { value(&r.text) }, "open": screen(r.kind) })
            })
            .collect();
        let text = json!(list).to_string();
        if last.peek().as_ref() != Some(&text) {
            system::ask(json!({ "do": "remind", "list": list }));
            last.set(Some(text));
        }
    });
    use_future(move || async move {
        if system::IS_PHONE {
            return;
        }
        let mut said = due_now();
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            let now = due_now();
            if now != said {
                said = now;
                for r in on(app, daily, now.day).into_iter().filter(|r| r.minute == now.minute) {
                    app.say(r.text);
                }
            }
        }
    });
}

#[component]
pub fn RemindersPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let settings = daily.settings.read().reminders.clone();
    let has = move |k: Kind| daily.settings.read().reminders.on.contains(&k);
    let turn = move |kind: Kind, yes: bool| {
        if yes && system::IS_PHONE && !system::has(system::NOTIFY) {
            system::request(&[system::NOTIFY]);
        }
        daily.set(|s| {
            s.reminders.on.retain(|k| *k != kind);
            if yes {
                s.reminders.on.push(kind);
            }
        });
    };
    let minutes = [settings.quiet.from, settings.quiet.to, settings.journal, settings.calm, settings.weigh];
    let fields = minutes.map(time_field);
    let [from, to, journal, calm, weigh] = [
        use_signal(|| fields[0].clone()),
        use_signal(|| fields[1].clone()),
        use_signal(|| fields[2].clone()),
        use_signal(|| fields[3].clone()),
        use_signal(|| fields[4].clone()),
    ];
    // Half a time while somebody types changes nothing.
    use_effect(move || {
        let read = |s: Signal<String>| minute_of(&s.read());
        let new = [read(from), read(to), read(journal), read(calm), read(weigh)];
        daily.set(|s| {
            let r = &mut s.reminders;
            r.quiet = Quiet { from: new[0].unwrap_or(r.quiet.from), to: new[1].unwrap_or(r.quiet.to) };
            r.journal = new[2].unwrap_or(r.journal);
            r.calm = new[3].unwrap_or(r.calm);
            r.weigh = new[4].unwrap_or(r.weigh);
        });
    });
    let days = [today(), today() + Days::new(1)].map(|day| (day, on(app, daily, day)));
    let none = days.iter().all(|d| d.1.is_empty());
    let refused = system::IS_PHONE && !settings.on.is_empty() && !app.phone.read().notifications;
    rsx! {
        Head { title: "Reminders" }
        p { class: "muted", if system::IS_PHONE { "All are off until you switch them on. They work without a network. The phone may show one some minutes late to save power." } else { "All are off until you switch them on. On this device they are shown while Paceborne is open." } }
        if refused {
            div { class: "card notice", p { "Notifications are switched off for Paceborne, so nothing can be shown." }
                button { class: "button small", onclick: move |_| system::act("app-settings"), "Open the settings of the phone" } }
        }
        div { class: "columns",
            div {
                div { class: "rows",
                    for kind in Kind::ALL {
                        Switch { key: "{kind:?}", title: kind.name(), text: about(kind), on: has(kind), onchange: move |yes| turn(kind, yes) }
                    }
                }
            }
            div {
                div { class: "rows", Switch { title: "Neutral words", text: "Notices do not name medicines or goals", on: settings.neutral, onchange: move |yes| daily.set(|s| s.reminders.neutral = yes) } }
                section { class: "card form",
                    h2 { "Quiet hours" }
                    div { class: "pair",
                        Field { label: "From", kind: "time", value: from }
                        Field { label: "To", kind: "time", value: to }
                    }
                    p { class: "fine", "Only medicines and the time for bed come through." }
                    div { class: "field", span { "At most in one day, medicines not counted" }
                        Stepper { label: "At most in one day", text: "{settings.most}", onstep: move |n: i32| daily.set(|s| s.reminders.most = s.reminders.most.saturating_add_signed(n as isize).clamp(1, 20)) }
                    }
                    if has(Kind::Water) {
                        div { class: "field", span { "Time between two drinks" }
                            Stepper { label: "Time between two drinks", text: "{settings.water_every} min", onstep: move |n: i32| daily.set(|s| s.reminders.water_every = s.reminders.water_every.saturating_add_signed(n * 30).clamp(60, 360)) }
                        }
                    }
                    if has(Kind::Pulse) {
                        div { class: "field", span { "Heart rate at rest below" }
                            Stepper { label: "Lower limit", text: "{settings.low} bpm", onstep: move |n: i32| daily.set(|s| s.reminders.low = s.reminders.low.saturating_add_signed(n * 5).clamp(30, 60)) }
                        }
                        div { class: "field", span { "Heart rate at rest above" }
                            Stepper { label: "Upper limit", text: "{settings.high} bpm", onstep: move |n: i32| daily.set(|s| s.reminders.high = s.reminders.high.saturating_add_signed(n * 5).clamp(90, 180)) }
                        }
                        p { class: "fine", "Athletes often have a low heart rate, and coffee, fever or worry raise it. Ask your doctor which limits suit you. With chest pain, fainting or trouble breathing call for help at once, whatever a tracker says." }
                    }
                    if has(Kind::Journal) || has(Kind::Cycle) { Field { label: "Mood and notes at", kind: "time", value: journal } }
                    if has(Kind::Calm) { Field { label: "A quiet minute at", kind: "time", value: calm } }
                    if has(Kind::Weigh) {
                        Field { label: "The scale at", kind: "time", value: weigh }
                        WeekdayPick { label: "Days for the scale", chosen: settings.weigh_on.clone(), onchange: move |d| daily.set(|s| s.reminders.weigh_on = d) }
                    }
                }
                section {
                    div { class: "section-head sub", h2 { "What is planned" } }
                    if none { div { class: "card", Empty { icon: Icon::Clock, title: "Nothing is planned", text: if settings.on.is_empty() { "All reminders are off." } else { "What is done already is left out." } } } }
                    else {
                        div { class: "rows",
                            for (day, list) in days {
                                for r in list {
                                    Row { key: "{day}{r.minute}{r.text}", icon: icon(r.kind), title: r.text.clone(), text: format!("{}, {}", day_name(day), time_field(r.minute)), onclick: move |()| if let Some(s) = Screen::from_name(screen(r.kind)) { app.open(s) } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
