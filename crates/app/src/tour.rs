// SPDX-License-Identifier: Apache-2.0
//! A tour through the app for the demo videos. It opens the real screens on made-up data and runs
//! a piece of a mission.

use crate::{
    model::{App, Screen},
    run::{self, Choice},
    screens::{daily, maps, training},
};
use dioxus::prelude::*;
use paceborne_core::Sport;
use paceborne_session::MissionPlan;
use paceborne_story::{chase::ChaseSettings, director::Plan as Length, library::library, Beat, Mission, When};
use paceborne_train::plan::Aim;
use std::time::Duration;

/// How long the race in the tour takes, in seconds.
const RACE: u32 = 20;

async fn hold(seconds: f64) {
    tokio::time::sleep(Duration::from_secs_f64(seconds)).await;
}

/// Moves the page down by a part of its height, slowly enough to follow.
fn scroll(screens: f64) {
    document::eval(&format!(
        "const page = document.scrollingElement;
         const main = document.getElementById('page');
         const by = {{ top: innerHeight * {screens}, behavior: 'smooth' }};
         (main && main.scrollHeight > main.clientHeight + 4 && getComputedStyle(main).overflowY !== 'visible' ? main : page).scrollBy(by);"
    ));
}

/// Waits until the map on the page has a picture, at most 15 seconds: slow computers draw it late.
async fn map() {
    let there = "let left = 60;
        const look = () => [...document.querySelectorAll('.map-sheet img')].some(i => i.complete && i.naturalWidth) || !left-- ? dioxus.send(true) : setTimeout(look, 250);
        setTimeout(look, 250);";
    let _ = document::eval(there).recv::<bool>().await;
}

/// The race of the third mission without the talk before it.
fn race() -> Option<Mission> {
    let mut mission = library().mission("s01m03")?.clone();
    let race = |b: &Beat| matches!(b, Beat::Chase { .. });
    let mut scene = mission.scenes.iter().find(|s| s.beats.iter().any(race))?.clone();
    let at = scene.beats.iter().position(race)?;
    scene.when = When::Start;
    scene.beats.drain(..at.saturating_sub(2));
    for beat in &mut scene.beats {
        if let Beat::Chase { seconds, .. } = beat {
            *seconds = RACE;
        }
    }
    mission.scenes = vec![scene];
    Some(mission)
}

/// A run with the race in it. True when it began.
fn start(app: App) -> bool {
    let Some(mission) = race() else { return false };
    let choice = Choice {
        sport: Sport::Run,
        mission: None,
        from_scene: 0,
        then: Vec::new(),
        radio: Vec::new(),
        length: None,
        goal: None,
        and_back: false,
        workout: None,
        hold: None,
    };
    let mut plan = run::plan(app, &choice);
    plan.mission = Some(MissionPlan {
        length: Length::Seconds(1200.0),
        chase: ChaseSettings { on: true, ..app.profile.peek().chase },
        flags: Default::default(),
        from_scene: 0,
        seed: 7,
        mission,
    });
    run::begin_plan(app, plan)
}

/// Waits until something is true of the run, at most so long.
async fn until(app: App, seconds: u32, what: impl Fn(&paceborne_tracker::Status) -> bool) {
    for _ in 0..seconds * 4 {
        if app.live.peek().as_ref().is_some_and(&what) {
            return;
        }
        hold(0.25).await;
    }
}

pub async fn play(app: App, training: training::Training) {
    let newest = app.activities.peek().iter().find(|a| a.sport == Sport::Run && a.summary.meters > 3000.0).cloned();
    let chased = |s: &paceborne_tracker::Status| s.state.mission.as_ref().is_some_and(|m| m.chase.is_some());
    // A slow computer can take many seconds to draw the first page.
    let drawn = "requestAnimationFrame(() => requestAnimationFrame(() => dioxus.send(true)));";
    let _ = document::eval(drawn).recv::<bool>().await;
    hold(4.5).await;
    scroll(0.6);
    hold(3.2).await;

    app.open(Screen::Story);
    hold(3.2).await;
    app.open(Screen::Mission("s01m03".into()));
    hold(3.0).await;
    if start(app) {
        until(app, 45, chased).await;
        until(app, RACE + 6, |s| !chased(s)).await;
        hold(3.6).await;
        app.open(Screen::Map(maps::Page::Live));
        map().await;
        hold(3.6).await;
        app.back();
        run::finish(app);
        hold(3.6).await;
    }

    if let Some(run) = newest {
        app.open(Screen::Activity(run.id.clone()));
        map().await;
        hold(3.6).await;
        scroll(0.75);
        hold(3.2).await;
        app.open(Screen::Map(maps::Page::Trace(run.id)));
        map().await;
        hold(3.6).await;
    }
    training::begin_earlier(training, Aim::Ten);
    app.open(Screen::Train);
    hold(3.0).await;
    app.open(Screen::Training(training::Page::Plan));
    hold(3.6).await;
    app.open(Screen::Training(training::Page::Fitness));
    hold(3.2).await;
    app.open(Screen::Health);
    hold(3.6).await;
    app.open(Screen::Sleep);
    hold(3.6).await;
    app.open(Screen::Daily(daily::Page::Readiness));
    hold(3.6).await;
    app.open(Screen::Daily(daily::Page::Food));
    hold(3.6).await;
    app.open(Screen::Story);
    hold(0.6).await;
    app.open(Screen::Base);
    hold(3.6).await;
    app.open(Screen::Health);
    hold(0.6).await;
    app.open(Screen::Daily(daily::Page::Coach));
    hold(5.0).await;
    app.open(Screen::Today);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_race_comes_soon() {
        let mission = race().unwrap();
        let beats = &mission.scenes[0].beats;
        let before = beats.iter().take_while(|b| !matches!(b, Beat::Chase { .. })).count();
        assert!((1..=2).contains(&before));
        assert!(beats.iter().any(|b| matches!(b, Beat::Chase { seconds: RACE, .. })));
    }
}
