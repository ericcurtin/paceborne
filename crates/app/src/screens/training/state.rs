// SPDX-License-Identifier: Apache-2.0
//! What is worked out from all activities. It is kept in the database, so only new activities need
//! their points read, and that happens beside the screen.

use super::find::Look;
use crate::model::{midnight, today, year, App};
use chrono::{Days, NaiveDate};
use dioxus::prelude::*;
use paceborne_core::{sport::Sport, workout::Workout, Activity};
use paceborne_diary::Keep;
use paceborne_health::Kind;
use paceborne_train::{
    athlete::Athlete,
    best, critical,
    insight::{self, Insight},
    plan::{adapt, Change, Finished, Plan, Status},
    race,
    suggest::Focus,
    totals::Entry,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Serialize, Deserialize)]
#[serde(transparent)]
struct Kept(Insight);

impl Keep for Kept {
    const KIND: &'static str = "insight";
    fn id(&self) -> &str {
        &self.0.id
    }
}

/// The plan and what the person said about today.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Course {
    pub plan: Option<Plan>,
    pub status: Status,
    pub focus: Focus,
    /// What the plan changed last, and on which day.
    pub changes: Vec<Change>,
    pub changed: Option<NaiveDate>,
    /// The day on which the person last said how they are, and the plan before that.
    pub before: Option<(NaiveDate, Plan)>,
}

impl Course {
    /// Sore, ill or well. Saying something else on the same day takes back what the first answer did to the plan.
    pub fn feels(&mut self, now: NaiveDate, change: impl FnOnce(&mut Status)) {
        match (&self.before, &self.plan) {
            (Some((day, plan)), Some(_)) if *day == now => {
                self.plan = Some(plan.clone());
                self.changes.clear();
                self.changed = None;
            }
            (_, plan) => self.before = plan.clone().map(|p| (now, p)),
        }
        change(&mut self.status);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Training {
    app: App,
    /// The person as used for the numbers, estimates included.
    pub who: Signal<Athlete>,
    /// The newest first.
    pub all: Signal<Rc<Vec<Insight>>>,
    /// Activities that still have to be looked at.
    pub left: Signal<usize>,
    pub course: Signal<Course>,
    /// A session that was chosen to be recorded next.
    pub next: Signal<Option<(Sport, Workout)>>,
    pub look: Signal<Look>,
    turn: Signal<u32>,
}

/// The person as entered, with the measured resting heart rate of the last two months.
fn entered(app: App) -> Athlete {
    let p = app.profile.read();
    let body = p.body(year());
    let measured = || {
        let now = midnight(today() + Days::new(1));
        let list = app.store().borrow().readings_of(Kind::RestingHeart, now - 60 * 86_400_000, now).ok()?;
        (list.len() > 2).then(|| list.iter().map(|r| r.value).sum::<f64>() / list.len() as f64)
    };
    Athlete {
        age: body.age,
        male: body.male,
        weight_kg: p.weight_kg.map(f64::from),
        rest_heart: p.rest_heart.map(f64::from).or_else(measured),
        max_heart: p.max_heart.map(f64::from),
        threshold_heart: p.threshold_heart.map(f64::from),
        threshold_speed: p.threshold_speed.map(f64::from),
        threshold_power: p.threshold_power.map(f64::from),
        own_heart: p.own_heart.map(|l| l.map(f64::from)),
        ride_max_heart: p.ride_max_heart.map(f64::from),
        ride_threshold_heart: p.ride_threshold_heart.map(f64::from),
        ride_own_heart: p.ride_own_heart.map(|l| l.map(f64::from)),
    }
}

/// Small changes of an estimate do not count, or every new activity would change all old ones.
fn calm(new: Option<f64>, old: Option<f64>, step: f64) -> Option<f64> {
    match (new, old) {
        (Some(n), Some(o)) if (n - o).abs() < step => Some(o),
        _ => new,
    }
}

/// Fills thresholds that were not entered from the best efforts of the last three months.
fn estimate(mut who: Athlete, old: &Athlete, all: &[Insight], now: NaiveDate, measured_rest: bool) -> Athlete {
    if measured_rest {
        who.rest_heart = calm(who.rest_heart, old.rest_heart, 3.0);
    }
    if who.threshold_speed.is_none() {
        let speed = insight::running_index(all, now).map(race::threshold_speed);
        who.threshold_speed = calm(speed, old.threshold_speed, 0.1);
    }
    if who.threshold_power.is_none() {
        let fresh = all.iter().filter(|i| (0..=race::FRESH_DAYS).contains(&(now - i.entry.day).num_days()));
        let curve = best::join_curves(fresh.map(|i| i.power.as_slice()));
        who.threshold_power = calm(critical::threshold_power(&curve), old.threshold_power, 5.0);
    }
    who
}

/// Gives the numbers to all screens and keeps them up to date.
pub fn provide(app: App) {
    let training = use_hook(|| {
        let course: Course = app.store().borrow().get("training").unwrap_or_default();
        Training {
            app,
            who: Signal::new(Athlete::default()),
            all: Signal::new(Rc::new(Vec::new())),
            left: Signal::new(0),
            course: Signal::new(course),
            next: Signal::new(None),
            look: Signal::new(Look::default()),
            turn: Signal::new(0),
        }
    });
    use_context_provider(|| training);
    let who = use_memo(move || {
        app.origins.read();
        entered(app)
    });
    use_effect(move || {
        // Coming back to the app may mean that a new day has begun.
        if !*app.awake.read() {
            return;
        }
        let who = *who.read();
        let activities = app.activities.read().clone();
        spawn(training.work(who, activities));
    });
}

impl Training {
    async fn work(mut self, entered: Athlete, activities: Vec<Activity>) {
        let turn = *self.turn.peek() + 1;
        self.turn.set(turn);
        let store = self.app.store();
        let mut known: HashMap<String, Insight> = if self.all.peek().is_empty() {
            store.borrow().kept::<Kept>().unwrap_or_default().into_iter().map(|k| (k.0.id.clone(), k.0)).collect()
        } else {
            self.all.peek().iter().map(|i| (i.id.clone(), i.clone())).collect()
        };
        let old: Option<Athlete> = store.borrow().get("athlete").unwrap_or_default();
        let old = old.unwrap_or_default();
        let measured = self.app.profile.peek().rest_heart.is_none();
        let now = today();
        // The thresholds come from the efforts, and the efforts are judged by the thresholds. Twice is
        // enough, because the best times themselves do not depend on them.
        let all: Vec<Insight> = activities.iter().filter_map(|a| known.get(&a.id).cloned()).collect();
        let mut who = estimate(entered, &old, &all, now, measured);
        for _ in 0..2 {
            let missing: Vec<&Activity> = activities
                .iter()
                .filter(|a| known.get(&a.id).is_none_or(|i| i.stamp != insight::stamp(a, &who)))
                .collect();
            self.show(&activities, &known, who, missing.len());
            for (n, part) in missing.chunks(6).enumerate() {
                let work: Vec<_> =
                    part.iter().map(|a| ((*a).clone(), store.borrow().points(&a.id).unwrap_or_default())).collect();
                let done = tokio::task::spawn_blocking(move || {
                    work.iter().map(|(a, points)| Insight::new(a, points, &who)).collect::<Vec<_>>()
                })
                .await;
                if *self.turn.peek() != turn {
                    // Something changed meanwhile, and a newer turn does the work.
                    return;
                }
                let Ok(done) = done else { return self.left.set(0) };
                for insight in done {
                    let _ = store.borrow().keep(&Kept(insight.clone()));
                    known.insert(insight.id.clone(), insight);
                }
                if n % 5 == 4 {
                    self.show(&activities, &known, who, missing.len().saturating_sub((n + 1) * 6));
                }
            }
            self.show(&activities, &known, who, 0);
            let all = self.all.peek().clone();
            let better = estimate(entered, &who, &all, now, measured);
            if better == who {
                break;
            }
            who = better;
        }
        if who != old {
            let _ = store.borrow().put("athlete", &who);
        }
        self.refit();
    }

    fn show(&mut self, activities: &[Activity], known: &HashMap<String, Insight>, who: Athlete, left: usize) {
        let all: Vec<Insight> = activities.iter().filter_map(|a| known.get(&a.id).cloned()).collect();
        if *self.who.peek() != who {
            self.who.set(who);
        }
        if **self.all.peek() != all {
            self.all.set(Rc::new(all));
        }
        if *self.left.peek() != left {
            self.left.set(left);
        }
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.all.read().iter().map(|i| i.entry.clone()).collect()
    }

    /// False until every activity has been looked at: sums and averages would be too small.
    pub fn is_ready(&self) -> bool {
        self.all.read().len() >= self.app.activities.read().len()
    }

    /// Fits the plan to what was done and to how the person is.
    pub fn refit(mut self) {
        let mut course = self.course.peek().clone();
        let now = today();
        if course.status.today != now {
            // Sore legs are a matter of the day. An illness lasts until the person says otherwise.
            course.status.today = now;
            course.status.soreness = 0;
            course.status.readiness = None;
            course.status.trip = course.status.trip.filter(|t| t.to >= now);
            course.status.busy.retain(|d| *d >= now);
        }
        if let Some(plan) = &mut course.plan {
            let done: Vec<Finished> = self
                .all
                .peek()
                .iter()
                .filter(|i| i.entry.day >= plan.setup.start)
                .map(|i| Finished::from(&i.entry))
                .collect();
            let changes = adapt(plan, &done, &course.status);
            if !changes.is_empty() {
                course.changes = changes;
                course.changed = Some(now);
            }
        }
        self.keep(course);
    }

    /// Another device may have changed the plan.
    pub fn reload(mut self) {
        let course: Course = self.app.store().borrow().get("training").unwrap_or_default();
        if *self.course.peek() != course {
            self.course.set(course);
        }
    }

    pub fn keep(&mut self, course: Course) {
        if *self.course.peek() == course {
            return;
        }
        if self.app.store().borrow().put("training", &course).is_err() {
            self.app.warn("The plan could not be saved. Is the storage full?");
        }
        self.course.set(course);
    }

    /// Changes the plan or the day and fits the plan again.
    pub fn change(mut self, change: impl FnOnce(&mut Course)) {
        let mut course = self.course.peek().clone();
        let was = course.plan.clone();
        change(&mut course);
        if course.plan != was {
            course.before = None;
        }
        self.keep(course);
        self.refit();
    }

    /// Notes something about today that changes nothing in the plan.
    pub fn change_status(mut self, change: impl FnOnce(&mut Status)) {
        let mut course = self.course.peek().clone();
        change(&mut course.status);
        self.keep(course);
    }

    /// Notes how the person is today and fits the plan again.
    pub fn feels(mut self, change: impl FnOnce(&mut Status)) {
        let mut course = self.course.peek().clone();
        course.feels(today(), change);
        self.keep(course);
        self.refit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_train::plan::{Aim, Level, Targets};

    #[test]
    fn a_wrong_touch_is_taken_back() {
        let now: NaiveDate = "2026-12-29".parse().unwrap();
        let setup = paceborne_train::plan::Setup {
            aim: Aim::Ten,
            start: "2026-12-28".parse().unwrap(),
            race_day: None,
            days_per_week: 4,
            long_day: chrono::Weekday::Sun,
            free_days: Vec::new(),
            level: Level::default(),
            targets: Targets::default(),
        };
        let plan = paceborne_train::plan::build(&setup);
        let mut course = Course { plan: Some(plan.clone()), ..Course::default() };
        course.status.today = now;
        course.feels(now, |s| s.ill = true);
        course.changes = adapt(course.plan.as_mut().unwrap(), &[], &course.status);
        assert!(!course.changes.is_empty() && course.plan.as_ref() != Some(&plan));
        course.feels(now, |s| s.ill = false);
        assert_eq!((course.plan.as_ref(), course.changes.len(), course.status.ill), (Some(&plan), 0, false));
        // The day after, the lighter days stay: coming back is slow.
        course.feels(now, |s| s.ill = true);
        adapt(course.plan.as_mut().unwrap(), &[], &course.status);
        let lighter = course.plan.clone();
        course.feels(now.succ_opt().unwrap(), |s| s.ill = false);
        assert_eq!(course.plan, lighter);
    }

    #[test]
    fn small_steps_of_an_estimate_do_not_count() {
        assert_eq!(calm(Some(3.52), Some(3.5), 0.1), Some(3.5));
        assert_eq!(calm(Some(3.7), Some(3.5), 0.1), Some(3.7));
        assert_eq!((calm(None, Some(3.5), 0.1), calm(Some(3.5), None, 0.1)), (None, Some(3.5)));
    }

    #[test]
    fn what_was_entered_is_not_estimated() {
        let entered = Athlete { threshold_speed: Some(4.0), ..Athlete::default() };
        let who = estimate(entered, &Athlete::default(), &[], "2026-06-01".parse().unwrap(), true);
        assert_eq!((who.threshold_speed, who.threshold_power), (Some(4.0), None));
    }
}
