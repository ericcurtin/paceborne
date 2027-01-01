// SPDX-License-Identifier: Apache-2.0
//! Starting a recording and following it.

use crate::{
    atlas::Atlas,
    model::{App, Screen},
    system,
};
use chrono::Timelike as _;
use dioxus::prelude::*;
use paceborne_core::{
    recorder::Settings,
    sport::Rate,
    workout::{Goal, Workout},
    Command, Phase, Sport,
};
use paceborne_session::{cues::Every, MissionPlan, Plan, Target};
use paceborne_story::{chase::ChaseSettings, director::Plan as Length, time_of_day};
use paceborne_tracker::{
    link::{now_ms, Ask, Link},
    Host, Launch, Status,
};
use std::{collections::BTreeSet, time::Duration};
use tokio::sync::Notify;

/// Wakes `follow`, which otherwise asks for nothing.
static STIR: Notify = Notify::const_new();

/// To be called when a recording may be there or the screen is seen again.
pub fn stir() {
    STIR.notify_one();
}

/// What was chosen on the start screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub sport: Sport,
    pub mission: Option<String>,
    pub from_scene: usize,
    /// Missions that follow it, each as long as the first.
    pub then: Vec<String>,
    /// Programmes of the radio for the rest of the run.
    pub radio: Vec<String>,
    /// How long the mission is.
    pub length: Option<Length>,
    /// Without a mission.
    pub goal: Option<Target>,
    /// Turn round at half of the goal.
    pub and_back: bool,
    pub workout: Option<Workout>,
    /// A pace or a pulse to keep to.
    pub hold: Option<Goal>,
}

impl Choice {
    /// Just go, without a goal.
    pub fn free(sport: Sport) -> Choice {
        Choice {
            sport,
            mission: None,
            from_scene: 0,
            then: Vec::new(),
            radio: Vec::new(),
            length: None,
            goal: None,
            and_back: false,
            workout: None,
            hold: None,
        }
    }
}

/// Sports on a machine that shows a speed, and those that go without positions.
pub fn by_hand(app: App, sport: Sport) -> bool {
    !uses_gps(app, sport) && sport != Sport::PoolSwim && sport.rate() != Rate::None
}

/// Outdoors, unless the user wants steps or a set pace instead.
pub fn uses_gps(app: App, sport: Sport) -> bool {
    sport.is_outdoor() && !app.profile.read().no_gps.contains(&sport)
}

/// The marks that a mission can ask about: what was done before, and the time of the day.
pub fn marks(app: App) -> BTreeSet<String> {
    let mut marks = app.story.peek().flags.clone();
    marks.insert(time_of_day(chrono::Local::now().hour()).into());
    marks
}

pub fn plan(app: App, choice: &Choice) -> Plan {
    let profile = app.profile.peek();
    let mission = |id: &str, from_scene| {
        let mission = crate::screens::builder::find(app, id)?;
        let length = choice.length.unwrap_or(Length::Seconds(f64::from(mission.minutes) * 60.0));
        Some(MissionPlan {
            length,
            // Intervals are hard enough without chases.
            chase: ChaseSettings { on: profile.chase.on && choice.workout.is_none(), ..profile.chase },
            flags: marks(app),
            from_scene,
            seed: now_ms() as u64,
            mission,
        })
    };
    let then = choice.then.iter().filter_map(|id| mission(id, 0)).collect();
    let own = |m: MissionPlan| MissionPlan { length: Length::Seconds(f64::from(m.mission.minutes) * 60.0), ..m };
    let radio = choice.radio.iter().filter_map(|id| mission(id, 0)).map(own).collect();
    let mission = choice.mission.as_deref().and_then(|id| mission(id, choice.from_scene));
    Plan {
        id: String::new(),
        settings: Settings {
            sport: choice.sport,
            auto_pause: profile.auto_pause && !profile.no_auto_pause.contains(&choice.sport),
            auto_lap: match profile.lap_every {
                Every::Long(n) if profile.auto_lap => Some(n * profile.units.long()),
                _ => None,
            },
            auto_lap_s: match profile.lap_every {
                Every::Minutes(n) if profile.auto_lap => Some(n * 60.0),
                _ => None,
            },
            gps: uses_gps(app, choice.sport),
            height_cm: profile.height_cm.unwrap_or(170.0),
            stride: profile.stride_for(choice.sport),
            pace: profile.by_hand.get(&choice.sport).filter(|_| by_hand(app, choice.sport)).map(|v| f64::from(*v)),
            // In a workout the same button ends a part.
            pool: Some(profile.pool_m)
                .filter(|m| *m > 0.0 && choice.sport == Sport::PoolSwim && choice.workout.is_none()),
        },
        units: profile.units,
        cues: profile.cues.clone(),
        body: profile.body(crate::model::year()),
        offset_min: system::offset_min(),
        goal: choice.goal.filter(|_| mission.is_none()),
        and_back: choice.and_back,
        mission,
        then,
        radio,
        workout: choice.workout.clone(),
        hold: choice.hold,
        gear: paceborne_diary::gear::usual(&app.store().borrow().kept().unwrap_or_default(), choice.sport)
            .map(|g| g.id.clone()),
        course: choice.sport.is_outdoor().then(|| consume_context::<Atlas>().book.course()).flatten(),
        // The slopes of a plan are those of running and walking.
        course_s: consume_context::<Atlas>().book.goal().filter(|_| choice.sport.is_run() || choice.sport.is_walk()),
        races: consume_context::<Atlas>().segments.races(choice.sport),
        crossings: crate::screens::crossings::crossings(app),
    }
}

/// The permissions that this recording still needs, with the reason for each.
pub fn missing(app: App, sport: Sport) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut out = Vec::new();
    if !system::IS_PHONE {
        return out;
    }
    let phone = app.phone.peek();
    if uses_gps(app, sport) && phone.gps && !system::has(system::LOCATION) {
        out.push((
            system::LOCATION,
            "Position",
            "To measure distance and pace and to draw your route. It is used only while you record and never leaves the phone.",
        ));
    }
    if sport.has_steps() && phone.steps && (system::IS_IPHONE || phone.android >= 29) && !system::has(system::STEPS) {
        out.push((
            system::STEPS,
            "Physical activity",
            if system::IS_ANDROID {
                "To count your steps all day. During a run they carry the distance through tunnels, under trees and on a treadmill."
            } else {
                "To count steps. They carry the distance through tunnels, under trees and on a treadmill."
            },
        ));
    }
    if phone.android >= 33 && !system::has(system::NOTIFY) {
        out.push((
            system::NOTIFY,
            "Notifications",
            "To show time and distance on the lock screen, with a pause button.",
        ));
    }
    out
}

/// One touch, from the first page or from outside of the app: the last sport, after a countdown. During a
/// recording it leads back to it. Only a touch ever leads here.
pub fn quick(mut app: App) {
    if is_on(&app.live.peek()) || adopt(app) {
        return app.open(Screen::Live);
    }
    if app.profile.peek().welcomed {
        app.starting.set(Some(std::time::Instant::now()));
    }
}

/// Finds a recording that is on and that this screen does not know yet.
fn adopt(mut app: App) -> bool {
    if !system::IS_ANDROID || !is_waiting(app) {
        return false;
    }
    let link = there(app);
    let Some(status) = link.ask(&Ask::Status) else { return false };
    app.live.set(Some(status));
    join(app, link);
    true
}

/// A recording that was cut off is saved before the next one takes its place.
fn clear(app: App) -> bool {
    if !is_waiting(app) {
        return true;
    }
    match Host::save_left(&app.dir()) {
        Ok(saved) => {
            if saved.is_some() {
                app.reload();
                app.say("The recording that was cut off is saved.");
            }
            true
        }
        Err(_) => {
            app.warn("The recording that was cut off could not be saved. Is the storage full?");
            false
        }
    }
}

pub fn begin(app: App, choice: &Choice) {
    let sport = choice.sport;
    let mission = choice.mission.as_deref().and_then(|id| crate::screens::builder::find(app, id));
    // Exercises in the kitchen do not choose the sport of the next run.
    if mission.is_none_or(|m| m.kind != paceborne_story::Kind::Home) {
        app.set(|p| p.last_sport = sport);
    }
    begin_plan(app, plan(app, choice));
}

/// True when the recording began.
pub fn begin_plan(mut app: App, plan: Plan) -> bool {
    if adopt(app) {
        app.open(Screen::Live);
        return false;
    }
    if !clear(app) {
        return false;
    }
    let sample = *app.sample.peek();
    let link = if system::IS_ANDROID && !sample {
        let profile = app.profile.peek();
        let launch = Launch {
            plan,
            devices: profile.sensors.clone(),
            other_sound: profile.other_sound,
            headset: profile.headset,
            plain: profile.plain_notices,
            share_heart: profile.share_heart,
        };
        if launch.write(&app.dir()).is_err() {
            app.warn("The recording could not start. Is the storage full?");
            return false;
        }
        system::act("begin");
        there(app)
    } else {
        let dir = if sample {
            if system::IS_ANDROID {
                // Android has no folder that every app may write to.
                let dir = app.dir().join("sample-run");
                let _ = std::fs::remove_dir_all(&dir);
                dir
            } else {
                std::env::temp_dir().join(format!("paceborne-sample-{}", std::process::id()))
            }
        } else {
            app.dir()
        };
        #[cfg(target_os = "ios")]
        crate::ios::choose(&app.profile.peek());
        match crate::sim::start(&dir, plan, &app.profile.peek().sensors, sample) {
            Ok(host) => {
                if sample {
                    // The recording lives in a folder of its own, the voices do not.
                    paceborne_tracker::packs(&app.dir()).into_iter().for_each(|pack| host.add_voices(pack));
                    host.files_from(&app.dir());
                }
                crate::sending::serve(&app.dir(), &host);
                Link::Here(host)
            }
            Err(_) => {
                app.warn("The recording could not start. Is the storage full?");
                return false;
            }
        }
    };
    app.live.set(None);
    join(app, link);
    app.open(Screen::Live);
    true
}

fn join(mut app: App, link: Link) {
    app.link.set(Some(link));
    stir();
}

fn there(app: App) -> Link {
    Link::There(app.dir().join("run.sock"))
}

pub fn tell(mut app: App, ask: Ask) {
    let link = app.link.peek().clone();
    if let Some(status) = link.and_then(|l| l.ask(&ask)) {
        app.live.set(Some(status));
    }
}

/// Throws the recording away. From this moment on nothing in the app speaks of it.
pub fn discard(mut app: App) {
    let link = app.link.peek().clone();
    let heard = link.is_some_and(|l| (0..2).any(|_| l.ask(&Ask::Discard).is_some()));
    app.link.set(None);
    app.live.set(None);
    if !heard && !*app.sample.peek() && Host::discard_left(&app.dir()).is_err() {
        app.warn("The recording could not be deleted.");
    }
    app.reload();
}

/// Goes on with a run after the system ended its process, or after the phone was switched off.
pub fn resume(app: App) {
    if system::IS_ANDROID {
        system::act("resume");
        join(app, there(app));
    } else if let Ok(Some(host)) = Host::resume(&app.dir()) {
        #[cfg(target_os = "ios")]
        crate::ios::choose(&app.profile.peek());
        join(app, Link::Here(crate::sim::run(host, &app.profile.peek().sensors, false)));
    }
}

pub fn is_waiting(app: App) -> bool {
    !*app.sample.peek() && app.link.peek().is_none() && Host::is_waiting(&app.dir())
}

/// Looks at the run about once a second while somebody can see it.
pub async fn follow(mut app: App) {
    if system::IS_ANDROID && !*app.sample.peek() && Host::is_waiting(&app.dir()) {
        let link = there(app);
        // Somebody who opens the app during a run wants to see the run.
        if let Some(status) = link.ask(&Ask::Status) {
            app.live.set(Some(status));
            app.open(Screen::Live);
        }
        app.link.set(Some(link));
    }
    let mut silent = 0;
    loop {
        if !*app.awake.peek() || app.link.peek().is_none() {
            silent = 0;
            STIR.notified().await;
            continue;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        let Some(link) = app.link.peek().clone() else { continue };
        let closed = link.is_closed();
        // The socket answers at once, but a busy phone may take its time.
        let status = tokio::task::spawn_blocking(move || link.ask(&Ask::Status)).await.ok().flatten();
        // Thrown away while the answer was on its way.
        if app.link.peek().is_none() {
            continue;
        }
        match status {
            Some(status) => {
                silent = 0;
                let ended = status.state.live.phase == Phase::Finished;
                let saved = status.saved.clone().filter(|_| ended);
                if app.live.peek().as_ref() != Some(&status) {
                    app.live.set(Some(status));
                }
                if let Some(id) = saved {
                    show_result(app, &id);
                }
                // What the story gained is saved after its last words.
                if closed {
                    app.link.set(None);
                    app.live.set(None);
                    app.reload();
                }
            }
            None => {
                silent += 1;
                // The service has closed after the last words of the story.
                if silent >= 6 {
                    app.link.set(None);
                    app.live.set(None);
                    app.reload();
                    silent = 0;
                }
            }
        }
    }
}

/// From the live screen to the finished activity, once.
fn show_result(app: App, id: &str) {
    if app.screen() != Screen::Live {
        if app.activity(id).is_none() {
            app.reload();
        }
        return;
    }
    if *app.sample.peek() {
        if let Some(Link::Here(host)) = &*app.link.peek() {
            let recording = host.recording();
            let _ = app.store().borrow_mut().save_recording(&recording, chrono::Utc::now().timestamp_millis());
        }
    }
    app.reload();
    let mut path = app.path;
    path.write().retain(|s| !matches!(s, Screen::Start(_)));
    let mut fresh = app.fresh;
    fresh.set(Some(id.into()));
    app.replace(Screen::Activity(id.into()));
}

pub fn finish(app: App) {
    tell(app, Ask::Do(Command::Finish));
}

/// True while a run is on, also when it rests.
pub fn is_on(status: &Option<Status>) -> bool {
    status.as_ref().is_some_and(|s| matches!(s.state.live.phase, Phase::Running | Phase::Resting | Phase::Paused))
}
