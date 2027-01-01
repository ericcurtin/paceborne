// SPDX-License-Identifier: Apache-2.0
//! Breathing exercises and meditation.

use super::{
    data::{now, Daily},
    diary::{mind::Faces, Entries},
    open,
    parts::Why,
    scene::{Scene, View},
    voice, Page,
};
use crate::{
    model::{today, App, Screen},
    screens::wrist::use_beat,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Row, Segments, Stat, Stepper, Switch},
    },
};
use chrono::Days;
use dioxus::prelude::*;
use paceborne_diary::{
    mood::{Calm, Mood},
    Item,
};
use paceborne_health::{around, Kind};
use paceborne_mind::{
    breath::{self, Pattern, Phase},
    sessions::{self, Cue, SESSIONS},
};
use paceborne_words::{rsx, say};
use std::{collections::BTreeSet, time::Duration};

const PHASES: [Phase; 4] = [Phase::In, Phase::Hold, Phase::Out, Phase::Rest];

fn own(seconds: [f64; 4]) -> Option<Pattern> {
    let phases: Vec<(Phase, f64)> = PHASES.into_iter().zip(seconds).filter(|p| p.1 > 0.0).collect();
    Pattern::own("Your own", &phases, 5).ok()
}

fn pattern(key: &str, daily: Daily) -> Option<Pattern> {
    if key == "own" {
        return own(daily.settings.peek().breath);
    }
    if key == breath::PULSE {
        return Some(breath::by_pulse(60.0));
    }
    breath::patterns().into_iter().find(|p| p.key == key)
}

fn phases_text(p: &Pattern) -> String {
    p.phases.iter().map(|(phase, s)| format!("{} {s}", phase.word().to_lowercase())).collect::<Vec<_>>().join(", ")
}

/// With a capital letter, as a sentence begins.
fn begin(text: String) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
}

#[component]
pub fn CalmPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let diary = daily.diary.read();
    let since = today() - Days::new(6);
    let (mut minutes, mut days) = (0.0, BTreeSet::new());
    for e in diary.entries.iter().filter(|e| e.day() >= since) {
        if let Item::Calm(c) = &e.item {
            minutes += c.minutes;
            days.insert(e.day());
        }
    }
    let mut groups: Vec<(&str, Vec<&sessions::Session>)> = Vec::new();
    for s in SESSIONS {
        match groups.iter_mut().find(|g| g.0 == s.group) {
            Some(g) => g.1.push(s),
            None => groups.push((s.group, vec![s])),
        }
    }
    rsx! {
        Head { title: "Breathe and rest" }
        if minutes > 0.0 {
            section { class: "card",
                dl { class: "stats", Stat { name: "Last seven days", value: "{minutes:.0}", unit: "min" } Stat { name: "Days with it", value: "{days.len()}", unit: "of 7" } }
            }
        }
        div { class: "columns",
            section {
                div { class: "section-head sub", h2 { "Breathing" } }
                div { class: "rows",
                    for p in breath::patterns() {
                        Row { key: "{p.key}", icon: Icon::Lungs, tone: "water", title: p.name.to_string(), text: p.text.to_string(), onclick: { let key = p.key.to_string(); move |()| open(app, Page::Breathe(key.clone())) } }
                    }
                    Row { icon: Icon::Heart, tone: "heart", title: "With your heart", text: "The breath follows your pulse, with a heart-rate sensor", onclick: move |()| open(app, Page::Breathe(breath::PULSE.into())) }
                    Row { icon: Icon::Edit, title: "Your own rhythm", text: "Set the seconds yourself", onclick: move |()| open(app, Page::Breathe("own".into())) }
                }
                p { class: "fine after", "{breath::CARE}" }
            }
            div {
                for (name, list) in groups {
                    section { key: "{name}",
                        div { class: "section-head sub", h2 { "{name}" } }
                        div { class: "rows",
                            for s in list {
                                Row { key: "{s.key}", icon: Icon::Moon, tone: "sleep", title: s.name, text: s.text, value: "{s.minutes.0}–{s.minutes.1} min", onclick: move |()| open(app, Page::Sit(s.key.into())) }
                            }
                        }
                    }
                }
                div { class: "rows",
                    Row { icon: Icon::Clock, title: "Silence with a bell", text: "No words, a bell at the start and the end", onclick: move |()| open(app, Page::Sit("silent".into())) }
                    Row { icon: Icon::Voice, tone: "sleep", title: "Sounds for the night", text: "Rain, sea, wind and even noise, with a timer", onclick: move |()| open(app, Page::Sounds) }
                }
            }
        }
        PulseAround {}
        Entries { kinds: vec!["calm"], title: "Today" }
    }
}

/// So many days back exercises are compared.
const BACK: u64 = 30;
/// From so many on, the mean of them says something.
const SOME: usize = 3;

/// The heart rate before and after the exercises of the last weeks. It is looked up each time, because trackers
/// pass their values on long after an exercise is over.
#[component]
fn PulseAround() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let list = use_memo(move || {
        let _ = app.news.read();
        let since = today() - Days::new(BACK);
        let store = app.store();
        let store = store.borrow();
        let diary = daily.diary.read();
        let done = diary.entries.iter().rev().filter(|e| e.day() >= since).filter_map(|e| match &e.item {
            Item::Calm(c) => Some((e, c)),
            _ => None,
        });
        let mut count = 0;
        let mut found = Vec::new();
        for (e, c) in done {
            count += 1;
            let span = around::MINUTES * 60_000;
            // An exercise is written down when it ends.
            let begun = e.at_ms - (c.minutes * 60_000.0) as i64;
            let near = store.readings_of(Kind::Heart, begun - span, e.at_ms + span).unwrap_or_default();
            if let Some((before, after)) = around::around(&near, begun, e.at_ms) {
                found.push((e.id.clone(), e.day(), c.what.clone(), before, after));
            }
        }
        (count, found)
    });
    let (count, found) = &*list.read();
    if *count == 0 {
        return rsx! {};
    }
    let mean = |side: fn(&(String, chrono::NaiveDate, String, f64, f64)) -> f64| {
        found.iter().map(side).sum::<f64>() / found.len().max(1) as f64
    };
    rsx! {
        section { class: "card",
            h2 { "Your pulse before and after" }
            if found.is_empty() {
                p { class: "muted", "No source sent heart rates from around your exercises of the last {BACK} days. They often arrive an hour later." }
            } else {
                if found.len() >= SOME {
                    p { "On average {mean(|f| f.3):.0} bpm before and {mean(|f| f.4):.0} bpm after, in {found.len()} of {count} exercises." }
                }
                table { class: "plain",
                    thead { tr { th { scope: "col", "The last ones" } th { scope: "col", "Before" } th { scope: "col", "After" } } }
                    tbody {
                        for (id, day, what, before, after) in found.iter().take(5) {
                            tr { key: "{id}", td { "{what}, {super::data::day_inside(*day)}" } td { "{before:.0}" } td { "{after:.0}" } }
                        }
                    }
                }
            }
            Why { topic: "calm-pulse" }
        }
    }
}

/// Writes down what was done, if it was at least a minute.
fn keep(daily: Daily, seconds: f64, what: &str) -> bool {
    let minutes = (seconds / 60.0 * 10.0).round() / 10.0;
    minutes >= 1.0 && daily.add(Item::Calm(Calm { minutes, what: what.into(), hrv: None }), now().0, "")
}

/// What is on the screen after an exercise.
#[component]
fn Done(seconds: f64, saved: bool) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut feel = use_signal(|| None::<usize>);
    let m = (seconds / 60.0).floor();
    let one = if m == 1.0 { "One minute for yourself".to_string() } else { say!("{m:.0} minutes for yourself") };
    let leave = move |_| {
        let chosen = *feel.peek();
        let mood = chosen.map(|i| Mood { mood: i as u8 + 1, stress: None, tags: Vec::new() });
        if mood.is_none_or(|m| daily.add(Item::Mood(m), now().0, "")) {
            app.back();
        }
    };
    rsx! {
        section { class: "card finish",
            span { class: "empty-icon", Glyph { icon: Icon::Check, size: 32 } }
            h2 { if saved { "{one}" } else { "Stopped early" } }
            p { class: "muted", if saved { "It is in your diary." } else { "Less than a minute is not written down." } }
        }
        if saved {
            section { class: "card form",
                h2 { "How do you feel now?" }
                Faces { chosen: *feel.read(), onchange: move |i| feel.set(Some(i)) }
                p { class: "fine", "It goes into your diary of moods. You can leave it out." }
            }
        }
        button { class: "button lamp full", onclick: leave, "Done" }
    }
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).ceil() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// How long an exercise has run, without its breaks.
#[derive(Clone, Copy, PartialEq)]
pub struct Watch {
    start: Signal<Option<i64>>,
    before: Signal<f64>,
}

pub fn use_watch() -> Watch {
    Watch { start: use_signal(|| None), before: use_signal(|| 0.0) }
}

impl Watch {
    pub fn seconds(self) -> f64 {
        *self.before.peek() + self.start.peek().map_or(0.0, |s| (now().0 - s) as f64 / 1000.0)
    }

    pub fn runs(self) -> bool {
        self.start.read().is_some()
    }

    pub fn go(mut self) {
        self.start.set(Some(now().0));
        voice::awake(true);
    }

    pub fn stop(mut self) {
        let spent = self.seconds();
        self.before.set(spent);
        self.start.set(None);
        voice::awake(false);
    }
}

#[component]
pub fn BreathePage(kind: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let is_own = kind == "own";
    let by_pulse = kind == breath::PULSE;
    let beat = use_beat(app, by_pulse);
    // The round that runs now when each has its own length: its number, when it began, and the pulse.
    let mut round = use_signal(|| None::<(u32, f64, f64)>);
    // The pulse of the first and the last seconds.
    let mut pulses = use_signal(Vec::<f64>::new);
    let seconds = daily.settings.read().breath;
    let found = pattern(&kind, daily);
    let mut minutes = use_signal(|| found.as_ref().map_or(5, |p| p.minutes));
    let watch = use_watch();
    let mut done = use_signal(|| None::<(f64, bool)>);
    let mut tick = use_signal(|| 0u32);
    // The part of the round that runs now, so that the circle starts to move once for each.
    let mut part = use_signal(|| None::<(u32, usize)>);
    let key = kind.clone();
    let _ = use_future(move || {
        let key = key.clone();
        async move {
            loop {
                tokio::time::sleep(Duration::from_millis(80)).await;
                if watch.start.peek().is_none() {
                    continue;
                }
                let Some(mut p) = pattern(&key, daily) else { continue };
                let t = watch.seconds();
                let mut whole = p.seconds(*minutes.peek());
                let (mut number, mut from) = (None, 0.0);
                if by_pulse {
                    let old = *round.peek();
                    let ends = old.map_or(0.0, |(_, from, bpm)| from + breath::by_pulse(bpm).round());
                    let fresh = (*beat.peek()).map(f64::from);
                    // Without a value the breath goes on as before.
                    let Some(bpm) = fresh.or(old.map(|o| o.2)) else { continue };
                    let now = match old {
                        Some(now) if t < ends => now,
                        _ => {
                            pulses.write().extend(fresh);
                            (old.map_or(0, |o| o.0 + 1), ends, bpm)
                        }
                    };
                    if old != Some(now) {
                        round.set(Some(now));
                    }
                    // It ends with the round in which the time is over.
                    whole = if now.1 >= f64::from(*minutes.peek()) * 60.0 { now.1 } else { f64::MAX };
                    (number, from, p) = (Some(now.0), now.1, breath::by_pulse(now.2));
                }
                if t >= whole {
                    watch.stop();
                    if daily.settings.peek().bells {
                        voice::bell();
                    }
                    done.set(Some((t, keep(daily, t, &p.name))));
                    continue;
                }
                let mut at = p.at(t - from);
                at.round = number.unwrap_or(at.round);
                let mut begun = 0.0;
                let inside = (t - from) % p.round();
                let place = p
                    .phases
                    .iter()
                    .position(|(_, s)| {
                        begun += s;
                        inside < begun
                    })
                    .unwrap_or(0);
                if *part.peek() != Some((at.round, place)) {
                    part.set(Some((at.round, place)));
                    if daily.settings.peek().bells {
                        voice::beep(matches!(at.phase, Phase::In | Phase::More));
                    }
                    if daily.settings.peek().buzz {
                        voice::buzz(matches!(at.phase, Phase::In | Phase::More));
                    }
                }
                let second = at.left.ceil() as u32 + (t as u32) * 100;
                if *tick.peek() != second {
                    tick.set(second);
                }
            }
        }
    });
    use_drop(move || {
        if watch.start.peek().is_some() {
            voice::awake(false)
        }
    });
    let Some(mut p) = found else {
        return rsx! {
            Head { title: "Breathing" }
            section { class: "card form",
                if is_own {
                    p { "This rhythm does not work. One round takes 3 to 40 seconds." }
                    OwnRhythm { seconds }
                } else {
                    p { "This exercise is not there any more." }
                }
            }
        };
    };
    if let Some((spent, saved)) = *done.read() {
        let pulses = pulses.read();
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        // Three rounds are half a minute.
        let change = (pulses.len() >= 9).then(|| (mean(&pulses[..3]), mean(&pulses[pulses.len() - 3..])));
        return rsx! {
            Head { title: p.name.to_string() }
            Done { seconds: spent, saved }
            if let Some((first, last)) = change {
                p { class: "muted", style: "text-align:center", "Your pulse was {first:.0} at the start and {last:.0} at the end." }
            }
        };
    }
    let _ = tick.read();
    let begun = watch.runs() || watch.seconds() > 0.0;
    let mut from = 0.0;
    if let Some((_, start, bpm)) = *round.read() {
        (from, p) = (start, breath::by_pulse(bpm));
    }
    let at = p.at(watch.seconds() - from);
    let (size, slow) = match (*part.read(), watch.runs()) {
        (Some((_, i)), true) => match p.phases[i].0 {
            Phase::In if p.phases.iter().any(|x| x.0 == Phase::More) => (0.86, p.phases[i].1),
            Phase::In | Phase::More | Phase::Hold => (1.0, p.phases[i].1),
            Phase::Out | Phase::Rest => (0.5, p.phases[i].1),
        },
        _ => (0.5 + at.size * 0.5, 0.3),
    };
    let left = if by_pulse { f64::from(*minutes.read()) * 60.0 } else { p.seconds(*minutes.read()) } - watch.seconds();
    let pulse =
        beat.read().filter(|_| by_pulse).map(|b| (b, breath::beats(round.read().map_or(f64::from(b), |r| r.2))));
    let waits = by_pulse && !begun && pulse.is_none();
    let no_sensor = waits && app.profile.read().sensors.is_empty() && !*app.sample.read();
    let name = p.name.to_string();
    rsx! {
        Head { title: p.name.to_string() }
        section { class: "card breathe",
            div { class: "breath", "aria-hidden": "true",
                i { style: "transform:scale({size:.2});transition-duration:{slow}s" }
                div {
                    if watch.runs() { b { "{at.phase.word()}" } span { "{at.left.ceil():.0}" } } else if begun { b { "Paused" } } else { b { "Ready" } }
                }
            }
            p { class: "sr", role: "status", if watch.runs() { "{at.phase.word()}" } }
            if let Some((bpm, (into, out))) = pulse {
                p { class: "breath-left", b { "{bpm}" } " bpm. " if begun { "{into} beats in, {out} beats out." } }
            }
            p { class: "breath-left", if begun { "{clock(left)} left" } else if waits { "Waiting for your pulse" } else if by_pulse { "Ready when you are" } else { "{begin(phases_text(&p))} seconds. {p.rate():.1} breaths a minute." } }
            div { class: "actions center",
                if watch.runs() {
                    button { class: "button second", onclick: move |_| watch.stop(), Glyph { icon: Icon::Pause, size: 20 } "Pause" }
                } else {
                    button { class: "button lamp", disabled: waits, onclick: move |_| watch.go(), Glyph { icon: Icon::Go, size: 20 } if begun { "Go on" } else { "Start" } }
                }
                if begun { button { class: "button second", onclick: move |_| { watch.stop(); let t = watch.seconds(); done.set(Some((t, keep(daily, t, &name)))); }, "Finish" } }
            }
        }
        if !begun {
            section { class: "card form",
                p { "{p.text}" }
                if no_sensor {
                    p { class: "muted", "It needs a heart-rate strap, arm band or watch that sends its heart rate over Bluetooth." }
                    button { class: "button second", onclick: move |_| app.open(Screen::Sensors), "Add a sensor" }
                }
                if is_own { OwnRhythm { seconds } }
                div { class: "field", span { "How long" } Stepper { label: "How long", text: "{minutes} min", onstep: move |d: i32| { let v = (*minutes.peek() as i32 + d).clamp(1, 30) as u32; minutes.set(v); } } }
            }
            div { class: "rows", Bells {} }
            p { class: "fine", "{breath::CARE}" }
        }
    }
}

#[component]
fn Bells() -> Element {
    let daily = use_context::<Daily>();
    let (on, buzz) = (daily.settings.read().bells, daily.settings.read().buzz);
    rsx! {
        Switch { title: "Tones", text: "A soft tone at every change", on, onchange: move |on| daily.set(|s| s.bells = on) }
        if crate::system::IS_ANDROID {
            Switch { title: "Vibration", text: "Long to breathe in, short to breathe out", on: buzz, onchange: move |on| daily.set(|s| s.buzz = on) }
        }
    }
}

#[component]
fn OwnRhythm(seconds: [f64; 4]) -> Element {
    let daily = use_context::<Daily>();
    rsx! {
        div { class: "form",
            for (i, phase) in PHASES.into_iter().enumerate() {
                div { key: "{i}", class: "field", span { "{phase.word()}" }
                    Stepper { label: phase.word(), text: "{seconds[i]} s", onstep: move |d: i32| daily.set(|s| s.breath[i] = (s.breath[i] + f64::from(d) * 0.5).clamp(if i % 2 == 0 { 1.0 } else { 0.0 }, 20.0)) }
                }
            }
        }
    }
}

#[component]
pub fn SitPage(kind: String) -> Element {
    let daily = use_context::<Daily>();
    let session = sessions::find(&kind);
    let (least, most) = session.map_or((1, 120), |s| s.minutes);
    let name = session.map_or("Silence", |s| s.name);
    let own = if session.is_some() { View::of_session(&kind) } else { View::Nothing };
    let view = daily.settings.read().scene.unwrap_or(own);
    let mut whole = use_signal(|| false);
    let mut minutes = use_signal(|| if session.is_some() { least.max(5).min(most) } else { 10 });
    let mut every = use_signal(|| 0usize);
    let watch = use_watch();
    let mut done = use_signal(|| None::<(f64, bool)>);
    let mut line = use_signal(|| "");
    let mut second = use_signal(|| 0u32);
    const EVERY: [Option<u32>; 3] = [None, Some(5), Some(10)];
    let cues = use_memo(move || match session {
        Some(s) => s.cues(*minutes.read()),
        None => (sessions::silent(*minutes.read(), EVERY[*every.read()]), *minutes.read() as f32 * 60.0),
    });
    let _ = use_future(move || async move {
        let mut next = 0;
        loop {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if watch.start.peek().is_none() {
                continue;
            }
            let t = watch.seconds();
            let (list, total) = cues.peek().clone();
            while let Some((_, cue)) = list.get(next).filter(|c| f64::from(c.0) <= t) {
                next += 1;
                match cue {
                    Cue::Bell => voice::bell(),
                    Cue::Say(text) => {
                        line.set(text);
                        if daily.settings.peek().voice {
                            voice::say(text);
                        }
                    }
                }
            }
            if t >= f64::from(total) {
                watch.stop();
                done.set(Some((t, keep(daily, t, name))));
            } else if *second.peek() != t as u32 {
                second.set(t as u32);
            }
        }
    });
    use_drop(move || {
        if watch.start.peek().is_some() {
            voice::awake(false);
            voice::hush();
        }
    });
    if let Some((spent, saved)) = *done.read() {
        return rsx! { Head { title: name } Done { seconds: spent, saved } };
    }
    let _ = second.read();
    let begun = watch.runs() || watch.seconds() > 0.0;
    let total = f64::from(cues.read().1);
    let spoken = daily.settings.read().voice;
    rsx! {
        Head { title: name }
        section { class: if *whole.read() { "card sit whole" } else { "card sit" },
            Scene { view, runs: watch.runs(), div { class: "sit-line", "aria-live": "polite",
                if !begun { p { if let Some(s) = session { "{s.text}" } else { "Sit down, and let the time run. A bell rings at the start and at the end." } } }
                else if line.read().is_empty() { p { class: "muted", "Silence" } }
                else { p { key: "{line}", class: "sit-word", "{line}" } }
            } }
            div { class: "meter", "aria-hidden": "true", i { style: "width:{(watch.seconds() / total * 100.0).min(100.0):.1}%" } }
            p { class: "breath-left", "{clock(total - watch.seconds())}" if begun { " left" } }
            div { class: "actions center",
                if watch.runs() {
                    button { class: "button second", onclick: move |_| { watch.stop(); voice::hush(); }, Glyph { icon: Icon::Pause, size: 20 } "Pause" }
                } else {
                    button { class: "button lamp", onclick: move |_| watch.go(), Glyph { icon: Icon::Go, size: 20 } if begun { "Go on" } else { "Start" } }
                }
                if begun { button { class: "button second", onclick: move |_| { watch.stop(); voice::hush(); let t = watch.seconds(); done.set(Some((t, keep(daily, t, name)))); }, "Finish" } }
                if view != View::Nothing && (begun || *whole.read()) {
                    button { class: "icon-button", "aria-label": if *whole.read() { "Smaller" } else { "Fill the screen" }, onclick: move |_| whole.toggle(), Glyph { icon: if *whole.read() { Icon::Close } else { Icon::Expand }, size: 22 } }
                }
            }
        }
        if !begun {
            section { class: "card form",
                div { class: "field", span { "How long" } Stepper { label: "How long", text: "{minutes} min", onstep: move |d: i32| { let v = (*minutes.peek() as i32 + d).clamp(least as i32, most as i32) as u32; minutes.set(v); } } }
                if session.is_none() { Segments { label: "A bell in between", options: ["Only at the end", "Every 5 min", "Every 10 min"].map(String::from).to_vec(), chosen: *every.read(), onchange: move |i| every.set(i) } }
                Segments { label: "What you see", options: View::ALL.map(|v| v.name().to_string()).to_vec(), chosen: View::ALL.iter().position(|v| *v == view).unwrap_or(0), onchange: move |i: usize| daily.set(|s| s.scene = Some(View::ALL[i])) }
            }
            if session.is_some() {
                div { class: "rows", Switch { title: "Spoken words", text: "With the voice of your system, where it has one. The words are also on the screen.", on: spoken, onchange: move |on| daily.set(|s| s.voice = on) } }
            }
        }
    }
}
