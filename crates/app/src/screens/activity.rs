// SPDX-License-Identifier: Apache-2.0
use crate::{
    model::{local, today, App, Screen},
    screens::{
        certificate,
        edit::manual::seconds,
        maps::TraceCard,
        photos, private, tags,
        training::{parts::Why, session::goal_text, Training},
    },
    system,
    ui::{
        charts::{reach, Line, Scale},
        counted,
        icons::{Glyph, Icon},
        parts::{Empty, Head, Segments, Sheet, Stat, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    edit::{ends, BY_STEPS},
    splits::{splits, Split},
    sport::Rate,
    units::{clock, count, Units},
    workout::{Goal, Station, Step, Workout},
    Activity, Lap, Point, Sport,
};
use paceborne_diary::gear::{Gear, Sort};
use paceborne_files::give::{file_name, Format};
use paceborne_story::{base::item_name, director::Outcome};
use paceborne_tracker::link::now_ms;
use paceborne_train::{
    best::{climbs, fastest, Climb, RIDES, RUNS},
    insight::{self, official, NO_RECORDS, OFFICIAL},
    race::{self, rough},
    race_view,
    race_view::RaceView,
    repeats::repeats,
};

/// A mean for each of about 120 parts of the time.
pub fn thin(points: &[Point], value: impl Fn(&Point) -> Option<f64>) -> Vec<Option<f64>> {
    let last = points.last().map_or(0, |p| p.t);
    if points.len() < 2 || last == 0 {
        return Vec::new();
    }
    let size = (points.len() - 1).min(120);
    let (mut sums, mut held, mut before) = (vec![(0.0, 0u32); size + 1], vec![None; size + 1], None);
    let place = |t: u32| (f64::from(t) / f64::from(last) * size as f64).round() as usize;
    for p in points {
        let known = value(p).filter(|_| p.moving);
        if let Some(v) = known {
            sums[place(p.t)].0 += v;
            sums[place(p.t)].1 += 1;
            // Points that lie far apart still make one line.
            if let Some(t) = before.filter(|t| p.t - t <= 60_000) {
                held[place(t)..place(p.t)].fill(Some(v));
            }
        }
        before = known.map(|_| p.t);
    }
    sums.into_iter().zip(held).map(|((sum, n), held)| if n > 0 { Some(sum / f64::from(n)) } else { held }).collect()
}

/// Metres from one step to the next: from the counted steps, or else from the cadence.
fn step_length(a: &Activity) -> Option<f64> {
    let s = &a.summary;
    let counted = s.steps.filter(|n| *n >= 100).map(f64::from);
    let steps = counted.or_else(|| s.avg_cadence.map(|c| c * s.moving_s / 60.0).filter(|n| *n >= 100.0))?;
    let length = s.meters / steps;
    (a.sport.has_steps() && a.sport.is_outdoor() && (0.3..3.0).contains(&length)).then_some(length)
}

fn lengths(meters: f64, pool: f64) -> String {
    counted((meters / pool).round() as usize, "length", "lengths")
}

#[component]
pub fn ActivityPage(id: String) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let key = id.clone();
    let points = use_memo(move || app.store().borrow().points(&key).unwrap_or_default());
    let key = id.clone();
    let found = use_memo(move || {
        let a = app.activity(&key).filter(|a| !a.race && !a.laps.iter().any(own_lap))?;
        repeats(a.sport, &points.read())
    });
    let quick = use_memo(move || fastest(&points.read(), app.profile.read().units.long()));
    let key = id.clone();
    let photos = use_signal(move || app.store().borrow().photos(&key).unwrap_or_default());
    let mut menu = use_signal(|| false);
    let at = use_signal(|| None::<usize>);
    let Some(a) = app.activity(&id) else {
        return rsx! {
            Head { title: "Activity" }
            Empty { icon: Icon::Info, title: "This activity is gone", text: "It was deleted, or it belongs to another device." }
        };
    };
    let track = points;
    let points = points.read();
    let s = a.summary.clone();
    let has_route = points.iter().filter(|p| p.pos.is_some()).nth(1).is_some();
    let hills = if a.sport.is_outdoor() { climbs(&points) } else { Vec::new() };
    let has_rate = a.sport.rate() != Rate::None && s.meters > 10.0;
    let parts = if has_rate { splits(&points, units.long()) } else { Vec::new() };
    // A pace has whole seconds, as the record of the same distance.
    let whole = |seconds: f64| if a.sport.rate() == Rate::Speed { seconds } else { seconds.floor().max(1.0) };
    let best = quick.read().map_or(0.0, |q| q.meters / whole(q.seconds));
    let best = parts.iter().filter(|p| p.meters > units.long() * 0.98).filter_map(|p| p.speed()).fold(best, f64::max);
    let when = local(a.start_ms, a.offset_min).format("%a, %-d %B %Y, %H:%M").to_string();
    let mut outcomes: Vec<Outcome> =
        a.extra.get("mission").and_then(|m| serde_json::from_value(m.clone()).ok()).into_iter().collect();
    if let Some(more) = a.extra.get("more_missions") {
        outcomes.extend(serde_json::from_value::<Vec<Outcome>>(more.clone()).unwrap_or_default());
    }
    let pace = thin(&points, |p| p.speed.map(f64::from).filter(|v| *v > 0.3));
    let heart = thin(&points, |p| p.heart.map(f64::from));
    let height = thin(&points, |p| p.alt.map(f64::from));
    let cadence = thin(&points, |p| p.cadence.map(f64::from).filter(|c| *c > 0.0));
    let power = thin(&points, |p| p.power.map(f64::from));
    let sport = a.sport;
    let has = |v: &Vec<Option<f64>>| v.iter().flatten().count() > 3;
    let waits = a.extra.contains_key("route_waiting");
    let race = (a.race && has_rate)
        .then(|| race_view::view(a.sport, &points, units.long(), official(&a).map(|o| o.0)))
        .flatten();
    let raced = race.is_some();
    rsx! {
        Head { title: a.title(), sub: when,
            button { class: "icon-button", "aria-label": "Edit, share or delete", onclick: move |_| menu.set(true), Glyph { icon: Icon::Edit, size: 22 } }
        }
        if has_route { TraceCard { id: id.clone(), points: track, pins: photos::pins(&photos.read(), &points, a.start_ms) } }
        div { class: "columns",
            div {
                section { class: "card",
                    if s.meters > 10.0 {
                        p { class: "big", "{units.distance(s.meters)}" small { " {units.long_name()}" } }
                    } else {
                        p { class: "big", "{clock(s.moving_s)}" }
                    }
                    dl { class: "stats",
                        if s.meters > 10.0 { Stat { name: "Moving time", value: clock(s.moving_s) } }
                        if has_rate {
                            Stat { name: if a.sport.rate() == Rate::Speed { "Average speed" } else { "Average pace" }, value: units.rate(a.sport, s.avg_speed), unit: units.rate_name(a.sport) }
                        }
                        if best > 0.0 && parts.len() > 1 {
                            Stat { name: if units == Units::Metric { "Best kilometre" } else { "Best mile" }, value: units.rate(a.sport, Some(best)), unit: units.rate_name(a.sport) }
                        }
                        if let Some((_, seconds)) = official(&a) { Stat { name: "Official time", value: clock(seconds) } }
                        if s.elapsed_s - s.moving_s > 30.0 { Stat { name: "Elapsed", value: clock(s.elapsed_s) } }
                        if let Some(h) = s.avg_heart { Stat { name: "Heart rate", value: "{h.round()}", unit: "bpm" } }
                        if let Some(h) = s.max_heart { Stat { name: "Highest", value: "{h.round()}", unit: "bpm" } }
                        if let Some(up) = s.ascent.filter(|u| *u >= 1.0) { Stat { name: "Climbed", value: units.height(up) } }
                        if let Some(c) = s.avg_cadence { Stat { name: "Cadence", value: "{c.round()}", unit: "/min" } }
                        if let Some(l) = step_length(&a) { Stat { name: "Step length", value: units.step(l) } }
                        if let Some(n) = s.steps { Stat { name: "Steps", value: count(i64::from(n)) } }
                        if let Some(k) = s.kcal { Stat { name: "Energy, estimate", value: count(k.round() as i64), unit: "kcal" } }
                    }
                    tags::Tags { activity: a.clone() }
                    if certificate::earned(app, &a) {
                        button { class: "button second", onclick: { let id = a.id.clone(); move |_| app.open(Screen::Certificate(id.clone())) }, Glyph { icon: Icon::Medal, size: 20 } "Certificate" }
                    }
                    if !a.note.is_empty() { p { class: "prose", "{a.note}" } }
                    if a.source == paceborne_diary::SOURCE {
                        p { class: "fine", "Added by hand" }
                    } else if a.source != "paceborne" && a.source != "sample" {
                        p { class: "fine", "From {system::origin_name(&a.origin)}" }
                    }
                    if a.extra.contains_key("pace_by_hand") {
                        p { class: "fine", "The distance comes from the speed that you set by hand." }
                    }
                    if a.extra.contains_key(BY_STEPS) {
                        p { class: "fine", "The distance is an estimate from your steps, so it sets no records." }
                        button { class: "text-button flush", onclick: { let id = a.id.clone(); move |_| app.open(Screen::Change(id.clone())) }, if a.sport.is_outdoor() { "Type in the distance" } else { "Type in what the machine showed" } }
                    }
                    if let Some(m) = a.extra.get("pool_m").and_then(|m| m.as_f64()).filter(|m| *m > 0.0) {
                        p { class: "fine", "{lengths(s.meters, m)} of {(m * 10.0).round() / 10.0} m, counted by hand." }
                    }
                    if waits {
                        p { class: "fine", "The route of this activity has not arrived yet. Android hands it over only while Paceborne is open." }
                    }
                }
                if app.fresh.read().as_ref() == Some(&a.id) { Quick { key: "{a.id}", activity: a.clone(), onmore: move |()| menu.set(true) } }
                if let Some(view) = race { Race { activity: a.clone(), view } }
                if app.fresh.read().as_ref() == Some(&a.id) || a.start_ms > now_ms() - 7 * 86_400_000 { WentOn { activity: a.clone(), points: track } }
                super::training::extra::InShort { id: a.id.clone(), points: track, found }
                for outcome in outcomes { StoryResult { key: "{outcome.mission}", outcome } }
                if a.sport.is_run() && local(a.start_ms, a.offset_min).date_naive() == today() { super::daily::gym::BesideRun { after: true } }
                photos::Photos { activity: a.clone(), photos }
                if let Some(first) = points.iter().find_map(|p| p.pos).filter(|_| a.sport.is_outdoor()) {
                    super::weather::WeatherCard { activity: a.clone(), first }
                }
                super::training::extra::Extra { id: a.id.clone() }
            }
            div {
                // Below the charts where there are two columns.
                div { class: "late",
                    if has_route && a.sport.is_outdoor() { super::segments::ActivitySegments { activity: a.clone() } }
                    if parts.len() > 1 && !raced { Splits { sport: a.sport, points: track, meters: s.meters } }
                }
                if a.laps.iter().any(own_lap) {
                    Laps { activity: a.clone(), units }
                } else {
                    super::training::repeats::RepeatsCard { sport: a.sport, found }
                }
                super::training::extra::PowerCard { sport: a.sport, points: track }
                if !hills.is_empty() { Climbs { hills, units } }
                if has_rate && has(&pace) {
                    Chart { title: if a.sport.rate() == Rate::Speed { "Speed" } else { "Pace" }, values: pace, scale: Scale::of(a.sport, units), tone: "lamp", low: format!("{} {}", units.rate(a.sport, s.avg_speed), units.rate_name(a.sport)), seconds: s.elapsed_s, at,
                        show: move |v| format!("{} {}", units.rate(sport, Some(v)), units.rate_name(sport)) }
                }
                if has(&heart) {
                    Chart { title: "Heart rate", covers: 20.0, scale: Scale::Times(1.0), values: heart, tone: "heart", low: s.avg_heart.map_or_else(String::new, |h| format!("{} bpm on average", h.round())), seconds: s.elapsed_s, at,
                        show: |v: f64| format!("{} bpm", v.round()) }
                }
                if has(&height) {
                    Chart { title: "Height", covers: 20.0, scale: Scale::Times(if units == Units::Metric { 1.0 } else { 1.0 / 0.3048 }), values: height, tone: "move", low: s.ascent.map_or_else(String::new, |u| format!("{} up", units.height(u))), seconds: s.elapsed_s, at,
                        show: move |v| units.height(v) }
                }
                if has(&cadence) {
                    Chart { title: "Cadence", covers: 20.0, scale: Scale::Times(1.0), values: cadence, tone: "water", low: s.avg_cadence.map_or_else(String::new, |c| format!("{} /min on average", c.round())), seconds: s.elapsed_s, at,
                        show: |v: f64| format!("{} /min", v.round()) }
                }
                if has(&power) {
                    Chart { title: "Power", covers: 40.0, scale: Scale::Times(1.0), values: power, tone: "lamp", low: s.avg_power.map_or_else(String::new, |w| format!("{} W on average", w.round())), seconds: s.elapsed_s, at,
                        show: |v: f64| format!("{} W", v.round()) }
                }
            }
        }
        if *menu.read() { Edit { activity: a, onclose: move |()| menu.set(false) } }
    }
}

/// The recording went on after the end, or began long before.
#[component]
fn WentOn(activity: Activity, points: Memo<Vec<Point>>) -> Element {
    let app = use_context::<App>();
    let length = points.read().last().map_or(0, |p| p.t / 1000);
    let of = activity.clone();
    let found = use_memo(move || ends(&of, &points.read()));
    let Some(e) = *found.read() else { return rsx! {} };
    let (before, after) = (e.from, length - e.to);
    // A short wait for the signal or a talk at the door is nothing to ask about.
    if before.max(after) < 300 && !e.driven {
        return rsx! {};
    }
    rsx! {
        section { class: "card",
            h2 { if e.driven { "Was this part a drive?" } else { "Cut off the standing still?" } }
            p { class: "muted",
                if before > 0 { "The first {clock(f64::from(before))} " } else { "The last {clock(f64::from(after))} " }
                if before > 0 && after > 0 { "and the last {clock(f64::from(after))} " }
                if e.driven { "do not look like a {activity.sport.name().to_lowercase()}." } else { "went by without getting anywhere." }
            }
            button { class: "button second", onclick: move |_| app.open(Screen::Change(activity.id.clone())), "Look at it" }
        }
    }
}

#[component]
fn Felt(felt: Option<u8>, onchange: EventHandler<u8>) -> Element {
    rsx! {
        div { class: "chips wrap",
            for (i, word) in ["Very easy", "Easy", "Moderate", "Hard", "All out"].iter().enumerate() {
                button { key: "{word}", class: "chip", style: "padding-left:1rem", "aria-pressed": "{felt == Some(i as u8 * 2 + 2)}",
                    onclick: move |_| onchange.call(i as u8 * 2 + 2), "{word}" }
            }
        }
    }
}

/// Asked once, right after the activity has come in. Everything is kept as soon as it is given.
#[component]
fn Quick(activity: Activity, onmore: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let mut fresh = app.fresh;
    let id = activity.id.clone();
    let keep = use_callback(move |change: Box<dyn FnOnce(&mut Activity)>| {
        if let Some(mut a) = app.activity(&id) {
            change(&mut a);
            app.save_activity(a);
        }
    });
    let things: Vec<Gear> = app.store().borrow().kept().unwrap_or_default();
    let things: Vec<Gear> = things.into_iter().filter(|g| g.sort != Sort::Part && !g.retired).collect();
    let used = activity.gear.clone();
    rsx! {
        section { class: "card",
            h2 { "How did it feel?" }
            Felt { felt: activity.felt, onchange: move |v| keep.call(Box::new(move |a| a.felt = Some(v))) }
            label { class: "field", span { "Name" }
                input { initial_value: "{activity.name}", placeholder: "{activity.title()}", maxlength: "80",
                    onchange: move |e| { let v = e.value().trim().to_string(); keep.call(Box::new(move |a| a.name = v)) } }
            }
            label { class: "field", span { "Note" }
                input { initial_value: "{activity.note}", maxlength: "2000",
                    onchange: move |e| { let v = e.value().trim().to_string(); keep.call(Box::new(move |a| a.note = v)) } }
            }
            if !things.is_empty() {
                label { class: "field", span { "Gear" }
                    select { onchange: move |e| { let v = Some(e.value()).filter(|v| !v.is_empty()); keep.call(Box::new(move |a| a.gear = v)) },
                        option { value: "", selected: used.is_none(), "None" }
                        for g in things { option { key: "{g.id}", value: "{g.id}", selected: used.as_deref().is_some_and(|n| g.is(n)), "{g.name}" } }
                    }
                }
            }
            div { class: "actions",
                button { class: "button small", onclick: move |_| fresh.set(None), "Done" }
                button { class: "button small second", onclick: move |_| onmore.call(()), "More" }
            }
        }
    }
}

/// One value over the time of the activity. A finger on any of the charts moves the mark on all.
#[component]
fn Chart(
    title: String,
    values: Vec<Option<f64>>,
    tone: String,
    low: String,
    #[props(default)] covers: f64,
    scale: Scale,
    seconds: f64,
    mut at: Signal<Option<usize>>,
    show: Callback<f64, String>,
) -> Element {
    let last = values.len().saturating_sub(1).max(1);
    let marked: Option<usize> = (*at.read()).map(|i| i.min(last));
    let words = marked.map(|i| {
        let value = values.get(i).copied().flatten().map_or_else(|| "\u{2013}".to_string(), |v| show.call(v));
        format!("{value} at {}", clock(seconds * i as f64 / last as f64))
    });
    let grid = reach(&values, covers).map_or_else(Vec::new, |(least, most)| scale.grid(least, most));
    rsx! {
        section { class: "card",
            div { class: "section-head", style: "margin:0", h2 { "{title}" } span { class: "muted", {words.clone().unwrap_or_else(|| low.clone())} } }
            div { class: "chart",
                div { class: "scrub",
                    for (place, _) in &grid { span { key: "{place}", style: "top:{place:.1}%" } }
                    Line { values, label: title.clone(), tone, covers }
                    if let Some(i) = marked { i { style: "left:{i as f64 / last as f64 * 100.0:.1}%" } }
                    input { r#type: "range", min: "0", max: "{last}", value: "{marked.unwrap_or(0)}", "aria-label": "{title} along the way", "aria-valuetext": words.unwrap_or(low),
                        oninput: move |e| at.set(e.value().parse().ok()) }
                }
                // The unit is in the head of the card already. The widest text makes the room.
                div { class: "chart-side", "aria-hidden": "true",
                    if let Some((_, widest)) = grid.iter().max_by_key(|g| g.1.len()) { b { "{widest}" } }
                    for (place, text) in &grid { span { key: "{place}", style: "top:{place:.1}%", "{text}" } }
                }
                div { class: "chart-names", span { "0:00" } span { "{clock(seconds / 2.0)}" } span { "{clock(seconds)}" } }
            }
        }
    }
}

/// Time for every kilometre or mile, and for every five or ten of them on long ways.
#[component]
fn Splits(sport: Sport, points: Memo<Vec<Point>>, meters: f64) -> Element {
    let units = use_context::<App>().profile.read().units;
    let long = meters / units.long();
    let mut every = use_signal(|| if long > 25.0 { 5.0 } else { 1.0 });
    let length = units.long() * every();
    let parts = splits(&points.read(), length);
    let whole = |p: &Split| p.meters > length * 0.98;
    let best = parts.iter().filter(|p| whole(p)).filter_map(Split::speed).fold(0.0, f64::max);
    let sizes: Vec<f64> = [1.0, 5.0, 10.0].into_iter().filter(|n| long >= n * 2.0).collect();
    let of = sizes.clone();
    rsx! {
        section { class: "card",
            h2 { "Splits" }
            if sizes.len() > 1 {
                Segments { label: "Length of a split", options: sizes.iter().map(|n| format!("{n} {}", units.long_name())).collect::<Vec<_>>(),
                    chosen: sizes.iter().position(|n| *n == every()).unwrap_or(0),
                    onchange: move |i: usize| every.set(of[i]) }
            }
            div {
                for (i, p) in parts.iter().enumerate() {
                    div { key: "{i}", class: if p.speed().is_some_and(|v| v == best) { "split best" } else { "split" },
                        span { if whole(p) { "{(i + 1) as f64 * every()}" } else { "{i as f64 * every() + p.meters / units.long():.1}" } }
                        span { class: "meter", i { style: "width:{(p.speed().unwrap_or(0.0) / best.max(0.1) * 100.0).min(100.0):.0}%" } }
                        b { "{units.rate(sport, p.speed())}" }
                        span { if let Some(h) = p.heart { "{h.round()} bpm" } }
                    }
                }
            }
        }
    }
}

#[component]
fn StoryResult(outcome: Outcome) -> Element {
    let app = use_context::<App>();
    let Some(mission) = super::builder::find(app, &outcome.mission) else { return rsx! {} };
    let id = mission.id.clone();
    rsx! {
        section { class: "card",
            div { class: "section-head", style: "margin:0",
                h2 { "{mission.title}" }
                span { class: "muted", if outcome.finished { "Finished" } else { "To be continued" } }
            }
            dl { class: "stats",
                if outcome.escaped + outcome.caught > 0 {
                    Stat { name: "Chases", value: "{outcome.escaped} of {outcome.escaped + outcome.caught}", unit: "escaped" }
                }
                Stat { name: "Brought home", value: "{outcome.items.values().sum::<u32>()}", unit: if outcome.items.values().sum::<u32>() == 1 { "thing" } else { "things" } }
            }
            if !outcome.items.is_empty() {
                div { class: "items",
                    for (item, n) in &outcome.items { span { key: "{item}", class: "item", "{n} \u{d7} {item_name(item)}" } }
                }
            }
            div { class: "actions",
                if !outcome.items.is_empty() {
                    button { class: "button small second", onclick: move |_| app.open(Screen::Base), "Use them at Harrow Light" }
                }
                button { class: "button small second", onclick: move |_| app.open(Screen::Mission(id.clone())), "Read the mission" }
            }
        }
    }
}

/// The time in a list of results. Two numbers are minutes and seconds, or hours and minutes where
/// nobody is that fast.
fn race_time(text: &str, meters: f64) -> Option<f64> {
    let short = (text.matches(':').count() == 1).then(|| seconds(&format!("0:{}", text.trim()))).flatten();
    short.filter(|s| meters / s < 20.0).or_else(|| seconds(text))
}

#[component]
fn Edit(activity: Activity, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let mut name = use_signal(|| activity.name.clone());
    let mut note = use_signal(|| activity.note.clone());
    let mut felt = use_signal(|| activity.felt);
    let (saved, removed, shared) = (activity.clone(), activity.id.clone(), activity.clone());
    let mut gear = use_signal(|| activity.gear.clone());
    let words_on_it = use_signal(|| tags::of(&activity));
    let mut no_records = use_signal(|| activity.extra.contains_key(NO_RECORDS));
    let hidden = use_hook(|| private::is_hidden(app, &activity.id));
    let leave_out = use_signal(|| true);
    let before = official(&activity);
    let mut race_m = use_signal(|| before.map_or(0.0, |o| o.0));
    let mut race_s = use_signal(|| before.map_or_else(String::new, |o| clock(o.1)));
    let is_race = words_on_it.read().iter().any(|t| t == tags::RACE);
    let races: &[(f64, &str)] = if activity.sport.is_ride() { RIDES } else { RUNS };
    let things: Vec<Gear> = app.store().borrow().kept().unwrap_or_default();
    let changed = !paceborne_core::edit::made_from(&activity).is_empty();
    let (drawn, filmed, cut, undone, post) =
        (activity.id.clone(), activity.id.clone(), activity.id.clone(), activity.id.clone(), activity.id.clone());
    let friends = use_context::<super::friends::Friends>();
    rsx! {
        Sheet { title: "This activity", onclose,
            label { class: "field", span { "Name" }
                input { initial_value: "{name}", placeholder: "{activity.title()}", maxlength: "80", oninput: move |e| name.set(e.value()) }
            }
            label { class: "field", span { "Note" }
                textarea { rows: "3", initial_value: "{note}", maxlength: "2000", oninput: move |e| note.set(e.value()) }
            }
            div { class: "field", span { "How did it feel?" }
                Felt { felt: *felt.read(), onchange: move |v| felt.set(Some(v)) }
            }
            if !things.is_empty() {
                label { class: "field", span { "Gear" }
                    select { onchange: move |e| gear.set(Some(e.value()).filter(|v| !v.is_empty())),
                        option { value: "", selected: gear.read().is_none(), "None" }
                        for g in things.iter().filter(|g| g.sort != Sort::Part).filter(|g| !g.retired || gear.read().as_deref().is_some_and(|n| g.is(n))) {
                            option { key: "{g.id}", value: "{g.id}", selected: gear.read().as_deref().is_some_and(|n| g.is(n)), "{g.name}" }
                        }
                    }
                }
            }
            tags::TagInput { tags: words_on_it }
            if is_race {
                div { class: "pair",
                    label { class: "field", span { "Official distance" }
                        select { onchange: move |e| race_m.set(e.value().parse().unwrap_or(0.0)),
                            option { value: "0", selected: *race_m.read() == 0.0, "Not given" }
                            for (m, name) in races.iter().filter(|r| r.0 >= 1000.0) {
                                option { key: "{name}", value: "{m}", selected: *race_m.read() == *m, "{name}" }
                            }
                        }
                    }
                    label { class: "field", span { "Official time" }
                        input { inputmode: "numeric", placeholder: "42:10 or 1:45:30", initial_value: "{race_s}", oninput: move |e| race_s.set(e.value()) }
                        if *race_m.read() == 0.0 && !race_s.read().is_empty() {
                            small { "Choose the distance too." }
                        } else if let Some(s) = race_time(&race_s.read(), *race_m.read()) {
                            small { "{clock(s)}" }
                        }
                    }
                }
            }
            Switch {
                title: "Leave out of the records",
                text: "For a wrong distance or a ride in a car. The totals keep it.",
                on: *no_records.read(),
                onchange: move |on| no_records.set(on),
            }
            button { class: "button full", onclick: move |_| {
                let mut new = Activity { name: name.read().trim().into(), note: note.read().trim().into(), felt: *felt.read(), gear: gear.read().clone(), ..saved.clone() };
                tags::set(&mut new, &words_on_it.read());
                if *no_records.read() {
                    new.extra.insert(NO_RECORDS.into(), true.into());
                } else {
                    new.extra.remove(NO_RECORDS);
                }
                match race_time(&race_s.read(), *race_m.read()).filter(|_| new.race && *race_m.read() > 0.0) {
                    Some(s) => drop(new.extra.insert(OFFICIAL.into(), serde_json::json!([*race_m.read(), s]))),
                    None => drop(new.extra.remove(OFFICIAL)),
                }
                app.save_activity(new);
                onclose.call(());
            }, "Save" }
            private::LeaveOut { hidden, on: leave_out }
            div { class: "actions",
                if friends.is_in() {
                    button { class: "button second", onclick: move |_| { onclose.call(()); app.open(Screen::Friends(super::friends::Page::Share(post.clone()))); }, Glyph { icon: Icon::People, size: 20 } "Share with friends" }
                }
                button { class: "button second", onclick: move |_| { onclose.call(()); app.open(Screen::Picture(drawn.clone())); }, Glyph { icon: Icon::Share, size: 20 } "Make a picture" }
                button { class: "button second", onclick: move |_| { onclose.call(()); app.open(Screen::Film(filmed.clone())); }, Glyph { icon: Icon::Go, size: 20 } "Values on a video" }
                button { class: "button second", onclick: move |_| { onclose.call(()); app.open(Screen::Change(cut.clone())); }, Glyph { icon: Icon::Edit, size: 20 } "Crop, divide, join or correct" }
                if changed {
                    button { class: "button second", onclick: move |_| { onclose.call(()); app.undo(&undone); }, "Bring back the original" }
                }
                div { class: "field", span { if system::IS_PHONE { "Send as a file" } else { "Save as a file" } }
                    div { class: "chips wrap",
                        for format in Format::ALL {
                            {
                                let shared = shared.clone();
                                rsx! { button { key: "{format.key()}", class: "chip", style: "padding-left:1rem", onclick: move |_| { share(app, &shared, format, *leave_out.read()); onclose.call(()); }, {format.key().to_uppercase()} } }
                            }
                        }
                    }
                }
                button { class: "button bad", onclick: move |_| { app.delete_activity(&removed); onclose.call(()); app.back(); }, Glyph { icon: Icon::Trash, size: 20 } "Delete" }
            }
        }
    }
}

fn share(app: App, activity: &Activity, format: Format, private: bool) {
    let points = app.store().borrow().points(&activity.id).unwrap_or_default();
    if format == Format::Gpx && !points.iter().any(|p| p.pos.is_some()) {
        return app.warn("This activity has no route, and GPX is only for routes. Take FIT or TCX.");
    }
    let Some(zones) = private::to_leave_out(app, private) else { return };
    let Some((activity, points)) = private::shown(activity, &points, &zones) else {
        return app.warn("All of this activity lies in your private places.");
    };
    let name = file_name(&activity, format);
    let written = format
        .write(&paceborne_formats::Recording { activity, points })
        .is_ok_and(|data| std::fs::write(system::share_dir().join(&name), data).is_ok());
    if !written {
        return app.warn("The file could not be written. Is the storage full?");
    }
    let what = if system::IS_PHONE { "share" } else { "save" };
    system::ask(serde_json::json!({ "do": what, "name": name, "type": format.media() }));
}

/// The steps of a workout for the laps that were made by them.
fn steps(a: &Activity) -> Vec<Option<Step>> {
    let workout = a.extra.get("workout").and_then(|w| serde_json::from_value::<Workout>(w.clone()).ok());
    let steps = workout.map(|w| w.steps()).unwrap_or_default();
    let mut left = steps.iter();
    // A step can be missing among the laps, but the order stays.
    a.laps
        .iter()
        .map(|l| {
            let mut ahead = left.clone();
            let step = ahead.find(|s| !l.label.is_empty() && s.label() == l.label)?.step.clone();
            left = ahead;
            Some(step)
        })
        .collect()
}

/// The load of a station, and the pace of a run over a known distance.
fn station_text(s: &Station, seconds: f64, units: Units, weights: Units) -> String {
    let load = s.load(weights);
    match s.meters {
        // Pressed too early when it would be faster than anybody runs.
        Some(m) if s.is_run() && f64::from(m) < seconds * 9.0 => {
            let pace = units.rate(Sport::Run, Some(f64::from(m) / seconds));
            format!("{load}, {pace} {}", units.rate_name(Sport::Run))
        }
        _ => load,
    }
}

/// Taken by hand or a step of a workout, and not by distance or time.
fn own_lap(lap: &Lap) -> bool {
    lap.by_hand || !lap.label.is_empty()
}

/// Laps taken by hand and the steps of a workout, these with what was asked.
#[component]
fn Laps(activity: Activity, units: Units) -> Element {
    let (laps, sport) = (&activity.laps, activity.sport);
    let weights = use_context::<App>().profile.read().scales(false).weight;
    let steps = steps(&activity);
    let station = |i: usize| steps.get(i)?.as_ref()?.station.as_ref();
    let at_stations = (0..laps.len()).any(|i| station(i).is_some());
    let rated = sport.rate() != Rate::None && !at_stations;
    let hearts = laps.iter().any(|l| l.avg_heart.is_some());
    let watts = laps.iter().any(|l| l.avg_power.is_some());
    let speed = |l: &Lap| (l.moving_s > 1.0 && l.meters > 5.0).then_some(l.meters / l.moving_s);
    let fastest = laps.iter().filter_map(speed).fold(0.1, f64::max);
    let goals: Vec<Option<Goal>> = steps.iter().map(|s| s.as_ref()?.goal).collect();
    // In a race the clock does not stop for somebody who stands still.
    let whole = |l: &Lap| f64::from(l.to.saturating_sub(l.from)) / 1000.0;
    let part = |runs: bool| -> f64 {
        laps.iter()
            .enumerate()
            .filter(|(i, _)| station(*i).is_some_and(|s| s.is_run() == runs))
            .map(|(_, l)| whole(l))
            .sum()
    };
    let asked = goals.iter().any(Option::is_some);
    let verdict = |l: &Lap, goal: Goal| {
        let side = goal.side(speed(l), l.avg_heart.map(|h| h.round() as u8), l.avg_power.map(|p| p.round() as u16));
        match (side, goal) {
            (None, _) => "not measured",
            (Some(0), _) => "met",
            (Some(1..), Goal::Speed(..)) => "faster",
            (Some(_), Goal::Speed(..)) => "slower",
            (Some(1..), _) => "above",
            (Some(_), _) => "below",
        }
    };
    let none = || "\u{2013}".to_string();
    rsx! {
        section { class: "card",
            h2 { if at_stations { "Stations" } else { "Laps" } }
            if at_stations {
                dl { class: "stats",
                    if part(true) > 0.0 { Stat { name: "Runs", value: clock(part(true)) } }
                    Stat { name: "Stations", value: clock(part(false)) }
                }
            }
            div { style: "overflow-x:auto",
                table { class: "plain",
                    thead { tr {
                        th { scope: "col", if at_stations { "Exercise" } else { "Lap" } }
                        th { scope: "col", "Time" }
                        if rated { th { scope: "col", "{units.long_name()}" } th { scope: "col", "{units.rate_name(sport)}" } }
                        if hearts { th { scope: "col", "bpm" } }
                        if watts { th { scope: "col", "W" } }
                    } }
                    tbody {
                        for (i, l) in laps.iter().enumerate() {
                            tr { key: "{i}",
                                th { scope: "row",
                                    if l.label.is_empty() { "{i + 1}" } else { "{l.label}" }
                                    if let Some(v) = speed(l).filter(|_| rated) {
                                        span { class: "meter lap", i { style: "width:{(v / fastest * 100.0):.0}%" } }
                                    }
                                    if let Some(s) = station(i) { small { "{station_text(s, whole(l), units, weights)}" } }
                                    if let Some(goal) = goals.get(i).copied().flatten() {
                                        small { "{goal_text(goal, sport, units)}: {verdict(l, goal)}" }
                                    }
                                }
                                td { {clock(if at_stations { whole(l) } else { l.moving_s })} }
                                if rated {
                                    td { "{units.distance(l.meters)}" }
                                    td { "{units.rate(sport, speed(l))}" }
                                }
                                if hearts { td { {l.avg_heart.map_or_else(none, |h| format!("{h:.0}"))} } }
                                if watts { td { {l.avg_power.map_or_else(none, |p| format!("{p:.0}"))} } }
                            }
                        }
                    }
                }
            }
            if asked { p { class: "fine", "Below a part stands what the workout asked for, against the average of the lap." } }
        }
    }
}

/// The own view of a race: the result, both halves, and every split against the mean.
#[component]
fn Race(activity: Activity, view: RaceView) -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let units = app.profile.read().units;
    let sport = activity.sport;
    let entered = official(&activity).map(|o| o.1);
    let seconds = entered.unwrap_or(view.seconds);
    let mean = view.meters / view.seconds;
    let off = |v: f64| v / mean - 1.0;
    let whole = |s: &&race_view::Split| s.meters > units.long() * 0.98;
    // A bar of full length is 4 % off the mean, or more when a split was.
    let most = view.splits.iter().filter(whole).map(|s| off(s.speed()).abs()).fold(0.04, f64::max);
    let day = local(activity.start_ms, activity.offset_min).date_naive();
    let before = race::predict(
        &insight::shown(&training.all.read()).into_iter().filter(|s| s.day < day).collect::<Vec<_>>(),
        view.meters,
        day,
    )
    .filter(|_| sport.is_run());
    let gap = view.second_half - view.first_half;
    rsx! {
        section { class: "card",
            h2 { "The race" }
            dl { class: "stats",
                Stat { name: units.distance_named(view.meters), value: clock(seconds) }
                Stat { name: if sport.rate() == Rate::Speed { "Average speed" } else { "Average pace" }, value: units.rate(sport, Some(view.meters / seconds)), unit: units.rate_name(sport) }
                Stat { name: "First half", value: clock(view.first_half) }
                Stat { name: "Second half", value: clock(view.second_half) }
            }
            p {
                if gap.abs() < view.seconds * 0.005 { "Both halves were even." }
                else if gap < 0.0 { "The second half was {clock(-gap)} faster than the first." }
                else { "The second half was {clock(gap)} slower than the first." }
                if let Some(p) = before {
                    " Before the race, your runs promised about {rough(p.likely)}, between {rough(p.fast)} and {rough(p.slow)}."
                }
            }
            div { class: "race-splits",
                div { class: "race-split head",
                    span { "{units.long_name()}" }
                    span { "Slower, faster" }
                    span { "{units.rate_name(sport)}" }
                    span { "Finish at" }
                }
                for (i, s) in view.splits.iter().enumerate() {
                    {
                        let by = off(s.speed());
                        let width = (by.abs() / most * 50.0).min(50.0);
                        let side = if by < 0.0 { "right" } else { "left" };
                        rsx! {
                            div { key: "{i}", class: if by < 0.0 { "race-split slower" } else { "race-split" },
                                span { if whole(&s) { "{i + 1}" } else { "{units.distance(s.meters)}" } }
                                span { class: "against", i { style: "width:{width:.1}%;{side}:50%" } }
                                b { "{units.rate(sport, Some(s.speed()))}" }
                                span { "{clock(s.promised)}" }
                            }
                        }
                    }
                }
            }
            p { class: "fine", "The bars show each split against the average of the race. Finish at: the time for the whole race at the average pace up to there. Standing still counts."
                if (view.measured / view.meters - 1.0).abs() > 0.002 { " The recording measured {units.distance(view.measured)} {units.long_name()}; the splits are fitted to the course." }
            }
        }
    }
}

#[component]
fn Climbs(hills: Vec<Climb>, units: Units) -> Element {
    rsx! {
        section { class: "card",
            h2 { "Climbs" }
            div { style: "overflow-x:auto",
                table { class: "plain",
                    thead { tr {
                        th { scope: "col", "At {units.long_name()}" }
                        th { scope: "col", "Up" }
                        th { scope: "col", "Slope" }
                        th { scope: "col", "Per hour" }
                    } }
                    tbody {
                        for (i, c) in hills.iter().enumerate() {
                            tr { key: "{i}",
                                th { scope: "row", "{units.distance(c.from_m)}" small { "{units.distance(c.length())} {units.long_name()} long, level {c.level()}" } }
                                td { "{units.height(c.height)}" }
                                td { "{c.slope() * 100.0:.1} %" }
                                td { "{units.height(c.per_hour())}" }
                            }
                        }
                    }
                }
            }
            Why { topic: "climbs" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::{workout::Length, Sport};

    #[test]
    fn times_of_races() {
        assert_eq!(race_time("9:50", 3218.0), Some(590.0));
        assert_eq!(race_time("42:10", 10_000.0), Some(2530.0));
        assert_eq!(race_time("1:45", 21_097.5), Some(6300.0));
        assert_eq!(race_time("75:30", 15_000.0), Some(4530.0));
        assert_eq!(race_time("3:10:49", 42_195.0), Some(11_449.0));
        assert_eq!(race_time("", 5000.0), None);
    }

    #[test]
    fn laps_find_their_goals() {
        let mut workout = Workout::intervals("2 × 1 min", 60.0, 2, Length::Seconds(60.0), Length::Seconds(60.0), 60.0);
        for part in &mut workout.parts {
            if let paceborne_core::workout::Part::Repeat { steps, .. } = part {
                steps[0].goal = Some(Goal::Speed(3.0, 4.0));
            }
        }
        let lap = |label: &str| Lap { label: label.into(), ..Lap::default() };
        let mut a = Activity {
            laps: vec![lap("Warm up"), lap("Work 1 of 2"), lap("Work 2 of 2"), lap("")],
            ..Activity::default()
        };
        a.extra.insert("workout".into(), serde_json::to_value(&workout).unwrap());
        assert_eq!(
            steps(&a).iter().map(|s| s.as_ref().is_some_and(|s| s.goal.is_some())).collect::<Vec<_>>(),
            [false, true, true, false]
        );
    }

    #[test]
    fn steps_have_a_length_outdoors_only() {
        let mut a = Activity { sport: Sport::Run, ..Activity::default() };
        a.summary.meters = 5000.0;
        a.summary.moving_s = 1800.0;
        assert_eq!(step_length(&a), None);
        a.summary.avg_cadence = Some(160.0);
        assert!((step_length(&a).unwrap() - 1.04).abs() < 0.01);
        a.summary.steps = Some(4000);
        assert_eq!(step_length(&a), Some(1.25));
        a.sport = Sport::Treadmill;
        assert_eq!(step_length(&a), None);
    }
}
