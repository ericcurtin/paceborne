// SPDX-License-Identifier: Apache-2.0
//! Challenges, and the week of friends side by side.

use super::{open, season, use_ask, view, Face, Friends, Page, Tell};
use crate::{
    model::{midnight, today, week_of, App},
    screens::training::state::Training,
    ui::{
        counted,
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Sheet},
    },
};
use chrono::{Datelike as _, Days, Local, Months, NaiveDate, TimeZone as _};
use dioxus::prelude::*;
use paceborne_core::{
    units::{clock, count, duration, Units},
    Sport,
};
use paceborne_health::Kind;
use paceborne_social::*;
use paceborne_story::library::{library, SEASONS};
use paceborne_words::{rsx, say, Dated};

/// People in order, each with a value in words. A press opens what counted, or the person.
#[component]
pub fn Board(places: Vec<(Place, String)>) -> Element {
    let app = use_context::<App>();
    if places.is_empty() {
        return rsx! { p { class: "muted", "Nobody is in this list yet." } };
    }
    rsx! {
        ol { class: "rows board",
            for (place, value) in places {
                {
                    let to = place.item.clone().map_or(Page::Person(place.person.name.clone()), Page::Item);
                    rsx! {
                        li { key: "{place.person.name}",
                            button { class: if place.person.me { "row me" } else { "row" }, onclick: move |_| open(app, to.clone()),
                                b { class: "rank", "{place.rank}" }
                                Face { person: place.person.clone() }
                                span { class: "row-text", b { if place.person.me { "You" } else { "{place.person.shown}" } } }
                                span { class: "row-value", "{value}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

const AIMS: [(Aim, &str); 9] = [
    (Aim::MostDistance, "The most distance"),
    (Aim::MostTime, "The most time"),
    (Aim::MostAscent, "The most metres up"),
    (Aim::MostActivities, "The most activities"),
    (Aim::MostEffort, "The most effort"),
    (Aim::Longest, "The longest activity"),
    (Aim::Fastest, "The fastest over a distance"),
    (Aim::Together, "A distance for all together"),
    (Aim::Season, "A season of the story, run by all together"),
];

fn aim_name(aim: Aim) -> &'static str {
    AIMS.iter().find(|a| a.0 == aim).map_or("", |a| a.1)
}

fn value(aim: Aim, v: f64, units: Units) -> String {
    match aim {
        Aim::MostDistance | Aim::Longest | Aim::Together => units.distance_named(v),
        Aim::MostTime => duration(v),
        Aim::MostAscent => units.height(v),
        Aim::MostActivities => count(v as i64),
        Aim::Season => counted(v as usize, "mission", "missions"),
        Aim::MostEffort => count(v.round() as i64),
        Aim::Fastest => clock(v),
    }
}

fn date(ms: i64) -> NaiveDate {
    Local.timestamp_millis_opt(ms).earliest().map_or_else(today, |t| t.date_naive())
}

fn span(c: &Challenge) -> String {
    // The end is the midnight after the last day.
    say!("{} to {}", date(c.from_ms).said("%-d %b"), date(c.to_ms - 1).said("%-d %b"))
}

/// What is left of the time.
fn left(c: &Challenge) -> String {
    let now = paceborne_tracker::link::now_ms();
    if c.to_ms <= now {
        return "Over".into();
    }
    if c.from_ms > now {
        return "Not begun".into();
    }
    match (c.to_ms - now) / 86_400_000 {
        0 => "Last day".into(),
        1 => "1 day left".into(),
        n => say!("{n} days left"),
    }
}

/// Usual lengths of a challenge: name, first and last day. The weekend begins on Friday.
fn spans(now: NaiveDate) -> [(&'static str, NaiveDate, NaiveDate); 5] {
    let day = u64::from(now.weekday().num_days_from_monday());
    let monday = now - Days::new(day);
    let first = now - Days::new(u64::from(now.day0()));
    let next = first + Months::new(1);
    [
        ("This weekend", now.max(monday + Days::new(4)), monday + Days::new(6)),
        ("This week", monday, monday + Days::new(6)),
        ("This month", first, next - Days::new(1)),
        ("Next month", next, next + Months::new(1) - Days::new(1)),
        ("30 days", now, now + Days::new(29)),
    ]
}

/// The club of the challenge that is being written.
static CLUB: GlobalSignal<Option<String>> = Signal::global(|| None);

/// For the next person on this device.
pub fn forget() {
    *CLUB.write() = None;
}

pub fn new_for(app: App, club: String) {
    *CLUB.write() = Some(club);
    open(app, Page::Challenge("new".into()));
}

#[component]
pub fn ChallengesPage() -> Element {
    let app = use_context::<App>();
    let got = use_ask(|| Challenges {});
    let start = move |_| {
        *CLUB.write() = None;
        open(app, Page::Challenge("new".into()));
    };
    let list = match view(got) {
        Err(wait) => wait,
        Ok(all) if all.is_empty() => rsx! {
            Empty { icon: Icon::Flame, title: "No challenges", text: "The most distance in a month, the fastest 5 km, or a goal for all together.", button { class: "button", onclick: start, "Start a challenge" } }
        },
        Ok(all) => rsx! {
            div { class: "rows",
                for c in all {
                    {
                        let id = c.id.clone();
                        rsx! { Row { key: "{c.id}", icon: Icon::Flame, tone: if c.joined { "lamp" } else { "" }, title: c.title.clone(), text: "{aim_name(c.aim)} \u{b7} {span(&c)} \u{b7} {left(&c)}", onclick: move |()| open(app, Page::Challenge(id.clone())) } }
                    }
                }
            }
        },
    };
    rsx! {
        Head { title: "Challenges", button { class: "icon-button", "aria-label": "Start a challenge", onclick: start, Glyph { icon: Icon::Plus } } }
        {list}
    }
}

#[component]
pub fn ChallengeView(id: String) -> Element {
    if id == "new" {
        return rsx! { NewChallenge {} };
    }
    rsx! { OneChallenge { id } }
}

#[component]
fn OneChallenge(id: String) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let units = app.profile.read().units;
    let mut sure = use_signal(|| false);
    let key = id.clone();
    let got = use_ask(move || GetBoard { id: key.clone() });
    let (c, places) = match view(got) {
        Ok(v) => v,
        Err(wait) => return rsx! { Head { title: "Challenge" } {wait} },
    };
    let sports = if c.sports.is_empty() {
        "Every sport".into()
    } else {
        c.sports.iter().map(|s| s.name()).collect::<Vec<_>>().join(", ")
    };
    let sum: f64 = places.iter().map(|p| p.value).sum();
    let part = c.goal.filter(|g| *g > 0.0).map(|g| (sum / g * 100.0).min(100.0));
    let (join, on, end) = (id.clone(), !c.joined, id.clone());
    rsx! {
        Head { title: c.title.clone(), sub: "{span(&c)} \u{b7} {left(&c)}" }
        div { class: "columns",
            div {
                section { class: "card form",
                    p { b { "{aim_name(c.aim)}" if let Some(m) = c.meters.filter(|_| c.aim == Aim::Fastest) { ": {units.distance_named(m)}" } } }
                    p { class: "muted", "{sports}" }
                    if c.aim == Aim::Fastest { p { class: "fine", "The time over the distance is worked out from the average of an activity that is at least that long." } }
                    if !c.text.is_empty() { p { class: "prose", "{c.text}" } }
                    if let (Aim::Together, Some(part), Some(goal)) = (c.aim, part, c.goal) {
                        p { class: "big", "{units.distance_named(sum)}" small { " of {units.distance_named(goal)}" } }
                        div { class: "meter", role: "img", "aria-label": "{part:.0} percent", i { style: "width:{part:.1}%" } }
                    }
                    p { class: "fine", "From {c.by.shown}" if let Some(club) = &c.club { ", {club.name}" } }
                    button { class: if on { "button full" } else { "button second full" }, onclick: move |_| friends.send(JoinChallenge { id: join.clone(), on }, ""), if on { "Take part" } else { "Take part no longer" } }
                    if c.by.me { button { class: "text-button", onclick: move |_| sure.set(true), "Delete the challenge" } }
                }
            }
            div {
                div { class: "section-head", h2 { if c.aim == Aim::Season { "Who ran them" } else { "Order" } } span { if c.people == 1 { "1 takes part" } else { "{c.people} take part" } } }
                if c.aim == Aim::Season { season::Telling { challenge: c.clone() } }
                Board { places: places.into_iter().map(|p| { let v = value(c.aim, p.value, units); (p, v) }).collect::<Vec<_>>() }
                p { class: "fine", "Only activities that are shared with you count here, so others may see another order." }
            }
        }
        if *sure.read() {
            Sheet { title: "Delete the challenge?", onclose: move |()| sure.set(false),
                p { "It goes for everybody." }
                button { class: "button bad full", onclick: move |_| {
                    let id = end.clone();
                    spawn(async move { if friends.tell(EndChallenge { id }).await.is_some() { app.back(); friends.again(); } });
                }, "Delete" }
            }
        }
    }
}

#[component]
fn NewChallenge() -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let units = app.profile.read().units;
    let mut title = use_signal(String::new);
    let mut text = use_signal(String::new);
    let mut aim = use_signal(|| Aim::MostDistance);
    let mut sports = use_signal(|| vec![app.profile.peek().last_sport]);
    let mut from = use_signal(|| today().to_string());
    let mut to = use_signal(|| (today() + Days::new(29)).to_string());
    let mut way = use_signal(String::new);
    let mut season = use_signal(|| 1u32);
    let mut seen = use_signal(|| Seen::Followers);
    let mut wrong = use_signal(String::new);
    let club = CLUB.read().clone();
    let build = move || -> Result<Challenge, String> {
        let first: NaiveDate = from.peek().parse().map_err(|_| "Choose the first day.")?;
        let last: NaiveDate = to.peek().parse().map_err(|_| "Choose the last day.")?;
        if last < first {
            return Err("The last day is before the first.".into());
        }
        let aim = *aim.peek();
        let meters = if matches!(aim, Aim::Fastest | Aim::Together) {
            let far = way.peek().trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0);
            Some(far.ok_or("Write the distance.")? * units.long())
        } else {
            None
        };
        Ok(Challenge {
            title: title.peek().trim().into(),
            text: text.peek().trim().into(),
            aim,
            sports: sports.peek().clone(),
            meters: meters.filter(|_| aim == Aim::Fastest),
            goal: meters.filter(|_| aim == Aim::Together),
            missions: if aim == Aim::Season {
                library().season(*season.peek()).map(|m| m.id.clone()).collect()
            } else {
                Vec::new()
            },
            from_ms: midnight(first),
            to_ms: midnight(last + Days::new(1)),
            seen: if CLUB.peek().is_some() { Seen::Me } else { *seen.peek() },
            ..Challenge::default()
        })
    };
    let save = move |_| match build() {
        Err(why) => wrong.set(why),
        Ok(challenge) => {
            let club = CLUB.peek().clone();
            spawn(async move {
                match friends.ask(SetChallenge { challenge, club }).await {
                    Ok(made) => {
                        app.back();
                        friends.again();
                        open(app, Page::Challenge(made.id));
                    }
                    Err(why) => wrong.set(why),
                }
            });
        }
    };
    let chosen = *aim.read();
    // Those that were done before come first; the rest is behind the list.
    let mut mine: Vec<Sport> = Vec::new();
    for a in app.activities.read().iter() {
        if !mine.contains(&a.sport) && mine.len() < 8 {
            mine.push(a.sport);
        }
    }
    for s in [Sport::Run, Sport::Walk, Sport::Ride] {
        if !mine.contains(&s) {
            mine.push(s);
        }
    }
    rsx! {
        Head { title: "Start a challenge" }
        section { class: "card form",
            label { class: "field", span { "Name" } input { maxlength: "100", placeholder: "100 km in January", initial_value: "{title}", oninput: move |e| title.set(e.value()) } }
            label { class: "field", span { "Who wins" }
                select { onchange: move |e| if let Some(a) = e.value().parse::<usize>().ok().and_then(|i| AIMS.get(i)) { aim.set(a.0) },
                    for (i, (a, name)) in AIMS.iter().enumerate() { option { key: "{i}", value: "{i}", selected: *a == chosen, "{name}" } }
                }
            }
            if matches!(chosen, Aim::Fastest | Aim::Together) {
                label { class: "field", span { "Distance, {units.long_name()}" } input { inputmode: "decimal", initial_value: "{way}", oninput: move |e| way.set(e.value()) } }
            }
            if chosen == Aim::Season {
                label { class: "field", span { "Season" }
                    select { onchange: move |e| if let Ok(n) = e.value().parse() { season.set(n) },
                        for (i, name) in SEASONS.iter().enumerate() { option { key: "{i}", value: "{i + 1}", selected: i as u32 + 1 == *season.read(), "{i + 1}. {name}" } }
                    }
                }
                p { class: "fine", "Each mission has to be run once, by anybody who takes part. The others can hear or read it afterwards." }
            }
            div { class: "field", span { "Sports. None chosen means every one." }
                div { class: "chips",
                    for s in mine {
                        button { key: "{s.key()}", class: "chip", "aria-pressed": "{sports.read().contains(&s)}", onclick: move |_| {
                            let mut all = sports.write();
                            if all.contains(&s) { all.retain(|x| *x != s) } else { all.push(s) }
                        }, "{s.name()}" }
                    }
                }
            }
            div { class: "field", span { "When" }
                div { class: "chips",
                    for (name, first, last) in spans(today()) {
                        button { key: "{name}", class: "chip", "aria-pressed": "{*from.read() == first.to_string() && *to.read() == last.to_string()}", onclick: move |_| {
                            from.set(first.to_string());
                            to.set(last.to_string());
                        }, "{name}" }
                    }
                }
            }
            div { class: "pair",
                label { class: "field", span { "First day" } input { r#type: "date", value: "{from}", oninput: move |e| from.set(e.value()) } }
                label { class: "field", span { "Last day" } input { r#type: "date", value: "{to}", oninput: move |e| to.set(e.value()) } }
            }
            label { class: "field", span { "More about it" } textarea { rows: "3", maxlength: "2000", initial_value: "{text}", oninput: move |e| text.set(e.value()) } }
            if club.is_none() {
                div { class: "field", span { "Who may take part" }
                    Segments { label: "Who may take part", options: vec!["Followers".into(), "Everybody".into()], chosen: usize::from(*seen.read() == Seen::All), onchange: move |i: usize| seen.set([Seen::Followers, Seen::All][i]) }
                }
            } else { p { class: "fine", "The people of the club may take part." } }
            if !wrong.read().is_empty() { p { class: "failure", role: "alert", "{wrong}" } }
            button { class: "button full", disabled: title.read().trim().is_empty(), onclick: save, "Start it" }
        }
    }
}

/// Sends of the week what is switched on. With nothing switched on, what was sent is taken back.
pub fn send_week(friends: Friends) {
    if !friends.kept.peek().token.is_some() {
        return;
    }
    let app = friends.app;
    let shown = friends.kept.peek().week;
    let monday = week_of(today());
    let begin = midnight(monday);
    let (all, days) = (app.activities.peek().clone(), (0..7).map(|d| monday + Days::new(d)).filter(|d| *d <= today()));
    let mine: Vec<_> = all.into_iter().filter(|a| a.start_ms >= begin).collect();
    let steps: Vec<f64> = days.filter_map(|d| app.day(d).get(Kind::Steps).map(|v| v.value)).collect();
    let effort = try_consume_context::<Training>().map(|t| {
        t.all
            .peek()
            .iter()
            .filter(|i| mine.iter().any(|a| a.id == i.id))
            .filter_map(|i| i.effort.as_ref())
            .map(|e| e.score)
            .sum::<f64>()
    });
    let week = Week {
        steps: (shown.steps && !steps.is_empty()).then(|| steps.iter().sum::<f64>().round() as u32),
        meters: shown.meters.then(|| mine.iter().map(|a| a.summary.meters).sum::<f64>().round()),
        effort: effort.filter(|_| shown.effort).map(f64::round),
    };
    friends.send(SetWeek { monday: monday.to_string(), week }, "");
}

#[component]
pub fn WeekPage() -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let units = app.profile.read().units;
    let mut back = use_signal(|| 0u64);
    let mut part = use_signal(|| 0usize);
    use_hook(move || {
        if friends.kept.peek().week.any() {
            send_week(friends);
        }
    });
    let monday = week_of(today()) - Days::new(*back.read() * 7);
    let got = use_ask(move || Weeks { monday: (week_of(today()) - Days::new(*back.read() * 7)).to_string() });
    let list = match view(got) {
        Err(wait) => wait,
        Ok(all) => {
            let which = *part.read();
            let mut rows: Vec<(Person, f64)> = all
                .into_iter()
                .filter_map(|w| {
                    Some((
                        w.person,
                        match which {
                            0 => w.week.steps.map(f64::from),
                            1 => w.week.meters,
                            _ => w.week.effort,
                        }?,
                    ))
                })
                .collect();
            rows.sort_by(|a, b| b.1.total_cmp(&a.1));
            let mut places: Vec<(Place, String)> = Vec::new();
            for (i, (person, value)) in rows.into_iter().enumerate() {
                let rank = places.last().filter(|p| p.0.value == value).map_or(i as u32 + 1, |p| p.0.rank);
                let text = if which == 1 { units.distance_named(value) } else { count(value as i64) };
                places.push((Place { rank, person, value, ..Place::default() }, text));
            }
            rsx! { Board { places } }
        }
    };
    rsx! {
        Head { title: if *back.read() == 0 { "This week" } else { "Week from {monday.said(\"%-d %B\")}" },
            button { class: "icon-button", "aria-label": "The week before", disabled: *back.read() > 50, onclick: move |_| back += 1, Glyph { icon: Icon::Back } }
            button { class: "icon-button", "aria-label": "The week after", disabled: *back.read() == 0, onclick: move |_| back -= 1, Glyph { icon: Icon::Next } }
        }
        Segments { label: "What counts", options: ["Steps", "Distance", "Effort"].map(String::from).to_vec(), chosen: *part.read(), onchange: move |i| part.set(i) }
        {list}
        if !friends.kept.read().week.any() {
            section { class: "card form",
                p { "You see those who show you their week. Yours is not sent." }
                button { class: "button second", onclick: move |_| open(app, Page::Account), "Choose what others see" }
            }
        }
    }
}

/// Report something to the owner of the server, from a button.
#[component]
pub fn TellButton(about: About, target: String) -> Element {
    let mut on = use_signal(|| false);
    rsx! {
        button { class: "text-button", onclick: move |_| on.set(true), "Report" }
        if *on.read() { Tell { about, target, onclose: move |()| on.set(false) } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usual_lengths() {
        let day = |m, d| NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        // A Wednesday, a Sunday that ends a month, and the last day of the year.
        let [weekend, week, month, ..] = spans(day(7, 15));
        assert_eq!((weekend.1, weekend.2), (day(7, 17), day(7, 19)));
        assert_eq!((week.1, week.2), (day(7, 13), day(7, 19)));
        assert_eq!((month.1, month.2), (day(7, 1), day(7, 31)));
        let [weekend, ..] = spans(day(5, 31));
        assert_eq!((weekend.1, weekend.2), (day(5, 31), day(5, 31)));
        let next = spans(day(12, 31))[3];
        assert_eq!((next.1.to_string(), next.2.to_string()), ("2027-01-01".into(), "2027-01-31".into()));
    }
}
