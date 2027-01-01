// SPDX-License-Identifier: Apache-2.0
use crate::{
    model::{day_name, local, midnight, App},
    ui::{
        icons::Icon,
        parts::{Empty, Head, Row, Segments, Sheet, Stat, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::{units::duration, Sport};
use paceborne_diary::gear::{unknown, Gear, Sort};
use paceborne_words::{rsx, say};

fn icon(sort: Sort) -> Icon {
    match sort {
        Sort::Shoes => Icon::Run,
        Sort::Bike => Icon::Ride,
        Sort::Part => Icon::Settings,
        Sort::Other => Icon::Gym,
    }
}

/// The sports that a sort of gear is offered for.
fn sports(sort: Sort) -> Vec<Sport> {
    let fits = |s: &Sport| match sort {
        Sort::Shoes => s.is_run() || s.is_walk(),
        Sort::Bike => s.is_ride(),
        Sort::Part => false,
        Sort::Other => true,
    };
    Sport::ALL.iter().copied().filter(fits).collect()
}

/// What the list says below the name.
fn state(gear: &Gear, all: &[Gear], app: App) -> (String, bool) {
    let units = app.profile.read().units;
    let used = gear.worn(&app.activities.read(), all);
    let (text, worn) = match (gear.retired, used, gear.limit_m) {
        (true, ..) => ("No longer in use".into(), false),
        (_, Some(u), Some(limit)) if u >= 1.0 => {
            (say!("Past the {} you set. Time for a new one?", units.distance_named(limit)), true)
        }
        (_, Some(u), Some(limit)) => {
            (say!("{:.0}\u{a0}% of {}", (u * 100.0).floor(), units.distance_named(limit)), u >= 0.9)
        }
        _ => ("No reminder set".into(), false),
    };
    let bike = gear.on.as_ref().filter(|_| gear.sort == Sort::Part).and_then(|id| all.iter().find(|g| g.id == *id));
    (bike.map_or(text.clone(), |b| say!("On {} \u{b7} {text}", b.name)), worn)
}

/// Gear that has reached its limit, for the main screens.
pub fn worn_out(app: App) -> Vec<Gear> {
    let all: Vec<Gear> = app.store().borrow().kept().unwrap_or_default();
    let activities = app.activities.read();
    all.iter().filter(|g| !g.retired && g.worn(&activities, &all).is_some_and(|w| w >= 1.0)).cloned().collect()
}

#[component]
pub fn GearPage() -> Element {
    let app = use_context::<App>();
    let mut turn = use_signal(|| 0u32);
    let mut open = use_signal(|| None::<Gear>);
    let list = use_memo(move || {
        turn.read();
        let mut all: Vec<Gear> = app.store().borrow().kept().unwrap_or_default();
        all.sort_by_key(|g| (g.retired, g.name.to_lowercase()));
        all
    });
    let list = list.read();
    let activities = app.activities.read();
    let units = app.profile.read().units;
    let new = unknown(&list, &activities);
    rsx! {
        Head { title: "Gear", sub: "Distance and wear" }
        if list.is_empty() && new.is_empty() {
            Empty { icon: Icon::Run, title: "No gear yet", text: "Add your shoes or your bike. Paceborne counts the distance and reminds you when they are worn." }
        }
        if !list.is_empty() {
            div { class: "rows",
                for g in list.iter().cloned() {
                    Row {
                        key: "{g.id}",
                        icon: icon(g.sort),
                        tone: if state(&g, &list, app).1 { "lamp" } else { "" },
                        title: g.name.clone(),
                        text: state(&g, &list, app).0,
                        value: units.distance_named(g.meters(&activities, &list)),
                        onclick: move |()| open.set(Some(g.clone())),
                    }
                }
            }
        }
        if !new.is_empty() {
            div { class: "section-head sub", h2 { "From your files" } }
            div { class: "rows",
                for g in new {
                    Row {
                        key: "{g.name}",
                        icon: icon(g.sort),
                        title: g.name.clone(),
                        text: "Set a reminder",
                        value: units.distance_named(g.meters(&activities, &[])),
                        onclick: move |()| {
                            let now = paceborne_tracker::link::now_ms();
                            let limit_m = (g.sort == Sort::Shoes).then_some(700_000.0);
                            open.set(Some(Gear { id: paceborne_store::new_id(now), limit_m, ..g.clone() }));
                        },
                    }
                }
            }
        }
        button { class: "button second full", onclick: move |_| {
            let now = paceborne_tracker::link::now_ms();
            open.set(Some(Gear { id: paceborne_store::new_id(now), limit_m: Some(700_000.0), ..Gear::default() }));
        }, "Add gear" }
        if let Some(gear) = open.read().clone() {
            Form { key: "{gear.id}", gear, onclose: move |()| { open.set(None); turn += 1; } }
        }
    }
}

#[component]
fn Form(gear: Gear, onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let long = app.profile.peek().units.long();
    let shown = |m: f64| if m > 0.0 { format!("{:.0}", m / long) } else { String::new() };
    let mut g = use_signal(|| gear.clone());
    let mut before = use_signal(|| shown(gear.before_m));
    let mut limit = use_signal(|| shown(gear.limit_m.unwrap_or(0.0)));
    let known = app.store().borrow().kept::<Gear>().unwrap_or_default().iter().any(|k| k.id == gear.id);
    let sorts = [Sort::Shoes, Sort::Bike, Sort::Part, Sort::Other];
    let bikes: Vec<Gear> = {
        let all: Vec<Gear> = app.store().borrow().kept().unwrap_or_default();
        all.into_iter().filter(|b| b.sort == Sort::Bike && b.id != gear.id).collect()
    };
    let use_so_far = {
        let all: Vec<Gear> = app.store().borrow().kept().unwrap_or_default();
        let activities = app.activities.read();
        let (count, seconds, last) = gear
            .used(&activities, &all)
            .fold((0, 0.0, i64::MIN), |(n, t, last), a| (n + 1, t + a.summary.moving_s, last.max(a.start_ms)));
        (count > 0).then(|| {
            let day = day_name(local(last, crate::system::offset_min()).date_naive());
            (count, duration(seconds), day)
        })
    };
    let first_bike = bikes.first().map(|b| b.id.clone());
    let long_name = app.profile.read().units.long_name();
    let id = gear.id.clone();
    let save = move |_| {
        let read = |t: &str| t.trim().replace(',', ".").parse::<f64>().ok().filter(|v| *v >= 0.0 && *v < 1e6);
        let mut thing = g.peek().clone();
        thing.name = thing.name.trim().into();
        if thing.name.is_empty() {
            return app.warn("Give it a name.");
        }
        if thing.sort == Sort::Part && thing.on.is_none() {
            return app.warn("Add the bike first. The part then counts what the bike goes.");
        }
        thing.before_m = read(&before.peek()).unwrap_or(0.0) * long;
        thing.limit_m = read(&limit.peek()).filter(|l| *l > 0.0).map(|l| l * long);
        let store = app.store();
        let store = store.borrow();
        // One thing is the usual one for a sport.
        for mut other in store.kept::<Gear>().unwrap_or_default() {
            let count = other.sports.len();
            other.sports.retain(|s| !thing.sports.contains(s));
            if other.id != thing.id && other.sports.len() != count {
                let _ = store.keep(&other);
            }
        }
        if store.keep(&thing).is_err() {
            return app.warn("It could not be saved. Is the storage full?");
        }
        onclose.call(());
    };
    rsx! {
        Sheet { title: "Gear", onclose,
            if let Some((count, time, last)) = use_so_far {
                dl { class: "stats tight",
                    Stat { name: "Activities", value: count.to_string() }
                    Stat { name: "Time", value: time }
                    Stat { name: "Last used", value: last }
                }
            }
            label { class: "field", span { "Name" }
                input { initial_value: "{g.read().name}", maxlength: "60", placeholder: "Blue road shoes", oninput: move |e| g.write().name = e.value() }
            }
            Segments { label: "Kind", options: vec!["Shoes".into(), "Bike".into(), "Part".into(), "Other".into()],
                chosen: sorts.iter().position(|s| *s == g.read().sort).unwrap_or(0),
                onchange: move |i: usize| { let mut g = g.write(); g.sort = sorts[i]; g.sports.clear();
                    if g.sort == Sort::Part && g.on.is_none() {
                        g.on = first_bike.clone();
                        g.since_ms = paceborne_tracker::link::now_ms();
                    } } }
            if g.read().sort == Sort::Part {
                div { class: "field", span { "On this bike" }
                    div { class: "chips",
                        for b in bikes {
                            button { key: "{b.id}", class: "chip", style: "padding-left:1rem", "aria-pressed": "{g.read().on.as_ref() == Some(&b.id)}",
                                onclick: { let id = b.id.clone(); move |_| g.write().on = Some(id.clone()) }, "{b.name}" }
                        }
                    }
                }
                label { class: "field", span { "Fitted on" }
                    input { r#type: "date", initial_value: "{local(g.peek().since_ms, crate::system::offset_min()).format(\"%Y-%m-%d\")}",
                        oninput: move |e| if let Ok(day) = e.value().parse() { g.write().since_ms = midnight(day) } }
                }
            }
            div { class: "pair",
                label { class: "field", span { "Before, {long_name}" }
                    input { inputmode: "decimal", placeholder: "0", initial_value: "{before}", oninput: move |e| before.set(e.value()) }
                }
                label { class: "field", span { "Remind at, {long_name}" }
                    input { inputmode: "decimal", placeholder: "never", initial_value: "{limit}", oninput: move |e| limit.set(e.value()) }
                }
            }
            if g.read().sort != Sort::Part { div { class: "field", span { "Use it by itself for" }
                div { class: if g.read().sort == Sort::Other { "chips" } else { "chips wrap" },
                    for s in sports(g.read().sort) {
                        button { key: "{s.key()}", class: "chip", style: "padding-left:1rem", "aria-pressed": "{g.read().sports.contains(&s)}",
                            onclick: move |_| {
                                let mut g = g.write();
                                if g.sports.contains(&s) { g.sports.retain(|x| *x != s) } else { g.sports.push(s) }
                            }, "{s.name()}" }
                    }
                }
            } }
            if known { Switch { title: "No longer in use", on: g.read().retired, onchange: move |on| g.write().retired = on } }
            button { class: "button full", onclick: save, "Save" }
            if known {
                button { class: "button bad full", onclick: move |_| { let _ = app.store().borrow().unkeep::<Gear>(&id); onclose.call(()); }, "Delete" }
            }
        }
    }
}
