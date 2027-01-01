// SPDX-License-Identifier: Apache-2.0
//! Badges, drawn from shapes.

use super::challenges::Won;
use crate::{
    model::{day_name, App},
    screens::daily::{data::Daily, parts::Wait},
    ui::parts::{Head, Sheet},
};
use dioxus::prelude::*;
use paceborne_core::Units;
use paceborne_drive::{
    art::{rim, Shape, Tone},
    badges::{self, Badge, Scope},
    challenges,
};
use paceborne_words::{rsx, say, Dated};

fn points(p: &[[f32; 2]]) -> String {
    p.iter().map(|[x, y]| format!("{x:.3},{y:.3}")).collect::<Vec<_>>().join(" ")
}

#[component]
pub fn Art(badge: Badge, #[props(default = 76)] size: u32) -> Element {
    let open = badge.earned.is_none();
    let [r, g, b] = rim(badge.level);
    let colour = move |t: Tone| match t {
        Tone::Rim if open => "var(--line)".to_string(),
        Tone::Rim => format!("rgb({r},{g},{b})"),
        Tone::Face if open => "var(--sunk)".into(),
        Tone::Face => format!("rgb({},{},{})", r / 4 + 12, g / 4 + 16, b / 4 + 26),
        Tone::Fine if open => "var(--line)".into(),
        Tone::Fine => format!("rgb({},{},{})", r / 2 + 16, g / 2 + 18, b / 2 + 24),
        Tone::Sign if open => "var(--faint)".into(),
        Tone::Sign => "#fff6e2".into(),
    };
    rsx! {
        svg { class: "medal-art", view_box: "-1.04 -1.04 2.08 2.08", width: "{size}", height: "{size}", "aria-hidden": "true",
            for (i, shape) in badge.art().into_iter().enumerate() {
                match shape {
                    Shape::Fill(t, p) => rsx! { polygon { key: "{i}", points: points(&p), fill: colour(t) } },
                    Shape::Line(t, w, p) => rsx! { polyline { key: "{i}", points: points(&p), fill: "none", stroke: colour(t), stroke_width: "{w}", stroke_linecap: "round", stroke_linejoin: "round" } },
                    Shape::Dot(t, [x, y], r) => rsx! { circle { key: "{i}", cx: "{x}", cy: "{y}", r: "{r}", fill: colour(t) } },
                }
            }
        }
    }
}

/// One badge with its name. A press shows more.
#[component]
pub fn Medal(badge: Badge, units: Units) -> Element {
    let mut more = use_signal(|| false);
    let b = badge.clone();
    let share = b.share() * 100.0;
    rsx! {
        button { class: if b.earned.is_some() { "medal" } else { "medal open" }, onclick: move |_| more.set(true),
            Art { badge: badge.clone() }
            b { "{b.name}" }
            if b.earned.is_none() { span { "{share:.0} %" } }
        }
        if *more.read() {
            Sheet { title: b.name, onclose: move |()| more.set(false),
                div { class: "medal-big", Art { badge: badge.clone(), size: 168 } }
                p { "{b.text(units)}." }
                p { class: "muted", if let Some(day) = b.earned { "Earned: {day_name(day)}, {day.said(\"%-d %B %Y\")}" } else { "You have {b.what.text(b.has, units)}." } }
                button { class: "button second full", onclick: move |_| more.set(false), "Close" }
            }
        }
    }
}

#[component]
pub fn BadgesPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let units = app.profile.read().units;
    let known = daily.known.read();
    let Some(k) = known.as_ref() else {
        return rsx! { Head { title: "Badges" } Wait {} };
    };
    let settings = daily.settings.read();
    let won = challenges::won(&settings.won, &settings.challenges, &k.facts, k.today);
    let all = badges::all(&k.facts, k.today);
    let have = all.iter().filter(|b| b.earned.is_some()).count();
    let mut groups: Vec<(String, Vec<Badge>)> = Vec::new();
    for l in badges::LADDERS {
        // `Distance of the day` is one kind of value, but here it is added up.
        let what = l.what.name().trim_end_matches(" of the day");
        let name = say!("{what} {}", if l.scope == Scope::Day { "in one day" } else { "in all" });
        groups.push((name, all.iter().filter(|b| b.key == l.key).cloned().collect()));
    }
    rsx! {
        Head { title: "Badges", sub: "{have} of {all.len()}" }
        p { class: "muted", "They count what is on this device. Nobody else sees them." }
        div { class: "record-groups",
            if !won.is_empty() {
                section { class: "card",
                    h2 { "Challenges" }
                    div { class: "medals", for (i, (c, day)) in won.iter().enumerate() { Won { key: "{i}", task: c.key.to_string(), day: *day } } }
                }
            }
            for (name, list) in groups {
                section { key: "{name}", class: "card",
                    h2 { "{name}" }
                    div { class: "medals", for b in list { Medal { key: "{b.key}{b.level}", badge: b, units } } }
                }
            }
        }
    }
}
