// SPDX-License-Identifier: Apache-2.0
//! Segments of the user: stretches of a way with the own times on them. All of it stays here.

use crate::model::App;
use dioxus::prelude::*;
use paceborne_core::{Activity, Sport};
use paceborne_route::{segment::Effort, Mix, Segment};
use paceborne_session::Race;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One pass over a segment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Try {
    pub activity: String,
    /// When the activity began.
    pub start_ms: i64,
    /// Milliseconds since then.
    pub from: u32,
    pub to: u32,
    pub seconds: f64,
    pub avg_heart: Option<f64>,
}

/// Another person to race, of whom only the time is known.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rival {
    pub name: String,
    pub seconds: f64,
}

/// What an activity looked like when its passes were counted. An edited one is counted again.
type Stamp = (i64, i64);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mine {
    pub segment: Segment,
    /// The fastest first.
    pub tries: Vec<Try>,
    /// Race the last time and not the best one.
    pub chase_last: bool,
    /// Race this person, and not an own time.
    pub rival: Option<Rival>,
    /// The ground, once the map of the place was here to look it up.
    pub mix: Option<Mix>,
    /// The activity and the start of the one to race, with its seconds at each place of the segment.
    pace: (String, u32, Vec<f32>),
    seen: BTreeMap<String, Stamp>,
}

impl Mine {
    pub fn new(segment: Segment) -> Mine {
        Mine { segment, ..Mine::default() }
    }

    pub fn best(&self) -> Option<&Try> {
        self.tries.first()
    }

    pub fn last(&self) -> Option<&Try> {
        self.tries.iter().max_by_key(|t| (t.start_ms, t.from))
    }

    /// The pass to race.
    fn target(&self) -> Option<&Try> {
        if self.chase_last {
            self.last()
        } else {
            self.best()
        }
    }

    /// The pass to race has other places than those that are kept.
    fn is_stale(&self) -> bool {
        self.target().is_some_and(|b| (&b.activity, b.from) != (&self.pace.0, self.pace.1))
    }

    /// For the comparison while running.
    fn race(&self) -> Race {
        let effort = |t: &Try| Effort {
            from: t.from,
            to: t.to,
            seconds: t.seconds,
            at: if (&t.activity, t.from) == (&self.pace.0, self.pace.1) { self.pace.2.clone() } else { vec![] },
            avg_heart: t.avg_heart,
        };
        if let Some(r) = &self.rival {
            let rival = Some(self.segment.steady(r.seconds));
            return Race {
                segment: self.segment.clone(),
                best: self.best().map(effort),
                rival,
                who: Some(r.name.clone()),
            };
        }
        let rival = self.target().filter(|t| Some(*t) != self.best() && !self.is_stale());
        Race { segment: self.segment.clone(), best: self.best().map(effort), rival: rival.map(effort), who: None }
    }

    fn wants(&self, a: &Activity) -> bool {
        same_kind(self.segment.sport, a.sport) && self.seen.get(&a.id) != Some(&stamp(a))
    }

    fn add(&mut self, a: &Activity, efforts: Vec<Effort>) {
        self.tries.retain(|t| t.activity != a.id);
        self.tries.extend(efforts.into_iter().map(|e| Try {
            activity: a.id.clone(),
            start_ms: a.start_ms,
            from: e.from,
            to: e.to,
            seconds: e.seconds,
            avg_heart: e.avg_heart,
        }));
        self.tries.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
        self.seen.insert(a.id.clone(), stamp(a));
    }

    /// Forgets activities that were deleted. True when there were some.
    fn tidy(&mut self, there: &[Activity]) -> bool {
        let before = self.seen.len();
        self.seen.retain(|id, _| there.iter().any(|a| a.id == *id));
        self.tries.retain(|t| self.seen.contains_key(&t.activity));
        before != self.seen.len()
    }
}

fn stamp(a: &Activity) -> Stamp {
    (a.start_ms, (a.summary.meters * 10.0) as i64)
}

/// Runs are compared with runs and rides with rides.
pub fn same_kind(a: Sport, b: Sport) -> bool {
    // A motor makes another sport of it.
    let motor = |s: Sport| s == Sport::EBike;
    a == b
        || (b.is_outdoor()
            && motor(a) == motor(b)
            && ((a.is_run() && b.is_run()) || (a.is_ride() && b.is_ride()) || (a.is_walk() && b.is_walk())))
}

const KEY: &str = "segments";

/// The most segments that are watched in one activity.
const RACES: usize = 60;

#[derive(Clone, Copy, PartialEq)]
pub struct Shelf {
    app: App,
    pub all: Signal<Vec<Mine>>,
    /// True while activities are looked through.
    pub busy: Signal<bool>,
    /// The ground was asked for in vain, with the map switched on or off.
    asked: Signal<Vec<(String, bool)>>,
}

impl Shelf {
    pub fn create(app: App) -> Shelf {
        let sample = *app.sample.peek();
        let all: Vec<Mine> = if sample {
            crate::town::segments().into_iter().map(Mine::new).collect()
        } else {
            app.store().borrow().get(KEY).unwrap_or_default()
        };
        Shelf { app, all: Signal::new(all), busy: Signal::new(false), asked: Signal::new(vec![]) }
    }

    pub fn reload(mut self) {
        if !*self.app.sample.peek() {
            self.all.set(self.app.store().borrow().get(KEY).unwrap_or_default());
        }
    }

    pub fn get(self, id: &str) -> Option<Mine> {
        self.all.read().iter().find(|m| m.segment.id == id).cloned()
    }

    fn change(mut self, change: impl FnOnce(&mut Vec<Mine>)) -> bool {
        let before = self.all.peek().clone();
        change(&mut self.all.write());
        let fine = *self.app.sample.peek() || self.app.store().borrow().put(KEY, &*self.all.peek()).is_ok();
        if !fine {
            self.all.set(before);
            self.app.warn("The segment could not be saved. Is the storage full?");
        }
        fine
    }

    /// Adds a segment, or changes the one with the same id and keeps its times.
    pub fn keep(self, segment: Segment) -> bool {
        let fine = self.change(|all| match all.iter_mut().find(|m| m.segment.id == segment.id) {
            Some(m) if m.segment.line == segment.line => m.segment = segment,
            Some(m) => *m = Mine { chase_last: m.chase_last, rival: m.rival.clone(), ..Mine::new(segment) },
            None => all.insert(0, Mine::new(segment)),
        });
        self.refresh();
        fine
    }

    /// Whether the last time or the best one is raced on a segment.
    pub fn chase_last(self, id: &str, on: bool) {
        self.change(|all| {
            if let Some(m) = all.iter_mut().find(|m| m.segment.id == id) {
                m.chase_last = on;
            }
        });
        self.refresh();
    }

    /// Sets the person to race on a segment, or goes back to the own times.
    pub fn against(self, id: &str, rival: Option<Rival>) -> bool {
        self.change(|all| {
            if let Some(m) = all.iter_mut().find(|m| m.segment.id == id) {
                m.rival = rival;
            }
        })
    }

    /// What to race on in a sport. The last used ones, because each costs a little all the way.
    pub fn races(self, sport: Sport) -> Vec<Race> {
        let all = self.all.peek();
        let mut all: Vec<&Mine> =
            all.iter().filter(|m| !m.segment.dangerous && same_kind(m.segment.sport, sport)).collect();
        all.sort_by_key(|m| {
            std::cmp::Reverse((m.segment.starred, m.tries.iter().map(|t| t.start_ms).max().unwrap_or(i64::MAX)))
        });
        all.into_iter().take(RACES).map(Mine::race).collect()
    }

    pub fn delete(self, id: &str) -> bool {
        self.change(|all| all.retain(|m| m.segment.id != id))
    }

    /// Looks for passes in all activities that were not looked at yet.
    pub fn refresh(mut self) {
        if *self.busy.peek() {
            return;
        }
        self.busy.set(true);
        // It goes on when the screen is left.
        dioxus::core::spawn_forever(async move {
            // A segment that comes in between is taken in the next round.
            while self.round().await {}
            self.busy.set(false);
        });
    }

    /// Looks up the ground of segments that have none yet, one after the other.
    pub fn survey(self, maps: std::sync::Arc<crate::atlas::Shelf>, online: bool) {
        let mut asked = self.asked;
        dioxus::core::spawn_forever(async move {
            loop {
                let next = self.all.peek().iter().find_map(|m| {
                    let key = (m.segment.id.clone(), online);
                    (m.mix.is_none() && !asked.peek().contains(&key)).then(|| (key, m.segment.line.clone()))
                });
                let Some((key, line)) = next else { return };
                asked.write().push(key.clone());
                let Some(mix) = crate::ways::survey(maps.clone(), line.clone()).await else { continue };
                self.change(|all| {
                    if let Some(m) = all.iter_mut().find(|m| m.segment.id == key.0 && m.segment.line == line) {
                        m.mix = Some(mix);
                    }
                });
            }
        });
    }

    async fn round(self) -> bool {
        let activities = self.app.activities.peek().clone();
        let mut all = self.all.peek().clone();
        let mut changed = false;
        for m in &mut all {
            changed |= m.tidy(&activities);
        }
        let mut count = 0u32;
        for a in activities.iter().filter(|a| a.sport.is_outdoor()) {
            if !all.iter().any(|m| m.wants(a)) {
                continue;
            }
            let Ok(points) = self.app.store().borrow().points(&a.id) else { continue };
            for m in all.iter_mut().filter(|m| m.wants(a)) {
                let efforts = m.segment.efforts(&points);
                m.add(a, efforts);
            }
            changed = true;
            count += 1;
            // Touches come first.
            if count.is_multiple_of(4) {
                tokio::time::sleep(std::time::Duration::from_millis(2)).await;
            }
        }
        for m in all.iter_mut().filter(|m| m.is_stale()) {
            let Some((id, from)) = m.target().map(|b| (b.activity.clone(), b.from)) else { continue };
            let points = self.app.store().borrow().points(&id).unwrap_or_default();
            let found = m.segment.efforts(&points).into_iter().find(|e| e.from == from);
            // Kept also when it cannot be found, or this would never end.
            m.pace = (id, from, found.map(|e| e.at).unwrap_or_default());
            changed = true;
        }
        changed
            && self.change(|now| {
                for m in now.iter_mut() {
                    let found = all.iter().find(|f| f.segment.id == m.segment.id && f.segment.line == m.segment.line);
                    if let Some(found) = found {
                        m.tries = found.tries.clone();
                        m.seen = found.seen.clone();
                        m.pace = found.pace.clone();
                    }
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::{geo::Pos, track::summarize, Point};

    fn run(id: &str, speed: f64) -> (Activity, Vec<Point>) {
        let start = Pos::new(-48.9, -12.3);
        let points: Vec<Point> = (0..400u32)
            .map(|i| {
                let dist = f64::from(i) * speed;
                Point { t: i * 1000, dist, pos: Some(start.moved(40.0, dist)), moving: true, ..Point::default() }
            })
            .collect();
        let a = Activity { id: id.into(), sport: Sport::Run, summary: summarize(&points), ..Activity::default() };
        (a, points)
    }

    #[test]
    fn times_are_in_order_and_follow_the_activities() {
        let (slow, fast) = (run("slow", 2.5), run("fast", 4.0));
        let mut m = Mine::new(Segment::cut("s", "S", Sport::Run, &slow.1, 100.0, 700.0).unwrap());
        for (a, points) in [&slow, &fast] {
            assert!(m.wants(a));
            let efforts = m.segment.efforts(points);
            m.add(a, efforts);
            assert!(!m.wants(a));
        }
        assert_eq!(m.tries.iter().map(|t| t.activity.as_str()).collect::<Vec<_>>(), ["fast", "slow"]);
        assert!((m.best().unwrap().seconds - 150.0).abs() < 3.0, "{:?}", m.best());
        // The slow one was the last.
        m.tries[1].start_ms = 5;
        assert_eq!(m.race().rival, None);
        m.chase_last = true;
        assert!(m.is_stale() && m.race().rival.is_none(), "its places are not known yet");
        m.pace = ("slow".into(), m.tries[1].from, vec![0.0, 9.0]);
        let race = m.race();
        assert!(race.rival.unwrap().seconds > race.best.unwrap().seconds);
        m.rival = Some(Rival { name: "Mira".into(), seconds: 120.0 });
        let race = m.race();
        assert_eq!((race.who.as_deref(), race.rival.unwrap().seconds), (Some("Mira"), 120.0));
        let mut edited = fast.0.clone();
        edited.summary.meters -= 50.0;
        assert!(m.wants(&edited));
        assert!(m.tidy(&[slow.0]) && m.tries.len() == 1);
    }

    #[test]
    fn like_is_compared_with_like() {
        assert!(same_kind(Sport::Run, Sport::TrailRun) && same_kind(Sport::Ride, Sport::GravelRide));
        assert!(!same_kind(Sport::Run, Sport::Ride) && !same_kind(Sport::Ride, Sport::EBike));
        assert!(!same_kind(Sport::Run, Sport::Treadmill) && !same_kind(Sport::Run, Sport::Walk));
    }
}
