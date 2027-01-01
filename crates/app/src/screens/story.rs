// SPDX-License-Identifier: Apache-2.0
use super::builder;
use crate::{
    model::{App, Screen},
    screens::daily::aims::tale::TaleRow,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Prose, Row, Segments, Sheet, Stat, TabHead},
    },
};
use chrono::{Datelike as _, Timelike as _};
use dioxus::prelude::*;
use paceborne_store::StoryProgress;
use paceborne_story::{
    base::{item_name, Cannot, Need, BUILDINGS},
    format::{Beat, Kind, Mission},
    library::{library, Page, Puzzle, SEASONS},
    time_of_day,
};
use std::collections::BTreeSet;

/// The mission to go on with: one that was left, or the first of the story that was not heard.
/// Also the scene at which it goes on.
pub fn next_mission(story: &StoryProgress) -> Option<(&'static Mission, usize)> {
    let all = library();
    let left = story
        .missions
        .iter()
        .filter(|(id, d)| d.next_scene > 0 && all.mission(id).is_some_and(|m| m.kind != Kind::Supply))
        .max_by_key(|(_, d)| d.last_ms)
        .and_then(|(id, d)| Some((all.mission(id)?, d.next_scene)));
    left.or_else(|| all.missions.iter().find(|m| m.kind == Kind::Story && !story.is_done(&m.id)).map(|m| (m, 0)))
}

fn is_open(mission: &Mission, story: &StoryProgress) -> bool {
    mission.needs.as_ref().is_none_or(|n| story.knows(n))
}

/// The days of the year that a special is made for, such as `30 December to 6 January`.
fn said_days(mission: &Mission) -> Option<String> {
    let said = |(month, day): (u32, u32)| {
        Some(chrono::NaiveDate::from_ymd_opt(2024, month, day)?.format("%-d %B").to_string())
    };
    let [from, to] = mission.days?;
    Some(format!("{} to {}", said(from)?, said(to)?))
}

/// The headland with its light, drawn for the head of the story.
#[component]
pub fn Coast() -> Element {
    rsx! {
        svg { class: "view", view_box: "0 0 400 280", preserve_aspect_ratio: "xMaxYMax meet", "aria-hidden": "true",
            defs {
                // The light grows weaker with the distance.
                linearGradient { id: "beam", gradient_units: "userSpaceOnUse", x1: "318", y1: "0", x2: "40", y2: "0",
                    stop { offset: "0", stop_color: "#ffd694", stop_opacity: ".42" }
                    stop { offset: "1", stop_color: "#ffd694", stop_opacity: "0" }
                }
                // Dusk behind the words, so that they never stand on light.
                linearGradient { id: "dusk", gradient_units: "userSpaceOnUse", x1: "150", y1: "0", x2: "300", y2: "0",
                    stop { offset: "0", stop_color: "#101c2a", stop_opacity: ".5" }
                    stop { offset: "1", stop_color: "#101c2a", stop_opacity: "0" }
                }
            }
            path { d: "M318 92 40 20v64z", fill: "url(#beam)" }
            path { d: "M318 92 400 62v44z", fill: "#ffd694", opacity: ".22" }
            path { d: "M-2000 236H0c60-8 120 4 190-2s140-10 210 2v44H-2000z", fill: "#16222f", opacity: ".85" }
            path { d: "M226 238c22-6 34-28 58-36s50-6 70-2 34 8 46 6v74H214z", fill: "#0d1620" }
            path { d: "M311 104h14l5 98h-24z", fill: "#e9e4da" }
            path { d: "M309.500 132h17l1.200 22h-19.400zM307.500 176h21l1.200 22h-23.400z", fill: "#a5452f" }
            path { d: "M310 104h16v-3h-16zM312 86h12v15h-12z", fill: "#0d1620" }
            path { d: "M313.500 88h9v11h-9z", fill: "#ffc35c" }
            path { d: "M311 86l7-7 7 7z", fill: "#0d1620" }
            path { d: "M340 206v-14l9-6 9 6v14zM356 206v-10h16v10z", fill: "#23303d" }
            path { d: "M345 198h3v4h-3zM361 200h3v3h-3zM366 200h3v3h-3z", fill: "#ffc35c" }
            path { d: "M-2000 252H0c40 3 80-3 130 0s90 5 140 0 90-3 130 1", stroke: "#5f7488", stroke_width: "1.2", fill: "none", opacity: ".5" }
            path { d: "M-2000 264H20c50 3 70-3 120 0s70 4 120 0", stroke: "#5f7488", stroke_width: "1.2", fill: "none", opacity: ".4" }
            path { d: "M-2000-1200H300V280H-2000z", fill: "url(#dusk)" }
        }
    }
}

#[component]
pub fn Story() -> Element {
    let app = use_context::<App>();
    let story = app.story.read();
    let all = library();
    let next = next_mission(&story);
    // Opens on the season that is being played.
    let playing = next.map_or(1, |(m, _)| m.season.max(1));
    let mut chosen = use_signal(|| playing);
    let season = *chosen.read();
    let name = SEASONS[season as usize - 1];
    let done = all.season(season).filter(|m| story.is_done(&m.id)).count();
    let count = all.season(season).count();
    let mut every = use_signal(|| false);
    let here = all.season(season).position(|m| next.is_some_and(|(n, _)| n.id == m.id)).unwrap_or(0);
    let listed: Vec<&'static Mission> = all
        .season(season)
        .enumerate()
        .filter(|(i, _)| *every.read() || (*i + 1 >= here && *i < here + 4))
        .map(|(_, m)| m)
        .collect();
    let listed_len = listed.len();
    let heard = all.missions.iter().filter(|m| story.is_done(&m.id)).count();
    let specials: Vec<Mission> = all.missions.iter().filter(|m| m.days.is_some()).cloned().collect();
    let today = chrono::Local::now().date_naive();
    let now: Vec<Mission> = specials.iter().filter(|m| m.is_for(today.month(), today.day())).cloned().collect();
    let extra: Vec<(&str, Vec<&'static Mission>)> = [
        ("Side missions", Kind::Side),
        ("Supply runs, as long as you like", Kind::Supply),
        ("At home, without a run", Kind::Home),
        ("With intervals", Kind::Interval),
        ("Race day", Kind::Race),
        ("Eight weeks to half an hour", Kind::Beginner),
        ("Slack Water, the radio show", Kind::Radio),
    ]
    .into_iter()
    .map(|(name, kind)| {
        (
            name,
            all.missions
                .iter()
                .filter(|m| m.kind == kind && m.series.is_none() && m.days.is_none())
                .collect::<Vec<_>>(),
        )
    })
    .filter(|(_, list)| !list.is_empty())
    .collect();
    rsx! {
        TabHead { title: "Story" }
        div { class: "columns",
            div {
                if let Some((mission, scene)) = next {
                    section { class: "scene",
                        Coast {}
                        p { class: "over", if scene > 0 { "Go on at part {scene + 1}" } else { "Season {mission.season}, mission {mission.number}" } }
                        h2 { "{mission.title}" }
                        p { "{mission.summary}" }
                        div { class: "actions",
                            button { class: "button lamp", onclick: { let id = mission.id.clone(); move |_| app.open(Screen::Start(Some(id.clone()))) }, Glyph { icon: Icon::Go, size: 20 } "Start" }
                        }
                    }
                }
                if !now.is_empty() {
                    section {
                        h2 { style: "margin-bottom:.5rem", "For these days of the year" }
                        div { class: "rows", for m in now { MissionRow { key: "{m.id}", mission: m } } }
                    }
                }
                section {
                    Segments { label: "Season", options: (1..=SEASONS.len()).map(|n| n.to_string()).collect::<Vec<_>>(), chosen: season as usize - 1,
                        onchange: move |i: usize| { chosen.set(i as u32 + 1); every.set(false); } }
                    div { class: "section-head", style: "margin:1rem 0 .5rem", h2 { "Season {season}: {name}" } span { class: "muted tally", "{done} of {count}" } }
                    div { class: "rows",
                        for m in listed { MissionRow { key: "{m.id}", mission: m.clone() } }
                    }
                    if !*every.read() && listed_len < count {
                        button { class: "text-button", onclick: move |_| every.set(true), "Show all {count}" }
                    }
                }
            }
            div {
                BaseCard {}
                if heard > 0 {
                    section { class: "card",
                        h2 { "So far" }
                        dl { class: "stats",
                            Stat { name: "Missions", value: "{heard}" }
                            Stat { name: "Chases escaped", value: "{story.escaped}" }
                            Stat { name: "Times caught", value: "{story.caught}" }
                        }
                    }
                }
                div { class: "rows",
                    TaleRow {}
                    Row { icon: Icon::Book, title: "Codex", text: "People, places and what is known", value: format!("{}", all.codex.iter().filter(|p| story.codex.contains(&p.id)).count()), onclick: move |()| app.open(Screen::Codex) }
                    Row { icon: Icon::Edit, title: "Your missions", text: "Write one, or open one from a friend", onclick: move |()| app.open(Screen::Builder(builder::Page::List)) }
                }
                section {
                    div { class: "section-head", style: "margin-bottom:.5rem", h2 { "Short stories to run" } }
                    div { class: "rows",
                        for s in &all.series {
                            {
                                let count = all.in_series(&s.page.id).count();
                                let done = all.in_series(&s.page.id).filter(|m| story.is_done(&m.id)).count();
                                let id = s.page.id.clone();
                                rsx! { Row { key: "{id}", icon: Icon::Book, title: s.page.title.clone(), text: s.short.clone(), value: format!("{done} of {count}"), onclick: move |()| app.open(Screen::Series(id.clone())) } }
                            }
                        }
                    }
                }
                section {
                    h2 { style: "margin-bottom:.5rem", "For special days" }
                    div { class: "rows", for m in specials { MissionRow { key: "{m.id}", mission: m } } }
                }
                for (name, list) in extra {
                    section { key: "{name}",
                        div { class: "section-head", style: "margin-bottom:.5rem", h2 { "{name}" } span { class: "muted tally", "{list.iter().filter(|m| story.is_done(&m.id)).count()} of {list.len()}" } }
                        Few { list: list.into_iter().cloned().collect::<Vec<_>>() }
                    }
                }
            }
        }
    }
}

/// A short series: what it is about, its missions, and the letters that came with them.
#[component]
pub fn SeriesPage(id: String) -> Element {
    let app = use_context::<App>();
    let hear = use_signal(|| None::<String>);
    let story = app.story.read();
    let all = library();
    let Some(series) = all.series.iter().find(|s| s.page.id == id) else {
        return rsx! { Head { title: "Story" } };
    };
    let missions: Vec<&Mission> = all.in_series(&id).collect();
    let next = missions.iter().find(|m| !story.is_done(&m.id));
    let mut letters = series.letters.iter().filter(|e| story.is_done(&e.needs)).peekable();
    let started = missions.iter().any(|m| story.is_done(&m.id));
    rsx! {
        Head { title: series.page.title.clone() }
        section { class: "scene",
            Coast {}
            p { "{series.short}" }
            if let Some(m) = next {
                div { class: "actions",
                    button { class: "button lamp", onclick: { let id = m.id.clone(); move |_| app.open(Screen::Start(Some(id.clone()))) }, Glyph { icon: Icon::Go, size: 20 } if started { "Go on with \u{201c}{m.title}\u{201d}" } else { "Start" } }
                }
            } else {
                p { b { "You have run all of it." } }
            }
        }
        Prose { text: series.page.text.clone() }
        section {
            h2 { style: "margin-bottom:.5rem", "Missions" }
            div { class: "rows", for m in missions { MissionRow { key: "{m.id}", mission: m.clone() } } }
        }
        section {
            h2 { style: "margin-bottom:.5rem", "Letters" }
            if letters.peek().is_none() { p { class: "muted", "Each mission leaves one here once you have run it." } }
            for e in letters { CodexEntry { key: "{e.page.id}", page: &e.page, hear } }
        }
    }
}

/// The first open ones of a list, and all of them when asked.
#[component]
fn Few(list: Vec<Mission>) -> Element {
    let app = use_context::<App>();
    let mut every = use_signal(|| false);
    let story = app.story.read();
    // The radio begins with what goes out at this hour.
    let now = time_of_day(chrono::Local::now().hour());
    let on_air = match list.first().map(|m| m.kind) {
        Some(Kind::Radio) => library().programmes(now, |id| story.is_done(id)),
        _ => Vec::new(),
    };
    let from = list.iter().position(|m| !story.is_done(&m.id)).unwrap_or(0);
    let shown: Vec<Mission> = if *every.read() {
        list.clone()
    } else if !on_air.is_empty() {
        on_air.into_iter().take(3).cloned().collect()
    } else {
        list.iter().skip(from).take(3).cloned().collect()
    };
    let more = shown.len() < list.len();
    rsx! {
        div { class: "rows", for m in shown { MissionRow { key: "{m.id}", mission: m } } }
        if more { button { class: "text-button", onclick: move |_| every.set(true), "Show all {list.len()}" } }
    }
}

#[component]
fn MissionRow(mission: Mission) -> Element {
    let app = use_context::<App>();
    let story = app.story.read();
    let (done, open) = (story.is_done(&mission.id), is_open(&mission, &story));
    let next = !done && open;
    let before = mission.needs.as_deref().and_then(|n| library().mission(n)).map_or("", |m| &m.title);
    let id = mission.id.clone();
    rsx! {
        button { class: if open { "row" } else { "row locked" }, onclick: move |_| app.open(Screen::Mission(id.clone())),
            span { class: if done { "mission-number done" } else if next { "mission-number next" } else { "mission-number" },
                if done { Glyph { icon: Icon::Check, size: 20 } } else if open { "{mission.number}" } else { Glyph { icon: Icon::Lock, size: 18 } }
            }
            span { class: "row-text", b { "{mission.title}" }
                span { if let Some(days) = said_days(&mission) { "{mission.minutes} min, {days}" } else if open && mission.kind == Kind::Supply { "Until you stop" } else if open { "{mission.minutes} min" } else { "Opens after \u{201c}{before}\u{201d}" } }
            }
            Glyph { icon: Icon::Next, size: 18 }
        }
    }
}

#[component]
pub fn MissionPage(id: String) -> Element {
    let app = use_context::<App>();
    let Some(mission) = builder::find(app, &id) else { return rsx! { Head { title: "Mission" } } };
    let story = app.story.read();
    let (done, open) = (story.is_done(&id), is_open(&mission, &story));
    let known = done || story.knows(&id);
    let before =
        mission.needs.as_deref().and_then(|n| library().mission(n)).map(|m| m.title.clone()).unwrap_or_default();
    let choices = {
        let mut n = 0;
        mission.walk(&mut |b| n += usize::from(matches!(b, Beat::Choice { .. })));
        n
    };
    let mut voices: Vec<String> = Vec::new();
    mission.walk(&mut |b| {
        if let Beat::Say { who, .. } = b {
            let name = library().person(who).map_or_else(|| who.clone(), |p| p.name.clone());
            if !voices.contains(&name) {
                voices.push(name);
            }
        }
    });
    let start = id.clone();
    let series = mission.series.as_ref().and_then(|id| library().series.iter().find(|s| s.page.id == *id));
    let place = match series {
        Some(s) => format!("{}, mission {}", s.page.title, mission.number),
        None => match mission.kind {
            Kind::Story if mission.number == 0 => "Your own mission".into(),
            Kind::Story => format!("Season {}, mission {}", mission.season, mission.number),
            Kind::Side => match said_days(&mission) {
                Some(days) => format!("A special, {days}"),
                None => "A side mission".into(),
            },
            Kind::Supply => "A supply run".into(),
            Kind::Home => "At home, without a run".into(),
            Kind::Interval => "With intervals".into(),
            Kind::Race => "Race day".into(),
            Kind::Beginner => format!("Eight weeks to half an hour, run {}", mission.number),
            Kind::Radio => "Slack Water, the radio show".into(),
        },
    };
    rsx! {
        Head { title: mission.title.clone(), sub: place }
        section { class: "scene",
            Coast {}
            p { "{mission.summary}" }
            if open {
                div { class: "actions",
                    button { class: "button lamp", onclick: move |_| app.open(Screen::Start(Some(start.clone()))), Glyph { icon: Icon::Go, size: 20 } if done && mission.kind == Kind::Home { "Do it again" } else if done { "Run it again" } else { "Start" } }
                }
            } else {
                p { class: "over", "It follows on \u{201c}{before}\u{201d}, which you have not heard." }
                div { class: "actions",
                    button { class: "button second", onclick: move |_| app.open(Screen::Start(Some(start.clone()))), "Start it all the same" }
                }
            }
        }
        section { class: "card",
            dl { class: "stats",
                if mission.kind != Kind::Supply { Stat { name: "Planned", value: "{mission.minutes}", unit: "min" } }
                Stat { name: "Parts", value: "{mission.scenes.len()}" }
                if mission.kind != Kind::Home { Stat { name: "Chases", value: "{mission.chases()}" } }
                if choices > 0 { Stat { name: "Choices", value: "{choices}" } }
            }
            if !mission.want.is_empty() {
                p { class: "muted", "Worth looking for: {mission.want.iter().map(|w| item_name(w).to_lowercase()).collect::<Vec<_>>().join(\", \")}." }
            }
            if !voices.is_empty() { p { class: "muted", "With {voices.join(\", \")}." } }
            Before { id: id.clone() }
        }
        if !builder::is_own(&id) { super::voices::Unvoiced { mission: id.clone() } }
        if known || (open && mission.kind == Kind::Radio) { super::listen::Listen { key: "{id}", mission: mission.clone() } }
        if builder::is_own(&id) { builder::OwnActions { id: id.clone() } }
        if known || builder::is_own(&id) { Script { mission: mission.clone() } }
    }
}

/// The missions that led to this one, the last first, at most three.
fn led_to(id: &str) -> Vec<&'static Mission> {
    let all = library();
    let before = |m: &Mission| m.needs.as_deref().and_then(|n| all.mission(n));
    std::iter::successors(all.mission(id).and_then(before), |m| before(m)).take(3).collect()
}

/// What happened in the missions before this one, for somebody who was away for a while.
#[component]
fn Before(id: String) -> Element {
    let app = use_context::<App>();
    let story = app.story.read();
    let list: Vec<&Mission> = led_to(&id).into_iter().filter(|m| story.knows(&m.id)).rev().collect();
    rsx! {
        if !list.is_empty() {
            details { class: "fold",
                summary { b { "What came before" } }
                div { class: "prose",
                    for m in list { p { key: "{m.id}", b { "{m.title}. " } "{m.summary}" } }
                }
            }
        }
    }
}

/// The words of a mission that was heard, to read again.
#[component]
pub fn Script(mission: Mission, #[props(default)] open: bool) -> Element {
    let mut lines: Vec<(String, String)> = Vec::new();
    mission.walk(&mut |b| {
        if let Beat::Say { who, text, .. } = b {
            let name = library().person(who).map_or_else(|| who.clone(), |p| p.name.clone());
            lines.push((name, text.clone()));
        }
    });
    rsx! {
        details { class: "card fold", open,
            summary { b { "Read it" } }
            p { class: "fine", "Both ways of every choice and chase are here." }
            div { class: "prose",
                for (i, (who, text)) in lines.iter().enumerate() { p { key: "{i}", b { "{who}: " } "{text}" } }
            }
        }
    }
}

/// The days of the last week on which something was recorded. They keep the spirits up at the base.
fn days_out(app: App) -> u32 {
    let from = chrono::Utc::now().timestamp_millis() - 7 * 86_400_000;
    let list = app.activities.read();
    let days: BTreeSet<_> = list.iter().filter(|a| a.start_ms > from).map(crate::model::date_of).collect();
    days.len() as u32
}

/// What a level of a building gives, in words.
fn gives(list: &[(Need, u32)]) -> String {
    let mut words: Vec<String> = list.iter().map(|(n, by)| format!("{} for {by}", n.name().to_lowercase())).collect();
    let last = words.pop().unwrap_or_default();
    if words.is_empty() {
        last
    } else {
        format!("{} and {last}", words.join(", "))
    }
}

/// What a piece of work costs, and what of it is there.
#[component]
fn Cost(cost: Vec<(&'static str, u32)>) -> Element {
    let app = use_context::<App>();
    let story = app.story.read();
    let have = |item: &str| story.base.items.get(item).copied().unwrap_or(0);
    rsx! {
        div { class: "items",
            for (item, n) in cost {
                span { key: "{item}", class: if have(item) >= n { "item" } else { "item short" }, "{have(item)}/{n} {item_name(item)}" }
            }
        }
    }
}

/// Whether there is enough food, beds, spirits and safety for the people who want to live here.
#[component]
fn Needs() -> Element {
    let app = use_context::<App>();
    let story = app.story.read();
    let (base, runs) = (&story.base, days_out(app));
    let wish = base.wish();
    let text = match base.short_of(runs) {
        Some(need) => {
            let away = wish - base.people(runs);
            let who = if away == 1 { "One more person".to_string() } else { format!("{away} more people") };
            let why = match need {
                Need::Food => "there is not enough to eat",
                Need::Beds => "there are not enough beds",
                Need::Spirits => "it is a gloomy place just now",
                Need::Safety => "it does not feel safe yet",
            };
            format!("{who} would come, but {why}.")
        }
        None => "Everybody who wants to live here can.".to_string(),
    };
    rsx! {
        section { class: "card",
            h2 { "Enough for" }
            div { class: "needs",
                for need in Need::ALL {
                    {
                        let n = base.enough(need, runs);
                        let part = f64::from(n) / f64::from(wish.max(n)) * 100.0;
                        rsx! {
                            div { key: "{need.name()}",
                                span { "{need.name()}" }
                                span { class: "meter", i { class: if n >= wish { "full" }, style: "width:{part:.0}%" } }
                                b { "{n}" }
                            }
                        }
                    }
                }
            }
            p { "{text}" }
            p { class: "fine", "Every day on which you were out in the last week lifts the spirits, up to four. A week of rest takes nothing away that was built." }
        }
    }
}

/// The ground that is free, and what comes next.
#[component]
fn Ground() -> Element {
    let app = use_context::<App>();
    let story = app.story.read();
    let base = &story.base;
    let free = match base.room() {
        0 => "Every piece of ground is taken.".to_string(),
        1 => "Room for one more building.".to_string(),
        n => format!("Room for {n} more buildings."),
    };
    rsx! {
        section { class: "card",
            h2 { "Ground" }
            p { "{free}" }
            if let Some((land, enough)) = base.next_land() {
                p { class: "muted", b { "{land.name}. " } "{land.about}" }
                Cost { cost: land.cost.to_vec() }
                button { class: "button small full", disabled: !enough,
                    onclick: move |_| {
                        app.set_story(|s| { s.base.clear_land(); });
                        app.say(format!("{} is clear", land.name));
                    },
                    "Clear it"
                }
            }
        }
    }
}

#[component]
fn BaseCard() -> Element {
    let app = use_context::<App>();
    let story = app.story.read();
    let ready = BUILDINGS.iter().filter(|b| story.base.can_build(b.id, |m| story.is_done(m)).is_ok()).count();
    let people = story.base.people(days_out(app));
    rsx! {
        button { class: "card press", onclick: move |_| app.open(Screen::Base),
            div { class: "section-head", style: "margin:0",
                h2 { "Harrow Light" }
                span { class: "muted", "{people} people" }
            }
            div { class: "meter", i { style: "width:{(story.base.progress() * 100.0).max(2.0):.0}%" } }
            p { class: "muted",
                {if ready == 1 { "You have enough for one piece of work.".to_string() } else if ready > 1 { format!("You have enough for {ready} pieces of work.") } else { "Bring things home from your runs to build it up.".to_string() }}
            }
        }
    }
}

#[component]
pub fn BasePage() -> Element {
    let app = use_context::<App>();
    let mut asking = use_signal(|| false);
    let story = app.story.read();
    let base = &story.base;
    rsx! {
        Head { title: "Harrow Light", sub: format!("{} people live here", base.people(days_out(app))) }
        div { class: "columns", Needs {} Ground {} }
        section { class: "card",
            h2 { "In the store" }
            if base.items.is_empty() {
                p { class: "muted", "Empty shelves. Everything you find on a mission ends up here." }
            } else {
                div { class: "items",
                    for (item, n) in &base.items { span { key: "{item}", class: "item", "{n} \u{d7} {item_name(item)}" } }
                }
            }
        }
        div { class: "tiles", style: "grid-template-columns:repeat(auto-fill,minmax(min(100%,17rem),1fr))",
            for b in &BUILDINGS {
                section { key: "{b.id}", class: "card",
                    div { class: "section-head", style: "margin:0",
                        h2 { "{b.name}" }
                        span { class: "muted", if base.level(b.id) == 0 { "Not built" } else { "Level {base.level(b.id)} of {b.levels}" } }
                    }
                    p { class: "muted", "{b.about}" }
                    p { class: "fine", "Each level: {gives(b.gives)}." }
                    match base.can_build(b.id, |m| story.is_done(m)) {
                        Err(Cannot::Finished) => rsx! { p { class: "tone-move", b { "Finished" } } },
                        Err(Cannot::NeedsFirst(after)) => rsx! {
                            p { class: "fine", "First build: {BUILDINGS.iter().find(|o| o.id == after).map_or(after, |o| o.name)}." }
                        },
                        Err(Cannot::NeedsMission(m)) => rsx! {
                            p { class: "fine", "Opens after \u{201c}{library().mission(m).map_or(m, |m| &m.title)}\u{201d}." }
                        },
                        other => rsx! {
                            Cost { cost: base.cost(b) }
                            if other == Err(Cannot::NoLand) { p { class: "fine", "Clear a piece of ground first." } }
                            button { class: "button small full", disabled: other.is_err(),
                                onclick: move |_| {
                                    app.set_story(|s| { let done: BTreeSet<String> = s.missions.keys().filter(|m| s.is_done(m)).cloned().collect(); let _ = s.base.build(b.id, |m| done.contains(m)); });
                                    app.say(format!("{}: work done", b.name));
                                },
                                if base.level(b.id) == 0 { "Build" } else { "Improve" }
                            }
                        },
                    }
                }
            }
        }
        if !base.built.is_empty() {
            button { class: "text-button", onclick: move |_| asking.set(true), "Start the base again" }
        }
        if *asking.read() {
            Sheet { title: "Start the base again?", onclose: move |()| asking.set(false),
                p { class: "muted", "Every building is taken down, and all that it cost goes back into the store. The missions you finished stay finished." }
                button { class: "button full",
                    onclick: move |_| {
                        app.set_story(|s| s.base.restart());
                        asking.set(false);
                        app.say("Everything is back in the store".to_string());
                    },
                    "Take it all down"
                }
            }
        }
    }
}

#[component]
pub fn CodexPage() -> Element {
    let app = use_context::<App>();
    let story = app.story.read();
    let all = &library().codex;
    let (letters, pages): (Vec<_>, Vec<_>) =
        all.iter().filter(|p| story.codex.contains(&p.id)).partition(|p| p.is_letter());
    let known = letters.len() + pages.len();
    let mut heard: Vec<&Mission> = library().missions.iter().filter(|m| story.is_done(&m.id)).collect();
    heard.sort_by_key(|m| std::cmp::Reverse(story.missions.get(&m.id).map(|d| d.last_ms)));
    let mut puzzles = library().puzzles.iter().filter(|p| story.is_done(&p.needs)).peekable();
    let mut extras = library().extras.iter().filter(|e| story.is_done(&e.needs)).peekable();
    // The page whose recording is wanted. There is one player.
    let hear = use_signal(|| None::<String>);
    rsx! {
        Head { title: "Codex", sub: format!("{known} of {} pages", all.len()) }
        if known == 0 {
            p { class: "muted", "Pages open while you run the missions." }
        }
        if !letters.is_empty() {
            h2 { "Letters" }
            for page in letters { CodexEntry { key: "{page.id}", page, hear } }
            if !pages.is_empty() { h2 { "People, places and finds" } }
        }
        for page in pages { CodexEntry { key: "{page.id}", page, hear } }
        if puzzles.peek().is_some() {
            h2 { "Puzzles" }
            for puzzle in puzzles { PuzzleEntry { key: "{puzzle.page.id}", puzzle } }
        }
        if extras.peek().is_some() {
            h2 { "Extras" }
            for e in extras { CodexEntry { key: "{e.page.id}", page: &e.page, hear } }
        }
        if !heard.is_empty() {
            h2 { "Recordings" }
            p { class: "muted", "Everything you heard on a run is kept. Listen to it again, or read it." }
            div { class: "rows",
                for m in heard.into_iter().take(5) {
                    Row { key: "{m.id}", icon: Icon::Go, title: m.title.clone(), text: "{m.minutes} min", onclick: move |()| app.open(Screen::Mission(m.id.clone())) }
                }
            }
        }
    }
}

/// One page, and the recording of the moment when it was found.
#[component]
fn CodexEntry(page: &'static Page, hear: Signal<Option<String>>) -> Element {
    let app = use_context::<App>();
    let mut hear = hear;
    let from = use_hook(|| library().opened_in(&page.id)).filter(|(m, _)| app.story.read().is_done(&m.id));
    let wanted = hear.read().as_deref() == Some(page.id.as_str());
    rsx! {
        details { class: "card fold",
            summary { b { "{page.title}" } }
            Prose { text: page.text.clone() }
            if let Some((mission, scene)) = from {
                if wanted {
                    div { class: "in-card", super::listen::Listen { mission: mission.clone(), only: scene } }
                } else {
                    button { class: "text-button flush", onclick: move |_| hear.set(Some(page.id.clone())), "Hear where you found it" }
                }
            }
        }
    }
}

/// A puzzle that stays until somebody has the answer. Nothing in the story waits for it.
#[component]
fn PuzzleEntry(puzzle: &'static Puzzle) -> Element {
    let app = use_context::<App>();
    let mut answer = use_signal(String::new);
    let mut wrong = use_signal(|| false);
    let mut hint = use_signal(|| false);
    let solved = app.story.read().flags.contains(&puzzle.flag());
    let page = &puzzle.page;
    let look = move |e: FormEvent| {
        e.prevent_default();
        let right = puzzle.is_right(&answer.read());
        wrong.set(!right);
        if right {
            app.set_story(|s| s.flags.extend([puzzle.flag()]));
        }
    };
    rsx! {
        details { class: "card fold",
            summary { b { "{page.title}" } if solved { span { class: "muted", " solved" } } }
            Prose { text: page.text.clone() }
            if solved {
                div { role: "status", Prose { text: puzzle.found.clone() } }
            } else {
                form { class: "form", onsubmit: look,
                    label { class: "field", span { "Your answer" } input { maxlength: "60", autocomplete: "off", value: "{answer}", oninput: move |e| { wrong.set(false); answer.set(e.value()); } } }
                    if *wrong.read() { p { class: "muted", role: "status", "Not that. There is no hurry." } }
                    if *hint.read() { p { class: "muted", role: "status", "{puzzle.hint}" } }
                    div { class: "pair",
                        button { class: "button second", r#type: "submit", "Try it" }
                        if !*hint.read() { button { class: "text-button", r#type: "button", onclick: move |_| hint.set(true), "A hint" } }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mark_in_the_codex_is_closed() {
        for page in &library().codex {
            for part in page.text.split("\n\n") {
                assert!(part.matches("**").count() % 2 == 0, "{}: {part}", page.id);
                assert!(part.split("**").all(|piece| piece.matches('*').count() % 2 == 0), "{}: {part}", page.id);
            }
        }
    }

    #[test]
    fn a_mission_knows_what_led_to_it() {
        let ids = |id| led_to(id).iter().map(|m| m.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids("s01m03"), ["s01m02", "s01m01"]);
        assert_eq!(ids("s02m01"), ["s01m40", "s01m39", "s01m38"]);
        assert!(ids("nobody").is_empty());
    }
}
