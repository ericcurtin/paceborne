// SPDX-License-Identifier: Apache-2.0
//! A made-up person for the sample mode, and the clock of a run in this process.

use crate::{
    screens::daily::settings::{Settings, Tale},
    town,
};
use paceborne_core::{filter::Fix, geo::Pos, track::Activity, Command, Input, Phase, Sport};
use paceborne_diary::rhythm;
use paceborne_drive::{
    challenges::Taken,
    goals::{Every, Goal},
    What,
};
use paceborne_formats::{course::Course, noted::Rhythm};
use paceborne_health::{
    connect::Batch,
    sleep::{
        alarm, phone,
        session::{Part, Rang, Room},
        snore,
    },
    Kind, Sleep, Stage, StageKind,
};
use paceborne_session::Plan;
use paceborne_store::{
    profile::{Sensor, Sex},
    MissionProgress, Profile, Store, StoreError, StoryProgress,
};
use paceborne_tracker::{link::now_ms, Host, Order};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

const DAY: i64 = 86_400_000;

/// Half a year of a made-up person called Robin.
pub fn fill(store: &mut Store) -> Result<(), StoreError> {
    let midnight = crate::model::midnight(crate::model::today());
    store.put(
        "profile",
        &Profile {
            welcomed: true,
            name: "Robin".into(),
            birth_year: Some(paceborne_sample::BORN),
            sex: Sex::Woman,
            max_heart: Some(182),
            height_cm: Some(paceborne_sample::HEIGHT_CM as f32),
            weight_kg: Some(72.0),
            health_daily: true,
            ..Profile::default()
        },
    )?;
    let end = crate::model::today();
    let recent = paceborne_train::sample::history(3, end).filter(|(a, _)| a.start_ms > midnight - 190 * DAY);
    let mut newest = None;
    for (a, mut points) in recent.filter(|(a, _)| a.start_ms < now_ms() - 3 * 3_600_000) {
        // The same streets as in the rest of the sample mode.
        town::lay(&mut points, (a.start_ms / DAY % 97) as f64 * 0.7);
        store.save(&a, Some(&points))?;
        newest = Some(a).filter(|a| a.sport == Sport::Run).or(newest);
    }
    if let Some(run) = newest {
        store.save(&Activity { name: "The Last of the Oil".into(), ..run }, None)?;
    }
    let mut story = StoryProgress { escaped: 5, caught: 2, ..StoryProgress::default() };
    for (n, id) in ["s01m01", "s01m02", "s01m03"].into_iter().enumerate() {
        let done = MissionProgress { times: 1, last_ms: midnight - (n as i64 * 4) * DAY, next_scene: 0 };
        story.missions.insert(id.into(), done);
    }
    for (item, n) in
        [("lamp-oil", 5), ("tins", 7), ("timber", 4), ("rope", 2), ("copper", 4), ("batteries", 1), ("books", 2)]
    {
        story.base.items.insert(item.into(), n);
    }
    story.base.built.insert("lamp".into(), 1);
    story.base.built.insert("kitchen".into(), 1);
    story.codex.extend(["drift".into(), "low-harrow".into()]);
    store.put("story", &story)?;
    daily(store)
}

/// Half a year of health, diary and workouts.
fn daily(store: &mut Store) -> Result<(), StoreError> {
    let now = now_ms();
    let sample = paceborne_sample::Sample::new(now, crate::system::offset_min());
    // The heart rate of every minute is much and nothing looks at more than six weeks of it.
    let keep = now - 43 * DAY;
    let readings = sample.readings.into_iter().filter(|r| r.kind != Kind::Heart || r.start_ms > keep).collect();
    let mut sleeps = sample.sleeps;
    sleeps.sort_by_key(|s| s.start_ms);
    let from = sleeps.len().saturating_sub(6);
    for (n, sleep) in sleeps[from..].iter_mut().enumerate() {
        store.keep(&bedroom(sleep, n))?;
        // One night without the tracker.
        if n == 3 {
            guess(sleep);
        }
    }
    store.save_batch(&Batch { readings, sleeps, ..Batch::default() })?;
    for e in &sample.entries {
        store.save_entry(e)?;
    }
    store.keep(&trace(now - 2 * DAY))?;
    store.keep(&trace(now - 31 * DAY))?;
    store.keep(&fast(now - 9 * DAY))?;
    for m in &sample.medicines {
        store.keep(m)?;
    }
    for r in &sample.records {
        store.keep(r)?;
    }
    for f in &sample.foods {
        store.keep(f)?;
    }
    for l in &sample.logs {
        store.keep(l)?;
    }
    let taken = |key: &str, days: u64| Taken { key: key.into(), from: crate::model::today() - chrono::Days::new(days) };
    let goal = |what, every, target| Goal { what, every, target };
    let settings = Settings {
        goals: vec![
            goal(What::Steps, Every::Day, 8000.0),
            goal(What::Activities, Every::Week, 3.0),
            goal(What::Calm, Every::Week, 30.0),
        ],
        challenges: vec![taken("month-distance", 12), taken("push-up:12", 5)],
        won: vec![taken("water", 40)],
        journey: Some(taken("pass", 9)),
        tale: Some(Tale { from: crate::model::today() - chrono::Days::new(5), read: 3 }),
        cycle: paceborne_diary::cycle::Mode::Natural,
        ..Settings::default()
    };
    store.put(crate::screens::daily::data::KEY, &settings)
}

/// Thirty seconds of a calm heart as a watch would draw them.
fn trace(at_ms: i64) -> rhythm::Trace {
    const HERTZ: f64 = 128.0;
    // Where in the beat each wave stands, how wide it is and how high.
    const WAVES: [(f64, f64, f64); 5] = [
        (0.18, 0.022, 110.0),
        (0.315, 0.007, -90.0),
        (0.34, 0.010, 1050.0),
        (0.367, 0.008, -210.0),
        (0.60, 0.045, 260.0),
    ];
    let mut uv = vec![0.0; 3840];
    let mut from = 0.1;
    for beat in 0..40 {
        for (at, wide, high) in WAVES {
            let middle = from + at;
            let first = ((middle - 4.0 * wide) * HERTZ).max(0.0) as usize;
            let last = (((middle + 4.0 * wide) * HERTZ) as usize).min(uv.len());
            for (i, v) in uv.iter_mut().enumerate().take(last).skip(first) {
                *v += high * (-((i as f64 / HERTZ - middle) / wide).powi(2) / 2.0).exp();
            }
        }
        // The breath makes the beats a little quicker and slower.
        from += 0.93 + 0.05 * (f64::from(beat) * 1.3).sin();
    }
    let still = |i: usize| 25.0 * (i as f64 / 410.0).sin() + 6.0 * (i as f64 * 2.4).sin();
    rhythm::Trace {
        id: format!("sample-trace-{at_ms}"),
        at_ms,
        offset_min: crate::system::offset_min(),
        class: "Sinus rhythm".into(),
        device: "Watch".into(),
        hertz: HERTZ,
        uv: uv.iter().enumerate().map(|(i, v)| (v + still(i)) as i16).collect(),
    }
}

fn fast(at_ms: i64) -> rhythm::Notice {
    rhythm::Notice {
        id: format!("sample-notice-{at_ms}"),
        at_ms,
        offset_min: crate::system::offset_min(),
        what: Rhythm::High,
        origin: "Watch".into(),
    }
}

/// What a phone beside the bed would have found in this night.
fn bedroom(sleep: &Sleep, n: usize) -> Room {
    const MIN: i64 = 60_000;
    let start_ms = sleep.start_ms - 12 * MIN;
    let wave = |i: i64, k: f64| ((i as f64 * k + n as f64 * 2.3).sin() + 1.0) / 2.0;
    let parts: Vec<Part> = (0..(sleep.end_ms - start_ms) / (10 * MIN))
        .map(|i| {
            let evening = if i == 0 { 9.0 } else { 0.1 };
            let noise = 24.0 + 5.0 * wave(i, 0.9) + if i % 11 == 4 { 7.0 } else { 0.0 };
            Part {
                from_ms: start_ms + i * 10 * MIN,
                lux: Some((evening + 0.4 * wave(i, 0.3)) as f32),
                noise: Some(noise as f32),
                peak: Some((noise + 8.0 + 9.0 * wave(i, 2.1)) as f32),
            }
        })
        .collect();
    let episodes: Vec<snore::Episode> = (0..(n as i64 * 5 + 2) % 4)
        .map(|k| {
            let from_ms = sleep.start_ms + (55 + 105 * k) * MIN;
            snore::Episode { from_ms, to_ms: from_ms + (6 + 7 * k) * MIN, snores: 70 + 80 * k as u32 }
        })
        .collect();
    let snoring_min = episodes.iter().map(|e| (e.to_ms - e.from_ms) as f64 / MIN as f64).sum();
    let why = if n % 2 == 1 { alarm::Why::Light } else { alarm::Why::Time };
    let early = if why == alarm::Why::Light { 11 } else { 0 };
    Room {
        id: format!("night-{start_ms}"),
        start_ms,
        end_ms: sleep.end_ms,
        offset_min: sleep.offset_min,
        lux: Some(0.3),
        noise: Some(28.0 + n as f32),
        peak: parts.iter().filter_map(|p| p.peak).reduce(f32::max),
        parts,
        snoring: Some(snore::Night {
            loudest: if episodes.is_empty() { 0.0 } else { 19.0 },
            episodes,
            snoring_min,
            measured_min: (sleep.end_ms - start_ms) as f64 / MIN as f64,
            other: 14,
        }),
        wanted_ms: Some(sleep.end_ms + early * MIN),
        rang: Some(Rang { at_ms: sleep.end_ms, why }),
        no_sleep: None,
    }
}

/// Turns the night of a tracker into what a phone can tell: asleep or not.
fn guess(sleep: &mut Sleep) {
    let mut stages: Vec<Stage> = Vec::new();
    for s in &sleep.stages {
        let kind = if s.kind == StageKind::Awake { StageKind::Awake } else { StageKind::Asleep };
        match stages.last_mut() {
            Some(last) if last.kind == kind => last.to_ms = s.to_ms,
            _ => stages.push(Stage { kind, ..*s }),
        }
    }
    sleep.stages = stages;
    sleep.origin = phone::ORIGIN.into();
}

/// Starts a run in this process. In the sample mode somebody made up runs it.
pub fn start(dir: &Path, plan: Plan, sensors: &[Sensor], sample: bool) -> std::io::Result<Arc<Host>> {
    std::fs::create_dir_all(dir)?;
    let ms = now_ms();
    let host = Host::begin(dir, plan, ms)?;
    host.command(ms, Command::Start);
    Ok(run(host, sensors, sample))
}

/// A place on a route, and its height. At the end it begins again.
fn along(course: &Course, meters: f64) -> (Pos, f64) {
    let p = &course.places;
    let at = meters.rem_euclid(course.meters().max(1.0));
    let i = p.partition_point(|p| p.dist <= at).clamp(1, p.len() - 1);
    let (a, b) = (&p[i - 1], &p[i]);
    let part = ((at - a.dist) / (b.dist - a.dist).max(1e-6)).clamp(0.0, 1.0);
    let (east, north) = b.pos.flat(a.pos);
    (Pos::from_flat(a.pos, (east * part, north * part)), f64::from(a.alt.unwrap_or(20.0)))
}

/// Metres beside the route: the made-up runner misses a turn once and comes back.
fn astray(meters: f64) -> f64 {
    let (from, to) = (250.0, 450.0);
    (meters - from).min(to - meters).clamp(0.0, 70.0)
}

/// How many seconds of a sample run go by in one second. For a look at a whole run in a few minutes, without sound.
fn haste(sample: bool) -> u32 {
    let given = std::env::var("PACEBORNE_HASTE").ok().filter(|_| sample).and_then(|n| n.parse().ok());
    given.unwrap_or(1).clamp(1, 60)
}

/// The second hand of a run in this process.
pub fn run(host: Host, sensors: &[Sensor], sample: bool) -> Arc<Host> {
    let host = Arc::new(host);
    let course = host.course().filter(|c| sample && c.places.len() > 1);
    let given = host.clone();
    let connected = (!sample).then(|| crate::desktop::sensors(&host, sensors));
    #[cfg(target_os = "ios")]
    let connected = (connected, (!sample).then(|| crate::ios::sensors(&host)));
    let _ = std::thread::Builder::new().name("track".into()).spawn(move || {
        let mut meters = 0.0;
        // Whether something is behind the runner now, and how often it was. Every third time it is too fast.
        let (mut behind, mut chases) = (false, 0);
        let way = town::loop_for(5000.0, false);
        let haste = haste(sample);
        let (begun, mut next) = (now_ms(), Instant::now());
        let mixer = given.clone();
        let sound = paceborne_desk::sound::Sound::new(Arc::new(move |out| mixer.fill(out)));
        let mut unheard = vec![0; if haste > 1 { 96_000 } else { 0 }];
        let _connected = connected;
        #[cfg(target_os = "ios")]
        let (mut heard, mut shown) = (false, crate::shown::Shown::default());
        loop {
            next += Duration::from_secs(1) / haste;
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            let mut ms = now_ms();
            if haste > 1 {
                ms += (ms - begun) * i64::from(haste - 1);
                given.fill(&mut unheard);
            }
            let status = given.status();
            if sample && status.state.live.phase != Phase::Paused {
                let walks = status.state.live.sport.is_walk();
                let chased = status.state.mission.as_ref().is_some_and(|m| m.chase.is_some());
                chases += u32::from(chased && !behind);
                behind = chased;
                let quick = chased && chases % 3 != 0;
                let speed = if walks { 1.4 } else { 2.8 } * if quick { 1.22 } else { 1.0 };
                meters += speed;
                let (pos, alt) = match &course {
                    Some(course) => {
                        let (pos, alt) = along(course, meters);
                        let ahead = along(course, meters + 5.0).0;
                        (pos.moved(pos.bearing(ahead) + 90.0, astray(meters)), alt)
                    }
                    None => town::walk(meters, way, 0.4),
                };
                given.sensor(
                    ms,
                    Input::Fix(Fix { pos, alt: Some(alt as f32), accuracy: 4.0, speed: Some(speed as f32) }),
                );
                let more = u32::from(quick && meters as u64 % 4 == 0);
                given.sensor(ms, Input::Steps(if walks { 2 } else { 3 } + more));
                given.sensor(ms, Input::Pressure((1013.25 * (1.0 - alt / 44_330.77).powf(5.2559)) as f32));
                given.sensor(ms, Input::Heart(if quick { 162 } else { 138 + (meters / 90.0).sin() as u8 }));
            }
            let orders = given.tick(ms);
            #[cfg(target_os = "ios")]
            {
                crate::ios::sound(&mut heard, given.wants_sound());
                crate::ios::show(&mut shown, &given, ms);
            }
            sound.want(haste == 1 && given.wants_sound());
            for order in &orders {
                if let Order::Write { address, number, bytes } = order {
                    crate::desktop::write(address.clone(), *number, bytes.clone());
                }
            }
            if orders.contains(&Order::Close) {
                #[cfg(target_os = "ios")]
                paceborne_apple::outside::end();
                break;
            }
        }
    });
    host
}
