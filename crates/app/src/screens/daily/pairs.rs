// SPDX-License-Identifier: Apache-2.0
//! Questions about what goes together, such as training and sleep. Answered on this device.

use super::{
    data::Daily,
    known::Known,
    parts::{Wait, Why},
    scores::hours_text,
};
use crate::{
    model::App,
    ui::{
        icons::Icon,
        parts::{Empty, Head},
    },
};
use chrono::{NaiveDate, Timelike as _};
use dioxus::prelude::*;
use paceborne_core::units::Scales;
use paceborne_diary::{mood, Entry, Item};
use paceborne_drive::What;
use paceborne_health::{
    pairs::{pair, Pair},
    Kind, Missing, Numbers,
};
use paceborne_words::{rsx, say};
use std::collections::BTreeMap;

/// How the second value is written.
#[derive(Clone, Copy)]
enum Unit {
    Time,
    Steps5,
    Of(Kind),
}

impl Unit {
    fn text(self, v: f64, scales: Scales) -> String {
        match self {
            Unit::Time => hours_text(v),
            Unit::Steps5 => say!("{v:.1} of 5"),
            Unit::Of(kind) => {
                let (value, unit) = crate::screens::health::shown(kind, v, None, scales);
                format!("{value} {unit}").trim().into()
            }
        }
    }
}

struct Ask {
    question: &'static str,
    little: &'static str,
    much: &'static str,
    /// What the numbers are.
    what: &'static str,
    unit: Unit,
    answer: Result<Pair, Missing>,
}

fn by_day(entries: &[Entry], f: impl Fn(&Entry) -> Option<f64>, join: fn(f64, f64) -> f64) -> Numbers {
    let mut out: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    for e in entries {
        if let Some(v) = f(e) {
            out.entry(e.day()).and_modify(|old| *old = join(*old, v)).or_insert(v);
        }
    }
    out
}

fn asks(k: &Known, entries: &[Entry]) -> Vec<Ask> {
    let sleep = k.facts.numbers(What::Sleep);
    let steps = k.facts.numbers(What::Steps);
    let mood = mood::by_day(entries, false);
    let stress = mood::by_day(entries, true);
    // Rest days count as nothing, but only from the first training on.
    let load: Numbers = match k.loads.keys().next() {
        Some(first) => first
            .iter_days()
            .take_while(|d| *d < k.today)
            .map(|d| (d, k.loads.get(&d).copied().unwrap_or(0.0)))
            .collect(),
        None => Numbers::new(),
    };
    let last_meal = by_day(
        entries,
        |e| {
            let at = crate::model::local(e.at_ms, e.offset_min);
            matches!(e.item, Item::Meal(_)).then(|| f64::from(at.hour() * 60 + at.minute()))
        },
        f64::max,
    );
    let calm: Numbers = match entries.iter().find(|e| matches!(e.item, Item::Calm(_))) {
        Some(first) => {
            let all = k.facts.numbers(What::Calm);
            first
                .day()
                .iter_days()
                .take_while(|d| *d < k.today)
                .map(|d| (d, all.get(&d).copied().unwrap_or(0.0)))
                .collect()
        }
        None => Numbers::new(),
    };
    let (rest, hrv) = (k.numbers(Kind::RestingHeart), k.numbers(Kind::Hrv));
    let ask = |question, little, much, what, unit, x: &Numbers, y: &Numbers, after| Ask {
        question,
        little,
        much,
        what,
        unit,
        answer: pair(x, y, after),
    };
    vec![
        ask(
            "Do I sleep longer after hard training?",
            "After easy days",
            "After hard days",
            "Asleep",
            Unit::Time,
            &load,
            sleep,
            1,
        ),
        ask(
            "Do I sleep longer after many steps?",
            "After few steps",
            "After many steps",
            "Asleep",
            Unit::Time,
            steps,
            sleep,
            1,
        ),
        ask(
            "Does a late last meal cost sleep?",
            "After early meals",
            "After late meals",
            "Asleep",
            Unit::Time,
            &last_meal,
            sleep,
            1,
        ),
        ask(
            "Is my mood better after a long night?",
            "After short nights",
            "After long nights",
            "Mood",
            Unit::Steps5,
            sleep,
            &mood,
            0,
        ),
        ask(
            "Is my mood better on days with many steps?",
            "Few steps",
            "Many steps",
            "Mood",
            Unit::Steps5,
            steps,
            &mood,
            0,
        ),
        ask(
            "Am I less tense on days with a calm break?",
            "Without or short",
            "With a break",
            "Tension",
            Unit::Steps5,
            &calm,
            &stress,
            0,
        ),
        ask(
            "Is my resting pulse higher after hard training?",
            "After easy days",
            "After hard days",
            "Resting pulse",
            Unit::Of(Kind::RestingHeart),
            &load,
            &rest,
            1,
        ),
        ask(
            "Is my heart-rate variability lower after hard training?",
            "After easy days",
            "After hard days",
            "Variability",
            Unit::Of(Kind::Hrv),
            &load,
            &hrv,
            1,
        ),
        ask(
            "Is my resting pulse lower after a long night?",
            "After short nights",
            "After long nights",
            "Resting pulse",
            Unit::Of(Kind::RestingHeart),
            sleep,
            &rest,
            0,
        ),
    ]
}

#[component]
pub fn PairsPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let scales = app.profile.read().scales(daily.settings.read().mg);
    let known = daily.known.read();
    let Some(k) = known.as_ref() else { return rsx! { Head { title: "What goes together" } Wait {} } };
    let (mut good, short): (Vec<Ask>, Vec<Ask>) =
        asks(k, &daily.diary.read().entries).into_iter().partition(|a| a.answer.is_ok());
    good.sort_by_key(|a| !a.answer.as_ref().is_ok_and(|p| p.sure));
    rsx! {
        Head { title: "What goes together" }
        if good.is_empty() {
            div { class: "card", Empty { icon: Icon::Link, title: "Not enough days yet", text: "Each question needs at least ten days of both kinds. The list below says what is there." } }
        }
        div { class: "pairs",
            for a in good.iter() {
                if let Ok(p) = &a.answer { Answer { key: "{a.question}", question: a.question, little: a.little, much: a.much, what: a.what,
                    texts: (a.unit.text(p.little, scales), a.unit.text(p.much, scales)), pair: *p } }
            }
        }
        if !short.is_empty() {
            section { class: "card",
                h2 { "Waiting for more days" }
                dl { class: "asks", for a in short.iter() { if let Err(m) = &a.answer { div { key: "{a.question}", dt { "{a.question}" } dd { "{m.why}" } } } } }
            }
        }
        p { class: "fine", "Two things that go together need not cause each other. The last {super::known::DAYS} days count." }
        Why { topic: "pairs" }
    }
}

/// Sleep and the values of the night in the first and in the second half of the cycle.
#[component]
pub fn OverCycle(days: Numbers) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let scales = app.profile.read().scales(daily.settings.read().mg);
    let known = daily.known.read();
    let Some(k) = known.as_ref() else { return rsx! {} };
    let kinds = [
        ("Resting pulse", Kind::RestingHeart),
        ("Heart-rate variability", Kind::Hrv),
        ("Skin temperature", Kind::SkinTemperature),
        ("Body temperature", Kind::BodyTemperature),
    ];
    let mut found = vec![("Asleep", Unit::Time, pair(&days, k.facts.numbers(What::Sleep), 0))];
    found.extend(kinds.map(|(name, kind)| (name, Unit::Of(kind), pair(&days, &k.numbers(kind), 0))));
    let good: Vec<(&str, Unit, Pair)> = found.into_iter().filter_map(|(n, u, p)| Some((n, u, p.ok()?))).collect();
    rsx! {
        section { class: "card",
            h2 { "Your body over the cycle" }
            if good.is_empty() {
                p { class: "muted", "For this, a finished cycle and twenty days with sleep, pulse or temperature are needed." }
            } else {
                table { class: "plain",
                    thead { tr { th { scope: "col", "On average" } th { scope: "col", "First half" } th { scope: "col", "Second half" } } }
                    tbody {
                        for (name, unit, p) in good.iter() {
                            tr { key: "{name}",
                                td { "{name}" if !p.sure { span { class: "muted", " (can be chance)" } } }
                                td { "{unit.text(p.little, scales)}" }
                                td { "{unit.text(p.much, scales)}" }
                            }
                        }
                    }
                }
                p { class: "fine", "After ovulation the temperature and the resting pulse are often a little higher. The last {super::known::DAYS} days count." }
            }
            Why { topic: "pairs" }
        }
    }
}

#[component]
fn Answer(
    question: String,
    little: String,
    much: String,
    what: String,
    texts: (String, String),
    pair: Pair,
) -> Element {
    let most = pair.little.max(pair.much).max(1e-6);
    let line = if pair.sure { "More than chance would do." } else { "The difference can be chance." };
    rsx! {
        section { class: "card both",
            h2 { "{question}" }
            p { class: "tile-name", "{what}" }
            div { class: "pair-row", span { "{little}" } div { class: "meter", "aria-hidden": "true", i { style: "width:{pair.little / most * 100.0:.1}%" } } b { "{texts.0}" } }
            div { class: "pair-row much", span { "{much}" } div { class: "meter", "aria-hidden": "true", i { style: "width:{pair.much / most * 100.0:.1}%" } } b { "{texts.1}" } }
            p { class: if pair.sure { "" } else { "muted" }, "{line} {pair.days.0} and {pair.days.1} days." }
        }
    }
}
