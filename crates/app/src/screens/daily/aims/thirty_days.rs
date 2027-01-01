// SPDX-License-Identifier: Apache-2.0
//! Thirty days of one move.

use crate::{
    model::{today, App},
    screens::daily::{
        data::{now, number, Daily},
        gym::figure::Figure,
        parts::Field,
    },
    ui::{
        icons::{Glyph, Icon},
        parts::Head,
    },
};
use chrono::Days;
use dioxus::prelude::*;
use paceborne_drive::{
    challenges::Taken,
    thirty::{day, Move, CARE, DAYS},
};
use paceborne_gym::{
    log::{Log, Set},
    Amount,
};
use paceborne_words::{rsx, say};

/// The key holds how many somebody could do on the first day.
fn key(m: Move, most: u32) -> String {
    format!("{}:{most}", m.key())
}

pub fn taken(all: &[Taken], m: Move) -> Option<Taken> {
    all.iter().find(|t| parse(t).is_some_and(|p| p.0 == m)).cloned()
}

fn parse(t: &Taken) -> Option<(Move, u32)> {
    let (name, most) = t.key.split_once(':')?;
    Some((Move::ALL.into_iter().find(|m| m.key() == name)?, most.parse().ok()?))
}

fn number_of(t: &Taken) -> u32 {
    (today() - t.from).num_days().max(0) as u32 + 1
}

pub fn line(t: &Taken) -> String {
    let Some((m, most)) = parse(t) else { return String::new() };
    let n = number_of(t);
    if n > DAYS {
        return "All thirty days are over".into();
    }
    let sets = day(m.level(most), most, n);
    if sets.is_empty() {
        say!("Day {n}, a rest day")
    } else {
        say!("Day {n}: {}", words(&sets))
    }
}

fn words(sets: &[u32]) -> String {
    sets.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

#[component]
pub fn ThirtyPage(kind: String) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let most = use_signal(String::new);
    let Some(m) = Move::ALL.into_iter().find(|m| m.key() == kind) else {
        return rsx! { Head { title: "Thirty days" } };
    };
    let running = taken(&daily.settings.read().challenges, m);
    let workout = format!("thirty-{}", m.key());
    let Some(t) = running else {
        let begin = move |_| {
            let Some(n) = number(&most.peek()).filter(|n| (0.0..=200.0).contains(n)) else {
                return app.warn("Enter a number from 0 to 200.");
            };
            daily.set(|s| s.challenges.push(Taken { key: key(m, n as u32), from: today() }));
        };
        return rsx! {
            Head { title: "Thirty days of {m.name().to_lowercase()}" }
            section { class: "card form",
                Figure { exercise: m.key(), height: 200 }
                p { "Do as many as you can do well, one time. The thirty days start from there, grow slowly and have a rest day after every three." }
                Field { label: "How many did you do?", number: true, value: most }
                button { class: "button lamp full", onclick: begin, "Start today" }
            }
            p { class: "fine", "{CARE}" }
        };
    };
    let (_, first) = parse(&t).unwrap_or((m, 1));
    let level = m.level(first);
    let n = number_of(&t);
    let sets = day(level, first, n);
    let diary = daily.diary.read();
    let done = |i: u32| {
        let d = t.from + Days::new(u64::from(i) - 1);
        diary.logs.iter().any(|l| l.day == d && l.workout == workout)
    };
    let ready = n > DAYS || done(n);
    let write = {
        let (sets, workout) = (sets.clone(), workout.clone());
        move |_| {
            let (at, _) = now();
            let e = paceborne_gym::find(m.key()).map_or(3.0, |e| f64::from(e.moving.seconds()));
            let took = sets.iter().sum::<u32>() as f64 * e * 1000.0;
            daily.keep(&Log {
                id: paceborne_store::new_id(at),
                workout: workout.clone(),
                name: say!("Thirty days of {}", m.name().to_lowercase()),
                day: today(),
                start_ms: at - took as i64,
                end_ms: at,
                sets: sets
                    .iter()
                    .map(|n| Set { exercise: m.key().into(), amount: Amount::Reps(*n), kg: None, left: None })
                    .collect(),
                note: String::new(),
                rehab: false,
                pain: None,
                heart: None,
            });
        }
    };
    rsx! {
        Head { title: "Thirty days of {m.name().to_lowercase()}" }
        section { class: "card",
            p { class: "over", if n > DAYS { "Over" } else { "Day {n} of {DAYS}" } }
            if n > DAYS { h2 { "Thirty days are done" } p { class: "muted", "How many can you do now? Start again from there if you like." } }
            else if sets.is_empty() { h2 { "A rest day" } p { class: "muted", "Muscles grow while they rest." } }
            else {
                p { class: "play-count", "{words(&sets)}" }
                p { class: "muted", "{sets.len()} sets with a break of a minute or two. Stop earlier when they get untidy." }
                if ready { p { class: "done-line", Glyph { icon: Icon::Check, size: 20 } "Done for today" } }
                else { button { class: "button lamp full", onclick: write, "I did them" } }
            }
        }
        section { class: "card",
            h2 { "All days" }
            ol { class: "thirty",
                for i in 1..=DAYS {
                    li { key: "{i}", class: if done(i) { "done" } else if i == n { "now" } else if i < n { "over" },
                        span { "{i}" }
                        b { if day(level, first, i).is_empty() { "Rest" } else { "{day(level, first, i).iter().sum::<u32>()}" } }
                    }
                }
            }
        }
        p { class: "fine", "{CARE}" }
        button { class: "button small second", onclick: move |_| { daily.set(|s| s.challenges.retain(|x| parse(x).is_none_or(|p| p.0 != m))); }, "End it" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_there_and_back() {
        for m in Move::ALL {
            let t = Taken { key: key(m, 12), from: today() };
            assert_eq!(parse(&t), Some((m, 12)));
            assert_eq!(number_of(&t), 1);
            assert!(line(&t).starts_with("Day 1: "));
        }
        assert_eq!(parse(&Taken { key: "water".into(), from: today() }), None);
    }
}
