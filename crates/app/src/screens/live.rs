// SPDX-License-Identifier: Apache-2.0
//! The screen for while you move: few, large numbers and buttons that cold fingers can hit.

use super::{
    maps::Page,
    start::{machine_speed, step_speed},
};
use crate::{
    model::{App, Screen},
    run, system,
    ui::{
        icons::{sport as sport_icon, Glyph, Icon},
        parts::{Segments, Sheet},
    },
};
use dioxus::prelude::*;
use paceborne_core::{
    sport::Rate,
    units::{clock, Units},
    workout::{Goal, Length},
    Command, Field, Phase,
};
use paceborne_device::Load;
use paceborne_session::{MissionState, Notice, State, Target};
use paceborne_story::{base::item_name, library::library};
use paceborne_tracker::{link::Ask, DeviceState, Status};
use paceborne_words::{rsx, say};

#[component]
pub fn Live() -> Element {
    let app = use_context::<App>();
    use_hook(|| system::awake(app.profile.peek().keep_screen));
    use_drop(|| system::awake(false));
    let Some(status) = app.live.read().clone() else {
        return rsx! { Waiting {} };
    };
    let state = &status.state;
    let live = &state.live;
    let units = state.units;
    let weights = app.profile.read().scales(false).weight;
    let ended = live.phase == Phase::Finished;
    let distance = live.sport.rate() != Rate::None;
    let mut fields = app.profile.read().fields.clone();
    // Whoever has a power meter on the bike wants to see it.
    if live.power.is_some() && !fields.contains(&Field::Power) {
        fields.extend([Field::Power, Field::Cadence].into_iter().filter(|f| !app.profile.peek().fields.contains(f)));
    }
    let mut locked = use_signal(|| false);
    rsx! {
        div { class: if locked() && !ended { "live locked" } else { "live" },
            Top { status: status.clone() }
            if let Some(said) = status.said.as_ref().filter(|_| app.profile.read().captions) {
                p { class: "heard", "aria-hidden": "true", "{said}" }
            }
            if status.held {
                button { class: "card press flat", onclick: move |_| run::tell(app, Ask::Hold(false)),
                    b { "The sound is on hold" }
                    span { class: "muted", "Headphones were unplugged or a call came in. Touch to go on listening." }
                }
            }
            div { class: "live-body",
                div { class: "live-numbers",
                    div { class: "live-main",
                        p { class: "value", if distance { "{units.distance(live.meters)}" } else { "{clock(live.moving_s)}" } }
                        p { class: "name",
                            match (live.phase, distance) {
                                (Phase::Paused, _) => "Paused",
                                (Phase::Resting, _) => "Resting; goes on when you do",
                                (Phase::Finished, _) => "Finished",
                                (_, true) if units == Units::Metric => "kilometres",
                                (_, true) => "miles",
                                _ => "minutes",
                            }
                        }
                    }
                    div { class: "live-grid",
                        // Without a distance the time is the large number.
                        for f in fields.into_iter().filter(|f| distance || !(f.has_rate() || *f == Field::Time)) {
                            Cell { key: "{f:?}",
                                name: say!("{} {}", f.name(live.sport), f.unit(live.sport, units)),
                                value: f.text(live, state.kcal, units),
                                tone: if f == Field::Heart { "heart" } else { "" },
                            }
                        }
                    }
                }
                div { class: "live-side",
                    if let Some((target, done)) = state.goal { Towards { target, done, seconds: live.moving_s, units } }
                    if let Some((goal, side)) = state.hold {
                        Keeping { goal, side, sport: live.sport, units }
                    }
                    if let Some(w) = &state.workout {
                        div { class: "live-story",
                            header { b { "{w.label}" } span { "{w.index} of {w.of}" } }
                            p { class: "big",
                                match w.left {
                                    Some(Length::Seconds(s)) => clock(s),
                                    Some(Length::Meters(m)) => say!("{} m", m.round()),
                                    _ => match w.station.as_ref().map(|s| s.load(weights).replace(" kg", "\u{a0}kg").replace(" lb", "\u{a0}lb")).filter(|l| !l.is_empty()) {
                                        Some(load) => load,
                                        None => "As long as you like".into(),
                                    },
                                }
                            }
                            if w.left.is_some() || w.done > 0.0 { div { class: "meter", i { style: "width:{w.done * 100.0:.0}%" } } }
                            if w.station.is_some() { p { "{clock(w.seconds)} so far" } }
                            if let Some(next) = &w.next { p { class: "muted", "Then: {next.full(weights)}" } }
                        }
                    }
                    if let (Some(speed), false) = (live.pace, locked()) { Machine { speed, units, outdoor: live.sport.is_outdoor() } }
                    if status.steers { Trainer { load: status.load, watts: live.power } }
                    if let Some(race) = &state.race { super::segments::RaceStrip { race: race.clone(), units } }
                    if let Some((plan, arrived)) = state.way.as_ref().filter(|w| !w.is_off).and_then(|w| Some((w.plan?, w.finished))) { super::pacing::PlanStrip { plan, arrived, sport: live.sport, units } }
                    if let Some(way) = &state.way { super::live_map::NextTurn { way: way.clone(), units } }
                    if state.mission.is_none() && turns(state) { super::live_map::TurnRound {} }
                    if state.mission.is_none() { News { state: state.clone() } }
                    if let Some(mission) = &state.mission { MissionPanel { mission: mission.clone(), line: status.line, state: state.clone() } }
                    if let Some(playing) = status.music.clone().filter(|_| !ended) { super::music::Strip { playing } }
                    if run::uses_gps(app, live.sport) && state.mission.is_none() && state.workout.is_none() { super::live_map::LiveCard {} }
                }
            }
            if locked() && !ended { Unlock { onopen: move |()| locked.set(false) } } else { Controls { phase: live.phase, ended, parts: state.workout.is_some(), lengths: live.lengths, onlock: move |()| locked.set(true) } }
        }
    }
}

/// How far it is to the goal.
#[component]
fn Towards(target: Target, done: f64, seconds: f64, units: Units) -> Element {
    let (all, text) = match target {
        Target::Seconds(s) => (s, say!("{} of {}", clock(done), clock(s))),
        Target::Meters(m) => (m, say!("{} of {}", units.distance(done), units.distance_named(m))),
        Target::Kcal(kcal) => (kcal, say!("{done:.0} of {kcal:.0} kcal")),
        Target::Minutes(minutes, _) => (minutes, say!("{done:.0} of {minutes:.0} intensity minutes")),
    };
    let share = (done / all.max(1.0) * 100.0).min(100.0);
    // The first few hundred metres say nothing about the rest.
    let finish = matches!(target, Target::Meters(m) if done > 400.0 && done < m).then(|| seconds / done * all);
    rsx! {
        div { class: "live-story",
            header { b { if share >= 100.0 { "Goal reached" } else { "Goal" } } span { "{text}" } }
            div { class: "meter", i { class: if share >= 100.0 { "full" }, style: "width:{share:.0}%" } }
            if let Some(finish) = finish { p { class: "muted", "At this average pace: {clock(finish)} in all" } }
        }
    }
}

#[component]
fn Cell(name: String, value: String, #[props(default)] tone: String) -> Element {
    rsx! {
        div { class: "live-cell {tone}",
            p { class: "value", "{value}" }
            p { class: "name", "{name}" }
        }
    }
}

/// The range to stay in, and which side of it the runner is on.
#[component]
fn Keeping(goal: Goal, side: i8, sport: paceborne_core::Sport, units: Units) -> Element {
    let (range, low, high) = match goal {
        Goal::Speed(low, high) => (
            say!("{} to {} {}", units.rate(sport, Some(low)), units.rate(sport, Some(high)), units.rate_name(sport)),
            "Faster",
            "Slower",
        ),
        Goal::Heart(low, high) => (say!("{low} to {high} beats a minute"), "A little harder", "Easier"),
        Goal::Power(low, high) => (say!("{low} to {high} watts"), "A little harder", "Easier"),
    };
    rsx! {
        div { class: if side == 0 { "keeping" } else { "keeping off" },
            span { "Keep to {range}" }
            b { role: "status", if side < 0 { "{low}" } else if side > 0 { "{high}" } }
        }
    }
}

/// Covers the buttons so that rain and pockets press nothing.
#[component]
fn Unlock(onopen: EventHandler<()>) -> Element {
    let mut holding = use_signal(|| false);
    let mut turn = use_signal(|| 0u32);
    rsx! {
        div { class: "push live-bottom",
            button { class: if holding() { "button second full unlock holding" } else { "button second full unlock" },
                onpointerdown: move |_| {
                    holding.set(true);
                    turn += 1;
                    let mine = *turn.peek();
                    spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
                        if *holding.peek() && *turn.peek() == mine {
                            onopen.call(());
                        }
                    });
                },
                onpointerup: move |_| holding.set(false),
                onpointerleave: move |_| holding.set(false),
                onpointercancel: move |_| holding.set(false),
                // The key of a keyboard or a screen reader is no accident.
                onkeydown: move |e| if matches!(e.key(), Key::Enter) { onopen.call(()) },
                span { class: "fill" }
                Glyph { icon: Icon::Lock, size: 20 }
                span { "Hold to unlock" }
            }
        }
    }
}

/// The speed that was set by hand.
#[component]
fn Machine(speed: f64, units: Units, outdoor: bool) -> Element {
    let app = use_context::<App>();
    let step = move |by| run::tell(app, Ask::Pace(step_speed(units, speed as f32, by)));
    let text = machine_speed(units, speed);
    rsx! {
        div { class: "live-story trainer", role: "group", "aria-label": "Set speed",
            div { class: "steer",
                button { class: "side", "aria-label": "Slower", onclick: move |_| step(-1), Glyph { icon: Icon::Minus, size: 28 } }
                p { role: "status", b { "{text}" } }
                button { class: "side", "aria-label": "Faster", onclick: move |_| step(1), Glyph { icon: Icon::Plus, size: 28 } }
            }
            p { class: "fine", if outdoor { "Set it to how fast you go." } else { "Set it to what the machine shows." } }
        }
    }
}

/// How hard a connected trainer is.
#[component]
fn Trainer(load: Option<Load>, watts: Option<u16>) -> Element {
    let app = use_context::<App>();
    let tell = move |load: Load| run::tell(app, Ask::Load(load));
    let shown = load.unwrap_or(Load::Slope(0.0));
    let slope = matches!(shown, Load::Slope(_));
    // Changing the way starts from what the rider does now.
    let other = move |i: usize| match i {
        0 if !slope => tell(Load::Slope(0.0)),
        1 if slope => tell(Load::Watts(watts.filter(|w| *w > 0).unwrap_or(100) / 10 * 10)),
        _ => {}
    };
    let (text, unit) = match shown {
        Load::Watts(w) => (w.to_string(), "watts"),
        Load::Slope(s) => (format!("{s:.1}").replace('-', "\u{2212}"), "% slope"),
    };
    rsx! {
        div { class: "live-story trainer", role: "group", "aria-label": "Trainer",
            Segments { label: "Trainer", options: vec!["Slope".to_string(), "Watts".to_string()], chosen: usize::from(!slope), onchange: other }
            div { class: "steer",
                button { class: "side", "aria-label": "Easier", onclick: move |_| tell(shown.step(false)), Glyph { icon: Icon::Minus, size: 28 } }
                p { role: "status", b { "{text}" } " {unit}" }
                button { class: "side", "aria-label": "Harder", onclick: move |_| tell(shown.step(true)), Glyph { icon: Icon::Plus, size: 28 } }
            }
        }
    }
}

/// What a connected device measures, as a picture.
fn device_icon(app: App, address: &str) -> Icon {
    let profile = app.profile.read();
    let services = profile.sensors.iter().find(|s| s.address == address).map_or(&[][..], |s| &s.services);
    services
        .iter()
        .find_map(|s| {
            Some(match s {
                0x180D => Icon::Heart,
                0x1814 => Icon::Steps,
                0x1816 => Icon::Ride,
                0x1818 => Icon::Power,
                0x1826 => Icon::Gym,
                _ => return None,
            })
        })
        .unwrap_or(Icon::Bluetooth)
}

#[component]
fn Top(status: Status) -> Element {
    let live = &status.state.live;
    let title = status.state.mission.as_ref().map_or_else(|| live.sport.name().to_string(), |m| m.title.clone());
    let (tone, text) = match live.accuracy {
        Some(a) if a <= 12.0 => ("good", "GPS"),
        Some(_) => ("", "GPS weak"),
        None if live.by_steps => ("", "By steps"),
        None if live.elapsed_s < 45.0 => ("", "Finding GPS"),
        None => ("poor", "No GPS"),
    };
    let app = use_context::<App>();
    let refused =
        system::IS_ANDROID && !*app.sample.read() && run::uses_gps(app, live.sport) && live.accuracy.is_none();
    let may = use_memo(move || {
        let _ = (app.asked.read(), app.phone.read());
        system::has(system::LOCATION)
    });
    // The service starts to listen when it is told to go on.
    use_effect(move || {
        let of = |names: &[String]| names.iter().any(|n| n == system::LOCATION);
        let (granted, refused) = (of(&app.asked.read().granted), of(&app.asked.read().refused));
        let mut app = app;
        if granted || refused {
            app.asked.set(system::Asked::default());
        }
        if granted {
            system::act("resume");
        } else if refused {
            app.warn(
                "Without the position there is no route. You can allow it later in the phone's settings for Paceborne.",
            );
        }
    });
    // With many sensors saved, those that are not here take one place together.
    let searching = status.devices.iter().filter(|d| d.state == DeviceState::Searching).count();
    let away = if searching > 1 { searching } else { 0 };
    let shown = status.devices.iter().filter(|d| away == 0 || d.state != DeviceState::Searching);
    rsx! {
        div { class: "live-top",
            span { class: "sport", Glyph { icon: sport_icon(live.sport) } "{title}" }
            if refused && !may() {
                button { class: "signal poor press", onclick: move |_| system::request(&[system::LOCATION, system::COARSE]),
                    Glyph { icon: Icon::Signal, size: 16 } "Allow position"
                }
            } else if refused && !app.phone.read().location_on {
                button { class: "signal poor press", onclick: move |_| system::act("location-settings"),
                    Glyph { icon: Icon::Signal, size: 16 } "Turn on position"
                }
            } else if run::uses_gps(app, live.sport) || live.by_steps {
                span { class: "signal {tone}", Glyph { icon: Icon::Signal, size: 16 } "{text}" }
            }
            if run::uses_gps(app, live.sport) && (status.state.mission.is_some() || status.state.workout.is_some()) {
                button { class: "signal press", onclick: move |_| app.open(Screen::Map(Page::Live)), Glyph { icon: Icon::Map, size: 16 } "Map" }
            }
            for d in shown {
                span { key: "{d.address}", class: if d.state == DeviceState::Connected { "signal good" } else { "signal poor" },
                    title: "{d.name}",
                    Glyph { icon: device_icon(app, &d.address), size: 16 }
                    span { class: "unseen", "{d.name}: " }
                    match (d.state, d.battery) {
                        (DeviceState::Connected, Some(b)) => format!("{b} %"),
                        (DeviceState::Connected, None) => "On".into(),
                        (DeviceState::Searching, _) => "Searching".into(),
                        (DeviceState::Lost, _) => "Lost".into(),
                    }
                }
            }
            if away > 0 {
                span { class: "signal", Glyph { icon: Icon::Bluetooth, size: 16 } "{away} not found yet" }
            }
        }
    }
}

/// It is time to turn round, for as long as a note stays.
fn turns(state: &State) -> bool {
    state.notices.iter().any(|(t, n)| *n == Notice::TurnRound && state.live.moving_s - t < 25.0)
}

fn notice(n: &Notice, units: Units) -> Option<String> {
    Some(match n {
        Notice::Found(item, 1) => format!("+ {}", item_name(item)),
        Notice::Found(item, n) => format!("+ {n} {}", item_name(item)),
        Notice::Lost(item) => say!("Lost: {}", item_name(item)),
        Notice::Escaped => "You got away".into(),
        Notice::Caught => "They caught up".into(),
        Notice::Unseen => "Nobody saw how fast you were".into(),
        Notice::CalledOff => "They turned back. Mind the road.".into(),
        Notice::Codex(page) => {
            say!("New page: {}", library().codex.iter().find(|p| p.id == *page).map_or(page.as_str(), |p| &p.title))
        }
        Notice::TurnRound => "Turn round here".into(),
        Notice::Drink => "Time to drink".into(),
        Notice::Lap(n, meters, seconds) => say!("Lap {n}: {} in {}", units.distance_named(*meters), clock(*seconds)),
    })
}

/// What has just happened, such as a lap.
#[component]
fn News(state: State) -> Element {
    // Turning round has a sign of its own.
    let own = state.mission.is_none();
    let news: Vec<String> = state
        .notices
        .iter()
        .filter(|(t, n)| state.live.moving_s - t < 25.0 && !(own && *n == Notice::TurnRound))
        .filter_map(|n| notice(&n.1, state.units))
        .collect();
    if own && news.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: if own { "live-notes own" } else { "live-notes" }, "aria-live": "polite",
            for (i, text) in news.iter().enumerate() { span { key: "{i}-{text}", class: "note", "{text}" } }
        }
    }
}

#[component]
fn MissionPanel(mission: MissionState, line: Option<usize>, state: State) -> Element {
    let app = use_context::<App>();
    let units = state.units;
    if let Some(chase) = &mission.chase {
        // The bar is the lead over them.
        let lead = ((1.0 - chase.closeness) * 100.0).clamp(2.0, 100.0);
        return rsx! {
            div { class: "chase", role: "alert",
                h2 { span { "Go faster" } span { "{chase.left.ceil()} s" } }
                div { class: "track", i { style: "width:{lead:.0}%" } }
                p { "{units.height(f64::from(chase.gap))} ahead of them. Hold {units.rate(state.live.sport, Some(f64::from(chase.target)))} {units.rate_name(state.live.sport)} or quicker." }
                if state.live.pace.is_some() && app.profile.read().chase.steps {
                    p { "Quicker steps count too." }
                } else if state.live.heart.is_some() && app.profile.read().chase.heart {
                    p { "A higher pulse counts too." }
                }
            }
        };
    }
    if let Some(choice) = &mission.choice {
        let left = (choice.until_s - state.live.moving_s).max(0.0).ceil();
        let how = if crate::system::IS_PHONE {
            "Touch one, speed up for the first, or press your headset button once or twice."
        } else {
            "Touch one, or speed up for the first."
        };
        return rsx! {
            div { class: "live-story choice",
                p { b { "Which way? " } "{how} {left} s" }
                button { class: "button lamp", onclick: move |_| run::tell(app, Ask::Choose(0)), "{choice.options[0]}" }
                button { class: "button second", onclick: move |_| run::tell(app, Ask::Choose(1)), "{choice.options[1]}" }
            }
        };
    }
    if let Some(exercise) = &mission.exercise {
        let left = (exercise.until_s - state.live.moving_s).max(0.0).ceil();
        let e = paceborne_gym::find(&exercise.key);
        let next = mission.coming.as_deref().filter(|_| exercise.rest).and_then(paceborne_gym::find);
        return rsx! {
            div { class: "live-story",
                header { b { if let Some(e) = e { "{e.name}" } else if let Some(next) = next { "Next: {next.name}" } else if exercise.rest { "Take it easy" } else { "As the voice says" } } span { "{left} s" } }
                if let Some(e) = e.or(next) { div { class: "live-figure", super::daily::gym::figure::Figure { key: "{e.key}", exercise: e.key, height: 200 } } }
                div { class: "meter", i { style: "width:{100.0 - left / f64::from(exercise.seconds.max(1)) * 100.0:.0}%" } }
                button { class: "button second", onclick: move |_| run::tell(app, Ask::Skip), if exercise.rest { "Go on now" } else { "Leave it out" } }
            }
        };
    }
    let captions = app.profile.read().captions;
    let said = line.and_then(|i| mission.lines.get(i)).filter(|_| captions && mission.speaking).cloned();
    rsx! {
        div { class: "live-story",
            header { b { if mission.finished { "Mission finished" } else if mission.open { "On until you stop" } else { "Part {mission.scene.max(1)} of {mission.scenes}" } } span { "{mission.items} found" }
                if mission.speaking && !mission.finished {
                    button { class: "text-button", onclick: move |_| run::tell(app, Ask::Skip), "Skip this scene" }
                }
            }
            if !mission.open { div { class: "meter", i { style: "width:{mission.progress * 100.0:.0}%" } } }
            if let Some(e) = mission.coming.as_deref().and_then(paceborne_gym::find) {
                div { class: "live-figure", super::daily::gym::figure::Figure { key: "{e.key}", exercise: e.key, height: 160 } }
            }
            div { key: "{line:?}", class: "caption",
                if let Some((who, text)) = said {
                    b { "{library().person(&who).map_or(who.as_str(), |p| p.name.as_str())}" }
                    "{text}"
                } else if mission.speaking {
                    span { class: "muted", "Listening" }
                } else if let Some(next) = mission.then.as_ref().filter(|_| mission.finished) {
                    span { class: "muted", "\u{201c}{next}\u{201d} begins soon. Your own music until then." }
                } else if mission.finished && !state.live.sport.is_outdoor() && state.live.sport.rate() == Rate::None {
                    span { class: "muted", "The story is told. Finish whenever you like." }
                } else if mission.finished {
                    span { class: "muted", "The story is told. Run on for as long as you like." }
                } else {
                    span { class: "muted", "Your own music now. The story goes on by itself." }
                }
            }
            News { state }
        }
    }
}

#[component]
fn Controls(phase: Phase, ended: bool, parts: bool, lengths: Option<usize>, onlock: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let mut holding = use_signal(|| 0u32);
    let mut asking = use_signal(|| false);
    // In a workout the button ends the part and begins the next one.
    let lap = match (parts, lengths) {
        (true, _) => "Next part",
        (_, Some(_)) => "Length",
        _ => "Lap",
    };
    if ended {
        return rsx! {
            div { class: "push",
                p { class: "muted", style: "text-align:center;padding-bottom:.75rem", role: "status", "Saving. The last scene plays to its end." }
            }
        };
    }
    let paused = matches!(phase, Phase::Paused);
    let mut release = move || {
        if *holding.peek() % 2 == 1 {
            holding += 1;
        }
    };
    rsx! {
        div { class: "push live-bottom",
            // Wet fingers need something large.
            if let Some(n) = lengths {
                button { class: "button lamp full", style: "min-height:6rem;font-size:1.5rem;margin-bottom:1rem", disabled: paused, onclick: move |_| run::tell(app, Ask::Do(Command::Lap)), "Length done: {n}" }
            }
            div { class: "live-controls",
                button { class: "side", "aria-label": "{lap}", onclick: move |_| run::tell(app, Ask::Do(Command::Lap)), Glyph { icon: Icon::Lap, size: 28 } }
                button { class: "main", "aria-label": if paused { "Go on" } else { "Pause" },
                    onclick: move |_| run::tell(app, Ask::Do(if paused { Command::Resume } else { Command::Pause })),
                    Glyph { icon: if paused { Icon::Go } else { Icon::Pause }, size: 40 }
                }
                button {
                    class: if *holding.read() % 2 == 1 { "side stop holding" } else { "side stop" },
                    "aria-label": "Finish",
                    // A finger has to stay for a second, so that a sleeve ends nothing. A short touch asks.
                    onpointerdown: move |_| {
                        holding += 1;
                        let mine = *holding.peek();
                        spawn(async move {
                            tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
                            if *holding.peek() == mine {
                                holding += 1;
                                run::finish(app);
                            }
                        });
                    },
                    onpointerup: move |_| release(),
                    onpointerleave: move |_| release(),
                    onpointercancel: move |_| release(),
                    onclick: move |_| asking.set(true),
                    span { class: "fill" }
                    Glyph { icon: Icon::Stop, size: 28 }
                }
            }
            div { class: "control-names", "aria-hidden": "true",
                span { "{lap}" }
                span { if paused { "Go on" } else { "Pause" } }
                span { "Finish" }
            }
            div { class: "live-extra",
                button { class: "text-button", onclick: move |_| onlock.call(()), Glyph { icon: Icon::Lock, size: 18 } "Lock the screen" }
                if paused { button { class: "text-button", onclick: move |_| app.open(Screen::Values), "Choose the values" } }
            }
        }
        if *asking.read() {
            Sheet { title: "Finish now?", onclose: move |()| asking.set(false),
                p { class: "muted", "Next time you can also hold the button for a second." }
                button { class: "button lamp full", onclick: move |_| { asking.set(false); run::finish(app); }, "Finish and save" }
                button { class: "button second full", onclick: move |_| asking.set(false), "Keep recording" }
                button { class: "text-button tone-heart", onclick: move |_| { asking.set(false); run::discard(app); app.back(); }, "Throw it away" }
            }
        }
    }
}

/// Before the first word of the recording. The system can refuse to start one, and says so only
/// to itself.
#[component]
fn Waiting() -> Element {
    let app = use_context::<App>();
    let mut long = use_signal(|| false);
    use_future(move || async move {
        tokio::time::sleep(std::time::Duration::from_secs(12)).await;
        long.set(true);
    });
    rsx! {
        div { class: "live", style: "align-items:center;justify-content:center;text-align:center",
            p { class: "muted", role: "status",
                if long() { "The recording has not started. Go back and press Start again." } else { "Getting ready" }
            }
            button { class: "text-button", onclick: move |_| { app.back(); }, "Back" }
        }
    }
}
