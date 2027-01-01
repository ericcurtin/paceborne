// SPDX-License-Identifier: Apache-2.0
//! Everything about the daily health that is worked out from the database, all at once and away from
//! the drawing of the screen.

use super::{past::Past, settings::Settings};
use crate::model::midnight;
use chrono::{Days, NaiveDate, Timelike as _};
use paceborne_core::{Activity, Point};
use paceborne_diary::{food::Food, food::Recipe, medicine::Medicine, record::Record, Entry};
use paceborne_drive::{reminders::Kind as Reminders, Facts, What};
use paceborne_gym::{log::Log, programme::Taken, workout::Workout};
use paceborne_health::{
    active::{self, Active, Exercise},
    energy,
    found::{found as unrecorded_in, Found as Unrecorded},
    limits::{self, Beyond},
    readiness::{readiness, together, Inputs, Together},
    sleep::{
        self,
        need::{self, Need},
        regular,
        rhythm::{self, Bedtime, Chronotype},
        session::Room,
        Night,
    },
    stress::{self, Tension},
    Figure, History, Kind, Numbers, Reading, Score, Sleep, Span,
};
use paceborne_store::{profile::Sex, Profile, Store, StoryProgress};
use paceborne_train::{
    effort,
    fitness::Loads,
    totals,
    zones::{intensity_minutes, intensity_minutes_by_sport, IntensityMinutes},
    Athlete,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The days that are read. The values of the last three months need four weeks before them.
pub const DAYS: u64 = 120;
/// The heart rate of every minute is much, so it goes back six weeks only.
pub(super) const HEART_DAYS: u64 = 42;

/// What goes in, apart from the database.
#[derive(Clone)]
pub struct Given {
    pub profile: Profile,
    pub activities: Vec<Activity>,
    pub story: StoryProgress,
    pub now_ms: i64,
    pub offset_min: i32,
}

/// What somebody wrote down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diary {
    /// Oldest first.
    pub entries: Vec<Entry>,
    pub medicines: Vec<Medicine>,
    pub records: Vec<Record>,
    pub foods: Vec<Food>,
    pub recipes: Vec<Recipe>,
    pub logs: Vec<Log>,
    pub workouts: Vec<Workout>,
    pub taken: Vec<Taken>,
    /// Nights beside the phone, oldest first.
    pub rooms: Vec<Room>,
}

pub struct Known {
    pub today: NaiveDate,
    /// Minutes since midnight.
    pub minute: u32,
    pub histories: BTreeMap<Kind, History>,
    pub nights: Vec<Night>,
    pub naps: Vec<Sleep>,
    pub need: Need,
    pub sleep_scores: BTreeMap<NaiveDate, Score>,
    pub debt: Figure,
    pub regular: Figure,
    pub spread: Option<f64>,
    pub chronotype: Chronotype,
    pub bedtime: Bedtime,
    pub readiness: BTreeMap<NaiveDate, Score>,
    pub together: BTreeMap<NaiveDate, Together>,
    pub tension: BTreeMap<NaiveDate, Tension>,
    pub active: BTreeMap<NaiveDate, Active>,
    /// Steps in each hour of a day.
    pub hours: BTreeMap<NaiveDate, Vec<f64>>,
    pub energy: energy::Day,
    pub step_goal: Figure,
    pub loads: Loads,
    pub facts: Facts,
    /// Changes when the days before those read here have other values.
    pub past: u64,
    pub trainings: Vec<(NaiveDate, u32)>,
    /// Walks and runs of the last days that nobody recorded.
    pub unrecorded: Vec<Unrecorded>,
    /// The last time today with a heart rate beyond the own limits.
    pub beyond: Option<Beyond>,
}

pub fn body(p: &Profile, today: NaiveDate) -> energy::Body {
    use chrono::Datelike as _;
    energy::Body {
        weight_kg: p.weight_kg.map(f64::from),
        height_cm: p.height_cm.map(f64::from),
        step_cm: p.walking_step_cm(),
        age: p.birth_year.map(|y| f64::from(today.year() - y)).filter(|a| (5.0..115.0).contains(a)),
        male: match p.sex {
            Sex::Man => Some(1.0),
            Sex::Woman => Some(0.0),
            Sex::Unsaid => None,
        },
    }
}

/// What somebody wrote down counts before every tracker.
pub(super) fn trusted(settings: &Settings, general: &[String]) -> Vec<String> {
    use super::{night::OWN, sources::SLEEP};
    let order = settings.order.get(SLEEP).map_or(general, Vec::as_slice);
    std::iter::once(OWN.to_string()).chain(order.iter().filter(|o| *o != OWN).cloned()).collect()
}

pub(super) fn athlete(profile: &Profile, body: &energy::Body, rest_heart: Option<f64>) -> Athlete {
    Athlete {
        age: body.age,
        male: body.male.unwrap_or(0.5),
        weight_kg: body.weight_kg,
        rest_heart,
        max_heart: profile.max_heart.map(f64::from),
        ..Athlete::default()
    }
}

pub(super) fn minutes(who: &Athlete, a: &Activity, points: &[Point]) -> IntensityMinutes {
    if points.is_empty() {
        intensity_minutes_by_sport(a.sport, a.summary.moving_s, a.summary.avg_speed)
    } else {
        intensity_minutes(who, a.sport, points)
    }
}

pub(super) fn exercise(a: &Activity, minutes: IntensityMinutes) -> Exercise {
    Exercise {
        from_ms: a.start_ms,
        to_ms: a.start_ms + (a.summary.elapsed_s.max(a.summary.moving_s) * 1000.0) as i64,
        minutes,
        origin: if a.source.is_empty() { "paceborne".into() } else { a.source.clone() },
    }
}

/// What was found in the points of an activity, kept so that they are read once.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Found {
    stamp: String,
    effort: Option<f64>,
    minutes: IntensityMinutes,
}

fn found(store: &Store, given: &Given, who: &Athlete, first: NaiveDate) -> BTreeMap<String, Found> {
    const KEY: &str = "daily-efforts";
    let mut old: BTreeMap<String, Found> = store.get(KEY).unwrap_or_default();
    let mut new = false;
    let mut out = BTreeMap::new();
    for a in given.activities.iter().filter(|a| paceborne_train::day_of(a) >= first) {
        let stamp = format!(
            "1.{:?}.{:.0}.{}.{:.0}.{:.0}",
            a.sport,
            a.summary.moving_s,
            a.felt.unwrap_or(0),
            who.rest_heart.unwrap_or(0.0) / 3.0,
            who.max_heart.unwrap_or(0.0),
        );
        let kept = old.remove(&a.id).filter(|f| f.stamp == stamp);
        let one = kept.unwrap_or_else(|| {
            new = true;
            let points = store.points(&a.id).unwrap_or_default();
            let minutes = minutes(who, a, &points);
            let effort = effort::score(who, a.sport, a.summary.moving_s, a.felt, &points).map(|e| e.score);
            Found { stamp, effort, minutes }
        });
        out.insert(a.id.clone(), one);
    }
    if new {
        let _ = store.put(KEY, &out);
    }
    out
}

/// The part of the readings that can touch a time. They are sorted by their start.
pub(super) fn within(all: &[Reading], from: i64, to: i64) -> &[Reading] {
    const LONGEST: i64 = 3 * 3_600_000;
    let a = all.partition_point(|r| r.start_ms < from - LONGEST);
    let b = all.partition_point(|r| r.start_ms < to);
    &all[a..b.max(a)]
}

impl Diary {
    pub fn read(store: &Store, today: NaiveDate) -> Diary {
        let mut entries = store.entries(&[], today - Days::new(730), today + Days::new(1)).unwrap_or_default();
        entries.sort_by_key(|e| e.at_ms);
        let mut logs: Vec<Log> = store.kept().unwrap_or_default();
        logs.sort_by_key(|l| l.start_ms);
        let mut rooms: Vec<Room> = store.kept().unwrap_or_default();
        rooms.sort_by_key(|r| r.start_ms);
        Diary {
            entries,
            medicines: store.kept().unwrap_or_default(),
            records: store.kept().unwrap_or_default(),
            foods: store.kept().unwrap_or_default(),
            recipes: store.kept().unwrap_or_default(),
            logs,
            workouts: store.kept().unwrap_or_default(),
            taken: store.kept().unwrap_or_default(),
            rooms,
        }
    }
}

impl Known {
    pub fn new(store: &Store, given: &Given, settings: &Settings, diary: &Diary) -> Known {
        let today = paceborne_train::day_at(given.now_ms, given.offset_min);
        let clock = crate::model::local(given.now_ms, given.offset_min);
        let minute = clock.hour() * 60 + clock.minute();
        let general = &given.profile.origins;
        let order = |key: &str| settings.order.get(key).unwrap_or(general);
        let first = today - Days::new(DAYS - 1);
        // Midnight by the clock of the place, also when the clock was changed since.
        let spans: Vec<Span> = first
            .iter_days()
            .take(DAYS as usize)
            .map(|day| Span { day, from_ms: midnight(day), to_ms: midnight(day + Days::new(1)) })
            .collect();
        let (from, to) = (spans[0].from_ms, spans[spans.len() - 1].to_ms);
        let heart_spans = &spans[(DAYS - HEART_DAYS) as usize..];

        let read = |kind: Kind, from: i64| {
            let mut all = store.readings_of(kind, from, to).unwrap_or_default();
            all.sort_by_key(|r| r.start_ms);
            all
        };
        let steps = read(Kind::Steps, from);
        let heart = read(Kind::Heart, heart_spans[0].from_ms);
        let mut histories: BTreeMap<Kind, History> = BTreeMap::new();
        for kind in Kind::ALL {
            let order = order(kind.key());
            let history = match kind {
                Kind::Steps => History::new(&steps, *kind, &spans, order),
                Kind::Heart => History::new(&heart, *kind, heart_spans, order),
                _ => store.history(*kind, &spans, order).unwrap_or_else(|_| History::new(&[], *kind, &spans, order)),
            };
            histories.insert(*kind, history);
        }
        let numbers = |kind: Kind| histories.get(&kind).map(History::numbers).unwrap_or_default();

        // Sleep
        let mut sleeps = store.sleeps(from, to).unwrap_or_default();
        sleeps.retain(|s| !settings.no_sleep.iter().any(|(a, b)| s.start_ms >= *a && s.end_ms <= *b));
        let (nights, naps) = sleep::nights(&sleeps, &trusted(settings, general));
        let body = body(&given.profile, today);
        let need = Need::new(settings.sleep_hours, body.age);
        let sleep_scores: BTreeMap<NaiveDate, Score> =
            nights.iter().map(|n| (n.day, sleep::score::score(n, &nights, need))).collect();
        let debt = need::debt(&nights, &naps, need, today);
        let wake = settings.wake.map(f64::from).or_else(|| {
            let last: Vec<f64> = nights.iter().rev().take(14).map(Night::wake_clock).collect();
            paceborne_health::stats::clock_mean(&last)
        });
        let bedtime = rhythm::bedtime(&nights, need, debt.value, wake.unwrap_or(7.0 * 60.0), today);

        // Training
        let rest_heart = numbers(Kind::RestingHeart);
        let last_rest: Vec<f64> = rest_heart.values().rev().take(28).copied().collect();
        let who = athlete(&given.profile, &body, paceborne_health::stats::median(&last_rest));
        let found = found(store, given, &who, first);
        let mut loads = Loads::new();
        let mut entries = Vec::new();
        let mut exercises = Vec::new();
        let mut trainings = Vec::new();
        for a in &given.activities {
            let day = paceborne_train::day_of(a);
            let start = crate::model::local(a.start_ms, a.offset_min);
            let f = found.get(&a.id);
            entries.push(totals::Entry::of(
                a,
                f.and_then(|f| f.effort),
                f.map_or(a.summary.moving_s / 60.0, |f| f.minutes.total()),
            ));
            let Some(f) = f else { continue };
            if let Some(effort) = f.effort {
                *loads.entry(day).or_default() += effort;
            }
            trainings.push((day, start.hour() * 60 + start.minute()));
            exercises.push(exercise(a, f.minutes));
        }

        // The morning
        let empty = Numbers::new();
        let (hrv, breathing, skin) = (numbers(Kind::Hrv), numbers(Kind::Breathing), numbers(Kind::SkinTemperature));
        let mut scores = BTreeMap::new();
        let mut signs = BTreeMap::new();
        for span in &spans[28..] {
            let inputs = Inputs {
                hrv: &hrv,
                rest_heart: &rest_heart,
                breathing: &breathing,
                skin_temperature: &skin,
                sleep_score: sleep_scores.get(&span.day).and_then(|s| s.figure.value),
                sleep_debt: need::debt(&nights, &naps, need, span.day).value,
                loads: if loads.is_empty() { &empty } else { &loads },
            };
            scores.insert(span.day, readiness(&inputs, span.day));
            if let Some(t) = together(&inputs, span.day) {
                signs.insert(span.day, t);
            }
        }

        // Tension
        let busy: Vec<(i64, i64)> = exercises.iter().map(|e| (e.from_ms, e.to_ms)).collect();
        let heart_from = heart_spans[0].from_ms;
        let recent = &steps[steps.partition_point(|r| r.start_ms < heart_from)..];
        let mut rest: Vec<Reading> = heart.iter().chain(recent).cloned().collect();
        rest.sort_by_key(|r| r.start_ms);
        let ends: Vec<(i64, i64)> =
            heart_spans[..heart_spans.len() - 1].iter().rev().take(28).map(|s| (s.from_ms, s.to_ms)).collect();
        let base = stress::base(&rest, &sleeps, &busy, &ends);
        let set = &settings.reminders;
        let beyond = set.on.contains(&Reminders::Pulse).then(|| {
            let now = &rest[rest.partition_point(|r| r.start_ms < midnight(today) - 3 * 3_600_000)..];
            limits::beyond(now, &sleeps, &busy, Some(f64::from(set.low)), Some(f64::from(set.high))).pop()
        });
        let beyond = beyond.flatten().filter(|b| b.to_ms >= midnight(today));
        let mut tension = BTreeMap::new();
        for span in heart_spans.iter().rev().take(28) {
            let hrv = paceborne_health::usual::Usual::of(Kind::Hrv, &hrv, span.day)
                .ok()
                .and_then(|u| Some(u.steps(*hrv.get(&span.day)?)));
            let mine = within(&rest, span.from_ms, span.to_ms);
            tension.insert(span.day, stress::day(mine, &sleeps, &busy, &base, hrv, (span.from_ms, span.to_ms)));
        }

        // Movement
        let mut moved = BTreeMap::new();
        let mut hours = BTreeMap::new();
        let mut unrecorded = Vec::new();
        let order = order(Kind::Steps.key());
        for span in &spans {
            let mine = within(&steps, span.from_ms, span.to_ms);
            let pulse = within(&heart, span.from_ms, span.to_ms);
            let both: Vec<Reading> = mine.iter().chain(pulse).cloned().collect();
            if span.day + Days::new(LOOK_BACK) > today {
                let until = span.to_ms.min(given.now_ms);
                unrecorded.extend(unrecorded_in(&both, &busy, settings.least, span.from_ms, until, order));
            }
            moved.insert(span.day, active::active(&who, &both, &exercises, span.from_ms, span.to_ms, order));
            let day = paceborne_health::Day::new(mine, &[], span.from_ms, span.to_ms, order);
            if day.hours.iter().any(|h| *h > 0.0) {
                hours.insert(span.day, day.hours);
            }
        }
        let steps_by_day = numbers(Kind::Steps);
        let sport: Vec<&Activity> = given.activities.iter().filter(|a| paceborne_train::day_of(a) == today).collect();
        let on_foot: f64 =
            sport.iter().filter(|a| a.sport.is_run() || a.sport.is_walk()).map(|a| a.summary.meters).sum();
        let walked = numbers(Kind::Distance)
            .get(&today)
            .copied()
            .or_else(|| steps_by_day.get(&today).map(|s| energy::meters_of_steps(*s, &body)))
            .map(|m| (m - on_foot).max(0.0));
        let burnt: f64 = sport.iter().filter_map(|a| a.summary.kcal).sum();
        let energy = energy::day(&body, f64::from(minute) / 1440.0, walked, burnt);

        let facts = facts(&histories, &nights, &moved, &hours, given, diary, entries);
        let past = Past::read(store);
        let facts = past.before(facts, today);
        Known {
            today,
            minute,
            step_goal: active::step_goal(&steps_by_day, today),
            regular: regular::index(&nights, &naps, today, 14),
            spread: regular::spread_of_times(&nights[nights.len().saturating_sub(14)..]),
            chronotype: rhythm::chronotype(&nights, &settings.work, today),
            bedtime,
            histories,
            nights,
            naps,
            need,
            sleep_scores,
            debt,
            readiness: scores,
            together: signs,
            tension,
            active: moved,
            hours,
            energy,
            loads,
            facts,
            past: past.stamp(),
            trainings,
            unrecorded,
            beyond,
        }
    }

    pub fn numbers(&self, kind: Kind) -> Numbers {
        self.histories.get(&kind).map(History::numbers).unwrap_or_default()
    }

    pub fn night(&self, day: NaiveDate) -> Option<&Night> {
        self.nights.iter().rev().find(|n| n.day == day)
    }

    /// The hours of a day with enough steps.
    pub fn moving(&self, day: NaiveDate) -> Option<active::Hours> {
        let steps = self.hours.get(&day)?;
        let now = (day == self.today).then_some(self.minute / 60);
        Some(active::hours(steps, FIRST_HOUR, LAST_HOUR, now))
    }
}

/// For how many days somebody is asked about a walk or a run that was not recorded.
const LOOK_BACK: u64 = 7;

/// The hours of the day in which some steps are asked for.
pub const FIRST_HOUR: u32 = 8;
pub const LAST_HOUR: u32 = 21;

fn facts(
    histories: &BTreeMap<Kind, History>,
    nights: &[Night],
    active: &BTreeMap<NaiveDate, Active>,
    hours: &BTreeMap<NaiveDate, Vec<f64>>,
    given: &Given,
    diary: &Diary,
    entries: Vec<totals::Entry>,
) -> Facts {
    let of = |kind: Kind| histories.get(&kind).map(History::numbers).unwrap_or_default();
    let sum = |days: &mut Numbers, day: NaiveDate, v: f64| *days.entry(day).or_default() += v;
    let (mut water, mut calm, mut sets, mut missions) =
        (Numbers::new(), Numbers::new(), Numbers::new(), Numbers::new());
    for e in &diary.entries {
        match &e.item {
            paceborne_diary::Item::Water(d) => sum(&mut water, e.day(), d.water_ml()),
            paceborne_diary::Item::Calm(c) => sum(&mut calm, e.day(), c.minutes),
            _ => {}
        }
    }
    for l in &diary.logs {
        sum(&mut sets, l.day, l.sets.len() as f64);
    }
    for m in given.story.missions.values().filter(|m| m.times > 0) {
        sum(&mut missions, paceborne_train::day_at(m.last_ms, given.offset_min), 1.0);
    }
    let moved = |h: &Vec<f64>| h.iter().filter(|s| **s >= active::HOUR_STEPS).count() as f64;
    Facts::new(entries)
        .with(What::Steps, of(Kind::Steps))
        .with(What::Distance, of(Kind::Distance))
        .with(What::Floors, of(Kind::Floors))
        .with(What::Energy, of(Kind::ActiveEnergy))
        .with(
            What::Active,
            active.iter().filter_map(|(d, a)| Some((*d, a.figure.value.filter(|v| *v > 0.0)?))).collect(),
        )
        .with(What::Hours, hours.iter().map(|(d, h)| (*d, moved(h))).collect())
        .with(What::Sleep, nights.iter().map(|n| (n.day, n.asleep())).collect())
        .with(What::Water, water)
        .with(What::Calm, calm)
        .with(What::Sets, sets)
        .with(What::Missions, missions)
}
