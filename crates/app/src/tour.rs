// SPDX-License-Identifier: Apache-2.0
//! A tour through the app for the demo videos. It opens the real screens on made-up data and runs
//! a piece of an interval run.

use crate::{
    model::{App, Screen},
    run::{self, Choice},
    screens::{daily, maps, training},
};
use dioxus::prelude::*;
use paceborne_core::{
    workout::{Length, Workout},
    Sport,
};
use paceborne_train::plan::Aim;
use std::time::Duration;

/// How long the run in the tour takes, in seconds.
const RUN: f64 = 42.0;

/// So short that a hard part is in it.
fn intervals() -> Workout {
    Workout::intervals("Fast minutes", 12.0, 3, Length::Seconds(60.0), Length::Seconds(60.0), 300.0)
}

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

pub async fn play(app: App, training: training::Training) {
    let newest = app.activities.peek().iter().find(|a| a.sport == Sport::Run && a.summary.meters > 3000.0).cloned();
    // A slow computer can take many seconds to draw the first page.
    let drawn = "requestAnimationFrame(() => requestAnimationFrame(() => dioxus.send(true)));";
    let _ = document::eval(drawn).recv::<bool>().await;
    hold(4.5).await;
    scroll(0.6);
    hold(3.2).await;

    app.open(Screen::Map(maps::Page::Routes));
    hold(3.6).await;
    run::begin(app, &Choice { workout: Some(intervals()), ..Choice::free(Sport::Run) });
    hold(RUN).await;
    app.open(Screen::Map(maps::Page::Live));
    map().await;
    hold(3.6).await;
    app.back();
    run::finish(app);
    hold(3.6).await;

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
    app.open(Screen::Daily(daily::Page::Coach));
    hold(5.0).await;
    app.open(Screen::Today);
}
