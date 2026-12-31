// SPDX-License-Identifier: Apache-2.0
//! Choose what to record, then one large button.

use super::{
    story::next_mission,
    training::{session::Steps, Training},
    workouts::{self, Own, READY},
};
use crate::{
    atlas::Atlas,
    model::{today, App, Screen},
    run::{self, Choice},
    system,
    ui::{
        icons::{sport as sport_icon, Glyph, Icon},
        parts::{Head, Row, Segments, Sheet, Stepper, Switch},
    },
};
use dioxus::prelude::*;
use paceborne_core::{sport::Rate, units::Units, workout::Goal as Limits, Sport};
use paceborne_session::Target;
use paceborne_story::director::Plan as Length;
use paceborne_train::zones::Zones;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// The session of the training plan.
    Plan,
    Free,
    Story,
    Intervals,
}

#[derive(Clone, Copy, PartialEq)]
enum Goal {
    Open,
    Time,
    Distance,
    Energy,
    /// Intensity minutes.
    Minutes,
}

const GOALS: [(Goal, &str); 5] = [
    (Goal::Open, "None"),
    (Goal::Time, "Time"),
    (Goal::Distance, "Distance"),
    (Goal::Energy, "Energy"),
    (Goal::Minutes, "Effort"),
];

fn minutes(seconds: f64) -> String {
    let s = seconds as u32;
    match (s / 60, s % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m}:{s:02}"),
    }
}

/// For a guess at how long a distance takes, m/s.
fn usual_speed(sport: Sport) -> f64 {
    match sport {
        s if s.is_ride() => 6.5,
        s if s.is_walk() => 1.4,
        _ => 2.7,
    }
}

#[component]
pub fn Start(mission: Option<String>) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let training = use_context::<Training>();
    // What was chosen on the page of a session, or what the plan has for today.
    let session = use_hook(|| {
        let mut next = training.next;
        let chosen = next.peek().clone();
        next.set(None);
        chosen.or_else(|| {
            let course = training.course.peek();
            let open = course.plan.as_ref()?.on(today()).find(|s| s.is_open())?;
            Some((open.sport, open.workout.clone()))
        })
    });
    let next = next_mission(&app.story.read()).map(|m| m.0.id.clone());
    let id = mission.clone().or(next);
    let of_story = id.as_deref().and_then(|id| super::builder::find(app, id));
    let mut sport = use_signal(|| match &session {
        Some((sport, _)) if mission.is_none() => *sport,
        _ if mission.is_some() && of_story.as_ref().is_some_and(|m| m.home) => Sport::Strength,
        _ => app.profile.peek().last_sport,
    });
    let mut mode = use_signal(|| match (&mission, &session) {
        (Some(_), _) => Mode::Story,
        (None, Some(_)) => Mode::Plan,
        _ => Mode::Free,
    });
    let mut goal = use_signal(|| Goal::Open);
    let mut time = use_signal(|| 30i32);
    let mut distance = use_signal(|| 5i32);
    let mut energy = use_signal(|| 300i32);
    let mut intense = use_signal(|| 30i32);
    let mut and_back = use_signal(|| false);
    // A mission can last as long as the way that is followed.
    let mut whole_way = use_signal(|| true);
    let atlas = use_context::<Atlas>();
    let way = use_memo(move || {
        let route = atlas.book.chosen.read().as_deref().and_then(|id| atlas.book.get(id))?;
        sport.read().is_outdoor().then(|| route.course.meters())
    });
    let mut planned = use_signal(|| of_story.as_ref().map_or(30, |m| m.minutes as i32));
    // The ready ones come first, then those of the user.
    let mut interval = use_signal(|| 1usize);
    let keep = use_signal(|| None::<Range>);
    let mine = use_hook(|| workouts::own(app));
    let mut with_mission = use_signal(|| false);
    let mut with_intervals = use_signal(|| false);
    let mut all = use_signal(|| false);
    let mut asking = use_signal(|| None::<Choice>);
    let mut modes = vec![(Mode::Free, "Free"), (Mode::Story, "Story"), (Mode::Intervals, "Intervals")];
    if session.is_some() {
        modes.insert(0, (Mode::Plan, "Workout"));
    }
    let from_scene =
        of_story.as_ref().and_then(|m| app.story.read().missions.get(&m.id).map(|d| d.next_scene)).unwrap_or(0);

    let at_home = of_story.as_ref().is_some_and(|m| m.home);
    let choice = {
        let of_story = of_story.clone();
        let session = session.clone();
        let mine = mine.clone();
        move || {
            let mode = *mode.read();
            let with_story = mode == Mode::Story || mode == Mode::Plan && *with_mission.read();
            let length = match mode {
                // The story lasts as long as the workout.
                Mode::Plan => session.as_ref().map(|s| Length::Seconds(s.1.seconds(usual_speed(s.0)).max(600.0))),
                Mode::Story if at_home => of_story.as_ref().map(|m| Length::Seconds(f64::from(m.minutes) * 60.0)),
                Mode::Story if way().is_some() && *whole_way.read() => way().map(Length::Meters),
                Mode::Story => Some(Length::Seconds(f64::from(*planned.read()) * 60.0)),
                _ => None,
            };
            let target = match (mode, *goal.read()) {
                (Mode::Free, Goal::Time) => Some(Target::Seconds(f64::from(*time.read()) * 60.0)),
                (Mode::Free, Goal::Distance) => Some(Target::Meters(f64::from(*distance.read()) * units.long())),
                (Mode::Free, Goal::Energy) => Some(Target::Kcal(f64::from(*energy.read()))),
                (Mode::Free, Goal::Minutes) => Some(Target::Minutes(f64::from(*intense.read()), *training.who.peek())),
                _ => None,
            };
            let chosen = *interval.read();
            let intervals = || match chosen.checked_sub(READY.len()).and_then(|i| mine.get(i)) {
                Some(own) => own.workout.clone(),
                None => workouts::ready(chosen),
            };
            Choice {
                sport: *sport.read(),
                mission: of_story.as_ref().filter(|_| with_story).map(|m| m.id.clone()),
                from_scene,
                length,
                goal: target,
                and_back: mode == Mode::Free && sport.read().is_outdoor() && *and_back.read(),
                workout: match mode {
                    Mode::Plan => session.as_ref().map(|s| s.1.clone()),
                    Mode::Intervals => Some(intervals()),
                    Mode::Story if *with_intervals.read() && !at_home => Some(intervals()),
                    _ => None,
                },
                hold: keep.read().filter(|_| mode == Mode::Free).map(|k| k.goal),
            }
        }
    };
    let mut go = move || {
        let choice = choice();
        let may = run::missing(app, choice.sport).is_empty();
        if may {
            run::begin(app, &choice);
        } else {
            asking.set(Some(choice));
        }
        may
    };
    let what = match (*mode.read(), &of_story, &session) {
        (Mode::Story, Some(m), _) => m.title.clone(),
        (Mode::Plan, _, Some((_, workout))) => workout.name.clone(),
        _ => sport.read().name().to_string(),
    };
    super::wrist::use_early(app, what, go.clone());
    let phone = app.phone.read();
    let outdoor = sport.read().is_outdoor();
    let mut shown = app.sports();
    if !shown.contains(&*sport.read()) {
        shown.insert(0, *sport.read());
    }
    // The chosen sport is never outside the edge of its row.
    use_effect(move || {
        let _ = sport.read();
        document::eval(
            "document.querySelector('.sports [aria-pressed=true]')?.scrollIntoView({block:'nearest',inline:'center'})",
        );
    });
    rsx! {
        Head { title: "Start" }
        div { class: "chips sports", role: "group", "aria-label": "Sport",
            for s in shown {
                button { key: "{s.key()}", class: "chip", "aria-pressed": "{*sport.read() == s}", onclick: move |_| sport.set(s),
                    Glyph { icon: sport_icon(s), size: 20 } "{s.name()}"
                }
            }
            button { class: "chip", style: "padding-left:1rem", onclick: move |_| all.set(true), "All sports" }
        }
        Segments {
            label: "Kind",
            options: modes.iter().map(|m| m.1.to_string()).collect::<Vec<_>>(),
            chosen: modes.iter().position(|m| m.0 == *mode.read()).unwrap_or(0),
            onchange: move |i: usize| mode.set(modes[i].0),
        }
        match *mode.read() {
            Mode::Plan => rsx! {
                if let Some((sport, workout)) = session.clone() {
                    section { class: "card", h2 { "{workout.name}" } Steps { workout, sport } }
                    if let Some(m) = of_story.as_ref().filter(|_| !at_home) {
                        div { class: "rows",
                            Switch {
                                title: "With a mission",
                                text: "{m.title}: the story spreads over the workout, without chases.",
                                on: *with_mission.read(),
                                onchange: move |on| with_mission.set(on),
                            }
                        }
                    }
                }
            },
            Mode::Free => rsx! {
                section { class: "card",
                    h2 { "Goal" }
                    div { class: "chips wrap", role: "group", "aria-label": "Goal",
                        for (what, name) in GOALS {
                            button { key: "{name}", class: "chip", "aria-pressed": "{what == *goal.read()}", onclick: move |_| goal.set(what), "{name}" }
                        }
                    }
                    match *goal.read() {
                        Goal::Open => rsx! { p { class: "muted", "Just go. The coach tells you distance and pace on the way." } },
                        Goal::Time => rsx! {
                            Stepper { label: "Minutes", text: "{time} min", onstep: move |d: i32| time.with_mut(|t| *t = (*t + d * 5).clamp(5, 600)) }
                        },
                        Goal::Distance => rsx! {
                            Stepper { label: "Distance", text: "{distance} {units.long_name()}", onstep: move |d: i32| distance.with_mut(|t| *t = (*t + d).clamp(1, 200)) }
                        },
                        Goal::Energy => rsx! {
                            Stepper { label: "Energy", text: "{energy} kcal", onstep: move |d: i32| energy.with_mut(|t| *t = (*t + d * 50).clamp(50, 5000)) }
                            p { class: "fine", "Estimated from your speed and your weight." }
                        },
                        Goal::Minutes => rsx! {
                            Stepper { label: "Intensity minutes", text: "{intense} min", onstep: move |d: i32| intense.with_mut(|t| *t = (*t + d * 5).clamp(5, 300)) }
                            p { class: "fine", "A hard minute counts twice, an easy one not at all. By your heart rate, or by your speed without one." }
                        },
                    }
                    if *goal.read() != Goal::Open && outdoor {
                        div { class: "in-card", Switch { title: "There and back", text: "The voice tells you at half of it to turn round.", on: *and_back.read(), onchange: move |on| and_back.set(on) } }
                    }
                    if sport.read().rate() != Rate::None { Keep { key: "{sport.read().rate() == Rate::Speed}", sport: *sport.read(), chosen: keep } }
                }
            },
            Mode::Story => match &of_story {
                Some(m) => rsx! {
                    section { class: "card",
                        p { class: "over", if from_scene > 0 { "Goes on at part {from_scene + 1} of {m.scenes.len()}" } else { "Mission" } }
                        h2 { style: "font-size:1.375rem", "{m.title}" }
                        p { class: "muted", "{m.summary}" }
                        if at_home {
                            p { class: "fine", "It lasts about {m.minutes} minutes. The voices tell you what to do, how long, and when to rest. Lay the phone where you can hear it. Nothing measures a distance." }
                        } else if let Some(meters) = way() {
                            div { class: "in-card", Switch { title: "As long as the route", text: "It ends with your way of {units.distance_named(meters)}.", on: *whole_way.read(), onchange: move |on| whole_way.set(on) } }
                        }
                        if !at_home && (way().is_none() || !*whole_way.read()) { Stepper { label: "Minutes", text: "{planned} min", onstep: move |d: i32| planned.with_mut(|t| *t = (*t + d * 5).clamp(10, 240)) } }
                        if !at_home { p { class: "fine", "The story spreads over all of it. Between its parts you hear your own music: start it now in your usual player." } }
                    }
                    div { class: "rows",
                        if !at_home { Switch {
                            title: "Chases",
                            text: "Now and then, go a little faster for about a minute. Works at walking pace.",
                            on: app.profile.read().chase.on,
                            onchange: move |on| app.set(|p| p.chase.on = on),
                        }
                        Switch {
                            title: "With intervals",
                            text: "The voice also leads you through intervals. There are no chases then.",
                            on: *with_intervals.read(),
                            onchange: move |on| with_intervals.set(on),
                        } }
                        Row { title: "Another mission", onclick: move |()| app.open(Screen::Story) }
                    }
                    if *with_intervals.read() && !at_home { Intervals { mine: mine.clone(), chosen: *interval.read(), onchange: move |i| interval.set(i) } }
                },
                None => rsx! { p { class: "muted", "You have finished every mission." } },
            },
            Mode::Intervals => rsx! {
                Intervals { mine: mine.clone(), chosen: *interval.read(), onchange: move |i| interval.set(i) }
                div { class: "rows", Row { title: "Build your own", text: "Steps and repeats with a pace or a heart rate", onclick: move |()| app.open(Screen::Workouts(workouts::Page::List)) } }
            },
        }
        if outdoor { super::routes::ChosenRoute {} }
        if sport.read().is_run() { super::daily::gym::BesideRun { after: false } }
        if outdoor { Measure { sport: *sport.read() } }
        if !outdoor && run::by_hand(app, *sport.read()) { ByHand { sport: *sport.read() } }
        if *sport.read() == Sport::PoolSwim && !matches!(*mode.read(), Mode::Plan | Mode::Intervals) { Pool {} }
        if system::IS_PHONE {
            div { class: "rows",
                SensorsRow {}
                if outdoor && !phone.location_on {
                    Row { icon: Icon::Alert, tone: "heart", title: "Location is switched off", text: "Without it there is no route, and distance comes from your steps.", onclick: |()| system::act("location-settings") }
                }
                if !phone.battery_free {
                    Row { icon: Icon::Battery, tone: "lamp", title: "Let it run with the screen off", text: "This phone may stop the recording to save power. Two settings prevent that.", onclick: move |()| app.open(Screen::KeepAlive) }
                }
            }
        }
        div { class: "dock",
            button { class: "button lamp full", style: "min-height:4rem;font-size:1.1875rem", onclick: move |_| { go(); }, Glyph { icon: Icon::Go } "Start" }
        }
        if *all.read() {
            Sheet { title: "All sports", onclose: move |()| all.set(false),
                div { class: "sheet-list",
                    for &s in Sport::ALL {
                        button { key: "{s.key()}", class: "chip", "aria-pressed": "{*sport.read() == s}", onclick: move |_| { sport.set(s); app.set(|p| p.last_sport = s); all.set(false); },
                            Glyph { icon: sport_icon(s), size: 20 } "{s.name()}"
                        }
                    }
                }
            }
        }
        if let Some(choice) = asking.read().clone() { Permissions { choice, onclose: move |()| asking.set(None) } }
    }
}

/// Where the distance comes from outdoors.
#[component]
fn Measure(sport: Sport) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let pace = app.profile.read().by_hand.get(&sport).copied();
    let steps = sport.has_steps();
    let chosen = match (run::uses_gps(app, sport), pace) {
        (true, _) => 0,
        (false, None) if steps => 1,
        _ => 1 + usize::from(steps),
    };
    let mut options = vec!["GPS".to_string()];
    if steps {
        options.push("Steps".into());
    }
    options.push("Set speed".into());
    let last = options.len() - 1;
    let usual = usual_speed(sport) as f32;
    let choose = move |i: usize| {
        app.set(|p| {
            if i == 0 {
                p.no_gps.remove(&sport);
            } else {
                p.no_gps.insert(sport);
            }
            if i == last {
                p.by_hand.insert(sport, usual);
            } else {
                p.by_hand.remove(&sport);
            }
        });
    };
    rsx! {
        section { class: "card",
            h2 { "Distance from" }
            Segments { label: "Distance from", options, chosen, onchange: choose }
            if chosen == last {
                Stepper { label: "Speed", text: machine_speed(units, f64::from(pace.unwrap_or(usual))), onstep: move |d: i32| app.set(|p| { p.by_hand.insert(sport, step_speed(units, pace.unwrap_or(usual), d)); }) }
            }
            if chosen > 0 {
                p { class: "fine", if chosen == last { "The distance follows this speed. There is no route." } else { "Saves the battery. There is no route, and the distance is an estimate from your steps." } }
            }
        }
    }
}

/// The speed that the machine shows, for a phone that lies still.
#[component]
fn ByHand(sport: Sport) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let set = app.profile.read().by_hand.get(&sport).copied();
    let usual = if sport.is_walk() { 1.4 } else { 2.8 };
    rsx! {
        div { class: "rows",
            Switch {
                title: "Set the speed yourself",
                text: if sport.has_steps() { "Type in what the machine shows. Otherwise the distance comes from your steps or a sensor." } else { "Type in what the machine shows. Otherwise the distance needs a sensor." },
                on: set.is_some(),
                onchange: move |on| app.set(|p| if on { p.by_hand.insert(sport, usual); } else { p.by_hand.remove(&sport); }),
            }
        }
        if let Some(v) = set {
            Stepper { label: "Speed", text: machine_speed(units, f64::from(v)), onstep: move |d: i32| app.set(|p| { p.by_hand.insert(sport, step_speed(units, v, d)); }) }
            p { class: "fine", "You can change it on the way. The story and the chases follow it." }
        }
    }
}

/// Kilometres or miles an hour, as on the display of a machine.
pub fn machine_speed(units: Units, speed: f64) -> String {
    let name = if units == Units::Metric { "km/h" } else { "mph" };
    format!("{:.1} {name}", speed * 3600.0 / units.long())
}

/// Half a kilometre or mile an hour more or less, always on a round number.
pub fn step_speed(units: Units, speed: f32, by: i32) -> f32 {
    let factor = 3600.0 / units.long() as f32;
    let halves = (speed * factor * 2.0).round() + by as f32;
    halves.clamp(1.0, 60.0) / 2.0 / factor
}

#[component]
fn Pool() -> Element {
    let app = use_context::<App>();
    let now = app.profile.read().pool_m;
    let pools = [(25.0, "25 m"), (50.0, "50 m"), (20.0, "20 m"), (22.86, "25 yd"), (0.0, "Do not count")];
    rsx! {
        section { class: "card",
            h2 { "Pool" }
            div { class: "chips", role: "group", "aria-label": "Length of the pool",
                for (m, name) in pools {
                    button { key: "{name}", class: "chip", style: "padding-left:1rem", "aria-pressed": "{now == m}", onclick: move |_| app.set(|p| p.pool_m = m), "{name}" }
                }
            }
            p { class: "fine", "Touch the large Length button after every length, or let somebody at the edge do it. No sensor counts them." }
        }
    }
}

/// One of the ready workouts or of the user's own.
#[component]
fn Intervals(mine: Vec<Own>, chosen: usize, onchange: EventHandler<usize>) -> Element {
    let ready = READY.iter().map(|(name, rounds, hard, easy)| {
        (name.to_string(), format!("{rounds} \u{d7} {}, with {} easy between", minutes(*hard), minutes(*easy)))
    });
    let units = use_context::<App>().profile.read().units;
    let own = mine.iter().map(|o| (o.workout.name.clone(), workouts::total(&o.workout, units)));
    rsx! {
        section { class: "rows", role: "radiogroup", "aria-label": "Intervals",
            for (i, (name, text)) in ready.chain(own).enumerate() {
                button { key: "{i}", class: "row", role: "radio", "aria-checked": "{chosen == i}", onclick: move |_| onchange.call(i),
                    span { class: "row-text", b { "{name}" } span { "{text}" } }
                    if chosen == i { span { class: "tone-move", Glyph { icon: Icon::Check } } }
                }
            }
        }
        p { class: "fine", "The first five have five minutes to warm up and five to cool down." }
    }
}

#[component]
fn SensorsRow() -> Element {
    let app = use_context::<App>();
    let sensors = app.profile.read().sensors.clone();
    let names: Vec<String> = sensors.iter().map(|s| s.name.clone()).collect();
    let linked = sensors.iter().any(|s| app.linked.read().contains(&s.address));
    rsx! {
        Row {
            icon: Icon::Bluetooth,
            title: if names.is_empty() { "Add a heart-rate sensor".to_string() } else { names.join(", ") },
            text: match *app.early.beat.read() {
                _ if names.is_empty() => "A strap, or a watch or band that broadcasts.".to_string(),
                Some(bpm) if linked => format!("Connected. {bpm} bpm"),
                _ if linked => "Connected".into(),
                _ => "Not found yet. You can start without it.".into(),
            },
            onclick: move |()| app.open(Screen::Sensors),
        }
    }
}

/// Says why before the system asks. Every one of them can be refused.
#[component]
fn Permissions(choice: Choice, onclose: EventHandler<()>) -> Element {
    let mut app = use_context::<App>();
    // The list as it was when the sheet opened, so that nothing jumps while the system asks.
    let needed = use_hook(|| run::missing(app, choice.sport));
    let mut sent = use_signal(|| false);
    let (first, second) = (choice.clone(), choice.clone());
    use_effect(move || {
        let answered = !app.asked.read().granted.is_empty() || !app.asked.read().refused.is_empty();
        if answered && *sent.peek() {
            sent.set(false);
            onclose.call(());
            run::begin(app, &first);
        }
    });
    let mut names: Vec<&'static str> = needed.iter().map(|n| n.0).collect();
    if system::IS_ANDROID && names.contains(&system::LOCATION) {
        names.push(system::COARSE);
    }
    rsx! {
        Sheet { title: "Before the first start", onclose,
            p { class: "muted", "The phone asks for these one after the other. You can say no; the recording then works with what is left." }
            for (_, name, why) in needed.iter() {
                div { key: "{name}", b { "{name}" } p { class: "muted", "{why}" } }
            }
            button { class: "button lamp full", disabled: *sent.read(), onclick: move |_| {
                app.asked.set(system::Asked::default());
                sent.set(true);
                system::request(&names);
            }, "Go on" }
            button { class: "text-button", onclick: move |_| { onclose.call(()); run::begin(app, &second); }, "Start without them" }
        }
    }
}

/// A pace or a heart rate to stay in, chosen before the start.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Range {
    goal: Limits,
    /// Seconds for a kilometre or mile, or kilometres or miles an hour. For a pulse the zone.
    at: i32,
}

#[component]
fn Keep(sport: Sport, chosen: Signal<Option<Range>>) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let speed = sport.rate() == Rate::Speed;
    let zones = Zones::heart(&use_context::<Training>().who.read(), sport);
    // Changing the sport between running and riding makes this new.
    use_hook(|| chosen.set(None));
    let long = units.long();
    let usual = match (speed, units) {
        (true, _) => 20,
        (false, Units::Metric) => 360,
        (false, Units::Imperial) => 580,
    };
    let around = move |at: i32| {
        let v = f64::from(at);
        let (low, high) = if speed {
            ((v - 2.0) * long / 3600.0, (v + 2.0) * long / 3600.0)
        } else {
            (long / (v + 10.0), long / (v - 10.0))
        };
        Range { goal: Limits::Speed(low, high), at }
    };
    let zone = {
        let zones = zones.clone();
        move |i: usize| {
            let zone = zones.as_ref()?.zones.get(i)?;
            let high = zone.high.unwrap_or(230.0).min(230.0);
            Some(Range { goal: Limits::Heart(zone.low as u8, high as u8), at: i as i32 })
        }
    };
    let rate = |v: f64| format!("{} {}", units.rate(sport, Some(v)), units.rate_name(sport));
    let now = *chosen.read();
    let kind = match now.map(|k| k.goal) {
        Some(Limits::Speed(..)) => 1,
        Some(Limits::Heart(..)) => 2,
        _ => 0,
    };
    let first = zone.clone();
    rsx! {
        h2 { style: "margin-top:.5rem", "Keep to" }
        Segments {
            label: "Keep to",
            options: vec!["Nothing".to_string(), if speed { "A speed" } else { "A pace" }.into(), "Heart rate".into()],
            chosen: kind,
            onchange: move |i: usize| match i {
                1 => chosen.set(Some(around(usual))),
                2 => match first(1) {
                    Some(range) => chosen.set(Some(range)),
                    None => app.warn("Your heart-rate zones need your year of birth or your highest pulse. Both are in the settings."),
                },
                _ => chosen.set(None),
            },
        }
        match now {
            Some(Range { goal: Limits::Speed(low, high), at }) => rsx! {
                Stepper {
                    label: if speed { "Speed" } else { "Pace" },
                    text: rate(if speed { f64::from(at) * long / 3600.0 } else { long / f64::from(at) }),
                    onstep: move |d: i32| {
                        let at = if speed { (at + d).clamp(5, 70) } else { (at + d * 5).clamp(150, 1500) };
                        chosen.set(Some(around(at)));
                    },
                }
                p { class: "fine", "The coach speaks and the phone vibrates outside {units.rate(sport, Some(low))} to {units.rate(sport, Some(high))}, and once when you are back." }
            },
            Some(Range { goal: Limits::Heart(low, high), at }) => rsx! {
                div { class: "chips", role: "group", "aria-label": "Zone",
                    for (i, z) in zones.iter().flat_map(|z| &z.zones).enumerate() {
                        button { key: "{i}", class: "chip", "aria-pressed": "{at == i as i32}",
                            onclick: { let zone = zone.clone(); move |_| chosen.set(zone(i)) },
                            "{z.name}"
                        }
                    }
                }
                p { class: "fine", "The coach speaks and the phone vibrates outside {low} to {high} beats a minute. This needs a heart-rate sensor. The first three minutes are for getting there." }
            },
            _ => rsx! {},
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_of_a_machine_goes_in_halves() {
        let v = step_speed(Units::Metric, 2.8, 0);
        assert_eq!(machine_speed(Units::Metric, f64::from(v)), "10.0 km/h");
        assert_eq!(machine_speed(Units::Metric, f64::from(step_speed(Units::Metric, v, 1))), "10.5 km/h");
        assert_eq!(machine_speed(Units::Imperial, f64::from(step_speed(Units::Imperial, v, -1))), "5.5 mph");
        assert_eq!(machine_speed(Units::Metric, f64::from(step_speed(Units::Metric, 0.2, -9))), "0.5 km/h");
    }
}
