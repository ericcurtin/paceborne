// SPDX-License-Identifier: Apache-2.0
//! A workout while it runs: the figure, the clock, the voice and the list of sets.

use super::{exercises::level_name, figure::Figure, repeats::Repeats, weights, Summary};
use crate::{
    model::{today, App},
    screens::{
        daily::{
            data::{now, Daily},
            parts::{Area, Choice},
            voice, Page,
        },
        meters::listen,
    },
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Sheet, Stepper, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_gym::{
    log::{Log, Set},
    open::Open,
    repeats::{self, Counter},
    timer::{Cue, Kind, Stage, Timer},
    Amount, Gear, Workout,
};
use paceborne_words::{rsx, say};
use std::{collections::BTreeMap, time::Duration};

fn seconds() -> f64 {
    now().0 as f64 / 1000.0
}

/// The address of the workout that was cut off.
const LEFT: &str = "left";

/// Everything about the workout that runs. The screen is drawn again when `beat` changes.
#[derive(Clone, Copy, PartialEq)]
struct Run {
    timer: CopyValue<Timer>,
    /// The sets with the place of their stage.
    sets: Signal<Vec<(usize, Set)>>,
    /// The weight in the hands by exercise, as it was last set.
    kg: Signal<BTreeMap<String, f64>>,
    beat: Signal<(usize, i64)>,
    log: Signal<Option<Log>>,
    begun: CopyValue<i64>,
    /// The heart rate of every second that had one.
    beats: CopyValue<Vec<u8>>,
    /// Counts the repetitions of the running set, where that is wanted.
    counter: CopyValue<Option<Counter>>,
    /// Shown large, to read from across the room.
    big: Signal<bool>,
}

/// The heart rate from a sensor of the person while a workout runs. A recording that runs has the
/// sensors for itself.
fn use_heart(app: App) {
    let mut beat = app.early.beat;
    let mine = use_hook(|| {
        let sensors = app.profile.peek().sensors.clone();
        let mine = !sensors.is_empty() && !*app.sample.peek() && app.live.peek().is_none();
        beat.set(None);
        if mine {
            listen(&sensors);
        }
        mine
    });
    use_drop(move || {
        if mine {
            listen(&[]);
        }
        beat.set(None);
    });
}

/// A made-up heart rate for the sample data: it climbs in a set and falls in a rest.
fn made_up(before: Option<u8>, work: bool) -> u8 {
    let (now, aim) = (f64::from(before.unwrap_or(92)), if work { 146.0 } else { 104.0 });
    let step = ((aim - now) / 14.0).clamp(-2.0, 3.0);
    (now + if step.abs() < 0.5 { 0.0 } else { step.signum() * step.abs().max(1.0) }).round() as u8
}

impl Run {
    /// Writes the running set down. The second side belongs to the set of the first.
    fn count(mut self) {
        let t = self.timer.read();
        let (Some(stage), place) = (t.stage(), t.place()) else { return };
        let Some(mut set) = Set::of(stage) else { return };
        if stage.second_side || self.sets.peek().iter().any(|s| s.0 == place) {
            return;
        }
        if let Amount::Seconds(all) = set.amount {
            let spent = (t.spent(seconds()).round() as u32).min(all);
            if spent < 5 {
                return;
            }
            set.amount = Amount::Seconds(spent);
        }
        if let (Amount::Reps(all), Some(c)) = (set.amount, self.counter.read().as_ref()) {
            // Less than half is more likely a phone that felt too little.
            let done = c.count_before(1.0);
            if done < all && done * 2 >= all {
                set.amount = Amount::Reps(done);
            }
        }
        set.kg = self.kg.peek().get(&set.exercise).copied().or(set.kg).filter(|k| *k > 0.0);
        self.sets.write().push((place, set));
    }

    fn next(mut self, count: bool) {
        if count {
            self.count();
        }
        self.timer.write().next(seconds());
        self.look();
    }

    fn open(self, w: &Workout) -> Open {
        Open {
            workout: w.clone(),
            begun_ms: *self.begun.read(),
            at_ms: now().0,
            place: self.timer.read().place(),
            sets: self.sets.peek().clone(),
            beats: self.beats.read().clone(),
        }
    }

    fn look(mut self) {
        let t = self.timer.read();
        let s = seconds();
        let new =
            (t.place() * 2 + usize::from(t.is_paused()), t.left(s).map_or(t.spent(s) as i64, |l| l.ceil() as i64));
        drop(t);
        if *self.beat.peek() != new {
            self.beat.set(new);
        }
    }

    /// Keeps what was done. A second call changes nothing.
    fn finish(mut self, daily: Daily, w: &Workout) {
        if self.log.peek().is_some() {
            return;
        }
        voice::awake(false);
        let open = self.open(w);
        let log = open.log(paceborne_store::new_id(open.begun_ms), today(), open.at_ms);
        if log.sets.is_empty() || daily.keep(&log) {
            daily.note(None);
        }
        self.log.set(Some(log));
    }
}

#[component]
pub fn PlayPage(id: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let left = use_hook(|| {
        let mut left = daily.left;
        if id == LEFT {
            return left.take();
        }
        daily.keep_left();
        None
    });
    // The workout as it was shown before, with the exercises that were changed for this day.
    let w = use_hook(|| {
        let left = left.as_ref().map(|l| l.workout.clone());
        left.or_else(|| daily.ready.peek().clone().filter(|w| w.id == id)).or_else(|| super::find(app, daily, &id))
    });
    match w {
        Some(w) => rsx! { Playing { workout: w, left } },
        None => {
            rsx! { Head { title: "Workout" } section { class: "card", Empty { icon: Icon::Gym, title: "It is not there any more", text: "Perhaps you deleted it." } } }
        }
    }
}

/// A workout that was cut off and waits for an answer.
#[component]
pub fn Left() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let Some(open) = daily.left.read().clone() else { return rsx! {} };
    let sets = crate::ui::counted(open.sets.len(), "set", "sets");
    rsx! {
        section { class: "card",
            h2 { "A workout was interrupted" }
            p { class: "muted", "{open.workout.name}: {sets} done, and all of it is safe." }
            div { class: "actions",
                button { class: "button", onclick: move |_| super::open(app, Page::Play(LEFT.into())), "Go on" }
                button { class: "button second", onclick: move |_| daily.keep_left(), "Save it as it is" }
            }
        }
    }
}

#[component]
fn Playing(workout: Workout, left: Option<Open>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let w = workout;
    let run = Run {
        timer: use_hook(|| {
            CopyValue::new(match &left {
                Some(l) => Timer::at(&w, l.place, seconds(), weights(app)),
                None => Timer::new(&w, seconds(), weights(app)),
            })
        }),
        sets: use_signal(|| left.as_ref().map(|l| l.sets.clone()).unwrap_or_default()),
        kg: use_signal(|| {
            let planned = w.steps().filter_map(|s| Some((s.exercise.clone(), s.kg?)));
            let lifted = left.iter().flat_map(|l| &l.sets).filter_map(|(_, s)| Some((s.exercise.clone(), s.kg?)));
            planned.chain(lifted).collect()
        }),
        beat: use_signal(|| (0, 10)),
        log: use_signal(|| None),
        begun: use_hook(|| CopyValue::new(left.as_ref().map_or(now().0, |l| l.begun_ms))),
        beats: use_hook(|| CopyValue::new(left.as_ref().map(|l| l.beats.clone()).unwrap_or_default())),
        counter: use_hook(|| CopyValue::new(None)),
        big: use_signal(|| false),
    };
    use_heart(app);
    let kept = w.clone();
    let _ = use_future(move || {
        let (mut run, w) = (run, kept.clone());
        async move {
            voice::awake(true);
            let mut second = 0;
            let mut noted = (0, 0);
            while !run.timer.read().finished() {
                tokio::time::sleep(Duration::from_millis(100)).await;
                // A timed set ends by itself, so it is written down just before.
                let over = {
                    let t = run.timer.read();
                    t.left(seconds()) == Some(0.0) && t.stage().is_some_and(|s| s.kind == Kind::Work) && !t.is_paused()
                };
                if over {
                    run.count();
                }
                let cues = run.timer.write().tick(seconds());
                let (speaks, sounds) = {
                    let s = daily.settings.peek();
                    (s.voice, s.bells)
                };
                for cue in cues {
                    match cue {
                        Cue::Say(text) if speaks => voice::say(&text),
                        Cue::Half if speaks => voice::say("Half of it."),
                        Cue::Go => {
                            voice::hush();
                            if sounds {
                                voice::beep(true);
                            }
                        }
                        Cue::Tick(_) | Cue::End if sounds => voice::beep(false),
                        Cue::Done if sounds => voice::bell(),
                        _ => {}
                    }
                }
                run.look();
                let here = (run.timer.read().place(), run.sets.peek().len());
                if here != noted && here.1 > 0 && here.0 < run.timer.read().stages().len() {
                    noted = here;
                    daily.note(Some(&run.open(&w)));
                }
                if seconds() as i64 != second {
                    second = seconds() as i64;
                    let mut beat = app.early.beat;
                    if *app.sample.peek() {
                        let work = run.timer.read().stage().is_some_and(|s| s.kind == Kind::Work);
                        let next = made_up(*beat.peek(), work);
                        beat.set(Some(next));
                    }
                    let now = *beat.peek();
                    if let Some(b) = now {
                        run.beats.write().push(b);
                    }
                }
            }
            run.finish(daily, &w);
        }
    });
    let kept = w.clone();
    use_drop(move || {
        if run.log.peek().is_none() {
            voice::hush();
            run.finish(daily, &kept);
        }
    });
    if let Some(log) = run.log.read().clone() {
        return rsx! { Finished { log } };
    }
    let _ = run.beat.read();
    rsx! { Stand { run, workout: w } }
}

/// The screen of one stage.
#[component]
fn Stand(run: Run, workout: Workout) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut sheet = use_signal(|| false);
    let full = use_callback(move |()| {
        let mut run = run;
        // All of them were done, so the number of the plan stands.
        run.counter.set(None);
        run.next(true);
    });
    let _ = run.beat.read();
    let t = run.timer.read();
    let (Some(stage), Some(e)) = (t.stage().cloned(), t.exercise()) else { return rsx! {} };
    let left = t.left(seconds());
    let paused = t.is_paused();
    let place = t.place();
    let work = stage.kind == Kind::Work;
    let rests = matches!(stage.kind, Kind::Rest | Kind::Ready);
    let after =
        t.stages()[place + 1..].iter().find(|s| s.kind == Kind::Work && (work || s.step != stage.step)).cloned();
    let all = t.stages().len().max(1);
    drop(t);
    let block = &workout.blocks[stage.block];
    let part = left.zip(stage.seconds).map_or(0.0, |(l, s)| 100.0 - l / f64::from(s.max(1)) * 100.0);
    let mut over = match stage.kind {
        Kind::Ready => "Get ready".to_string(),
        Kind::Rest => "Rest. Next".into(),
        Kind::Turn => "The other side".into(),
        Kind::Work if block.rounds > 1 => say!("{}, round {} of {}", block.name, stage.round, block.rounds),
        Kind::Work => block.name.clone(),
    };
    if stage.second_side && stage.kind == Kind::Work {
        over += &say!(", second side");
    }
    let kg = run.kg.read().get(e.key).copied().or(stage.step.kg);
    let shown = paceborne_gym::Step { kg: kg.filter(|k| *k > 0.0), ..stage.step.clone() };
    let end = workout.clone();
    let toggle = move || {
        let s = seconds();
        let mut run = run;
        let paused = run.timer.read().is_paused();
        if paused {
            run.timer.write().resume(s)
        } else {
            run.timer.write().pause(s);
            voice::hush();
        }
        run.look();
    };
    let settings = daily.settings.read();
    let big = *run.big.read();
    let heart = *app.early.beat.read();
    let countable = work && stage.seconds.is_none() && repeats::place(e.key).is_some();
    let counts = countable && settings.repeats;
    rsx! {
        div { class: if big { "gym-play tv" } else { "gym-play" },
            header { class: "play-head",
                button { class: "icon-button", "aria-label": "Finish", onclick: move |_| sheet.set(true), Glyph { icon: Icon::Close } }
                div { class: "meter", role: "img", "aria-label": "{place * 100 / all} per cent done", i { style: "width:{place * 100 / all}%" } }
                if let Some(b) = heart { span { class: "play-heart", "aria-label": "Heart rate {b}", Glyph { icon: Icon::Heart, size: 20 } b { "{b}" } } }
                button { class: "icon-button", "aria-label": "Large, for a TV or from across the room", "aria-pressed": "{big}", onclick: move |_| { let mut run = run; run.big.set(!big); }, Glyph { icon: if big { Icon::Shrink } else { Icon::Expand } } }
                button { class: "icon-button", "aria-label": "Voice", "aria-pressed": "{settings.voice}", onclick: move |_| { voice::hush(); daily.set(|s| s.voice = !s.voice); }, Glyph { icon: if settings.voice { Icon::Voice } else { Icon::Mute } } }
            }
            div { class: "play-figure", key: "{e.key}{stage.second_side}", Figure { exercise: e.key, mirror: stage.second_side, height: 260 } }
            div { class: "play-now",
                p { class: "over", "{over}" }
                h1 { "aria-live": "polite", "{e.name}" }
                match (left, stage.step.amount) {
                    (None, Amount::Reps(all)) if counts => rsx! { Repeats { key: "{place}", name: "{e.key}", all, counter: run.counter, onfull: move |()| full.call(()) } },
                    (Some(l), _) => rsx! { p { class: "play-count", role: "timer", "{clock(l)}" } },
                    (None, Amount::Reps(n)) => rsx! { p { class: "play-count", role: "timer", "{n} ×" } },
                    _ => rsx! {},
                }
                if countable {
                    button { class: "chip", "aria-pressed": "{counts}", onclick: move |_| daily.set(|s| s.repeats = !s.repeats), "Count for me" }
                }
                if stage.seconds.is_some() { div { class: "meter", "aria-hidden": "true", i { style: "width:{part:.1}%" } } }
                p { class: "muted", if rests || work { "{shown.text(weights(app))}" } }
                if rests { if let Some(h) = e.how.first() { p { class: "fine", "{h}" } } }
                if stage.kind == Kind::Rest { Last { run } }
            }
            div { class: "play-foot",
                button { class: "round-button", "aria-label": "Back", onclick: move |_| { let mut run = run; run.timer.write().back(seconds()); run.look(); }, Glyph { icon: Icon::Back } }
                if work && stage.seconds.is_none() {
                    button { class: "button lamp wide", onclick: move |_| run.next(true), Glyph { icon: Icon::Check, size: 22 } "Done" }
                } else {
                    button { class: "button lamp wide", onclick: move |_| toggle(), Glyph { icon: if paused { Icon::Go } else { Icon::Pause }, size: 22 } if paused { "Go on" } else { "Pause" } }
                }
                button { class: "round-button", "aria-label": if rests { "No more rest" } else { "Skip" }, onclick: move |_| run.next(stage.seconds.is_some() && work), Glyph { icon: Icon::Next } }
            }
            div { class: "play-more",
                if stage.kind == Kind::Rest || stage.kind == Kind::Ready { button { class: "text-button", onclick: move |_| { let mut run = run; run.timer.write().more_rest(20); run.look(); }, "20 seconds more" } }
                else if let Some(s) = after { p { class: "fine", "Then: {s.step.find().map_or(\"\", |e| e.name)}, {s.step.text(weights(app))}" } }
                else { p { class: "fine", "This is the last one." } }
            }
        }
        if *sheet.read() {
            Sheet { title: "Stop here?", onclose: move |()| sheet.set(false),
                p { "The sets that you did are kept." }
                Hints { stage: stage.clone() }
                div { class: "rows flat",
                    Switch { title: "Spoken words", text: "The next exercise and how it goes", on: settings.voice, onchange: move |on| daily.set(|s| s.voice = on) }
                    Switch { title: "Tones", text: "The last three seconds and the start", on: settings.bells, onchange: move |on| daily.set(|s| s.bells = on) }
                }
                div { class: "actions",
                    button { class: "button second", onclick: move |_| sheet.set(false), "Go on" }
                    button { class: "button bad", onclick: move |_| { voice::hush(); run.count(); run.finish(daily, &end); }, "Finish" }
                }
            }
        }
    }
}

/// How the exercise goes, to read again.
#[component]
fn Hints(stage: Stage) -> Element {
    let Some(e) = stage.step.find() else { return rsx! {} };
    rsx! {
        details { class: "more",
            summary { "How it is done" }
            ol { class: "how", for h in e.how { li { key: "{h}", "{h}" } } }
            p { class: "fine", "{level_name(e.level)}. {e.works}" }
        }
    }
}

/// The set before the rest, to put right what was different.
#[component]
fn Last(run: Run) -> Element {
    let weights = weights(use_context::<App>());
    let mut run = run;
    let Some((_, set)) = run.sets.read().last().cloned() else { return rsx! {} };
    let Some(e) = paceborne_gym::find(&set.exercise) else { return rsx! {} };
    let mut change = move |f: &dyn Fn(&mut Set)| {
        if let Some(s) = run.sets.write().last_mut() {
            f(&mut s.1);
        }
    };
    let key = set.exercise.clone();
    let kg = set.kg.unwrap_or(0.0);
    let more = match set.left {
        Some(0) => Some(0),
        Some(1..=3) => Some(1),
        Some(_) => Some(2),
        None => None,
    };
    rsx! {
        details { class: "more last-set",
            summary { "Before: {e.name}, " match set.amount { Amount::Reps(n) => crate::ui::counted(n as usize, "time", "times"), Amount::Seconds(n) => say!("{n} s") } if kg > 0.0 { " with {weights.load(kg)}" } }
            div { class: "form",
                if let Amount::Reps(n) = set.amount {
                    Stepper { label: "How often", text: crate::ui::counted(n as usize, "time", "times"), onstep: move |d: i32| change(&|s| s.amount = Amount::Reps((n as i32 + d).clamp(0, 200) as u32)) }
                }
                if e.gear == Some(Gear::Dumbbells) {
                    Stepper { label: "Weight", text: if kg > 0.0 { weights.load(kg) } else { "No weight".into() }, onstep: move |d: i32| {
                        let new = weights.heavier(kg, d);
                        run.kg.write().insert(key.clone(), new);
                        change(&|s| s.kg = Some(new).filter(|k| *k > 0.0));
                    } }
                }
                div { class: "field", span { "Could you have done more?" }
                    Choice { label: "Could you have done more?", options: ["No", "A few", "Many"].map(String::from).to_vec(), chosen: more, onchange: move |i: usize| change(&|s| s.left = Some([0, 2, 5][i])) }
                }
            }
        }
    }
}

fn clock(seconds: f64) -> String {
    let s = seconds.ceil() as u32;
    if s < 60 {
        s.to_string()
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[component]
fn Finished(log: Log) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let note = use_signal(String::new);
    let mut pain = use_signal(|| None::<u8>);
    let empty = log.sets.is_empty();
    let kept = log.clone();
    rsx! {
        Head { title: log.name.clone() }
        section { class: "card finish",
            span { class: "empty-icon", Glyph { icon: Icon::Check, size: 32 } }
            h2 { if empty { "Stopped before the first set" } else { "That is done" } }
            if empty { p { class: "muted", "Nothing was written down." } }
        }
        if !empty {
            section { class: "card", Summary { log: log.clone() } }
            section { class: "card form",
                if log.rehab {
                    div { class: "field", span { "Pain now, 0 is none and 10 the worst" }
                        Stepper { label: "Pain now", text: pain.read().map_or("Not said".to_string(), |p| p.to_string()),
                            onstep: move |d: i32| { let new = pain.peek().map_or(0, |p| (i32::from(p) + d).clamp(0, 10) as u8); pain.set(Some(new)); } }
                    }
                    p { class: "fine", "If pain gets worse from day to day, or is still there the next morning, ask the person who gave you the exercises." }
                }
                Area { label: "How was it?", value: note }
            }
        }
        button { class: "button lamp full", onclick: move |_| {
            let text = note.peek().trim().to_string();
            if (text.is_empty() && pain.peek().is_none()) || daily.keep(&Log { note: text, pain: *pain.peek(), ..kept.clone() }) { app.back(); }
        }, "Done" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_made_up_heart_rate_settles() {
        let mut b = None;
        for _ in 0..90 {
            b = Some(made_up(b, true));
        }
        assert!((136..=146).contains(&b.unwrap()), "{b:?}");
        for _ in 0..90 {
            b = Some(made_up(b, false));
        }
        assert!((104..=114).contains(&b.unwrap()), "{b:?}");
    }

    #[test]
    fn short_clock() {
        assert_eq!((clock(9.2), clock(61.0)), ("10".into(), "1:01".into()));
    }
}
