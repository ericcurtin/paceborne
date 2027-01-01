// SPDX-License-Identifier: Apache-2.0
//! Fits a plan to what really happened. Every change says why, and nothing is ever made up by
//! doing two sessions on one day.

use super::{Cause, Kind, Plan, Session, State};
use crate::totals::Entry;
use chrono::{Days, NaiveDate};
use paceborne_core::Sport;
use serde::{Deserialize, Serialize};

/// Below this the readiness of a day is low.
pub const LOW_READINESS: f64 = 35.0;

/// Days away from home, the first and the last one included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trip {
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Whether a little training is possible there.
    pub trains: bool,
}

impl Trip {
    pub fn holds(&self, day: NaiveDate) -> bool {
        (self.from..=self.to).contains(&day)
    }
}

/// How the person is today. What is not known stays empty.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub today: NaiveDate,
    /// 0 for none, 1 for a little, 2 for clear, 3 for strong.
    pub soreness: u8,
    /// 0 to 100.
    pub readiness: Option<f64>,
    pub ill: bool,
    /// Days on which no training is possible.
    pub busy: Vec<NaiveDate>,
    pub trip: Option<Trip>,
}

impl Status {
    fn is_away(&self, day: NaiveDate) -> bool {
        self.trip.is_some_and(|t| t.holds(day))
    }

    /// Whether nothing can be done on a day.
    fn is_blocked(&self, day: NaiveDate) -> bool {
        self.busy.contains(&day) || self.trip.is_some_and(|t| !t.trains && t.holds(day))
    }
}

/// An activity that may fulfil a session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finished {
    pub activity: String,
    pub day: NaiveDate,
    pub sport: paceborne_core::Sport,
    pub minutes: f64,
}

impl From<&Entry> for Finished {
    fn from(e: &Entry) -> Self {
        Finished { activity: e.id.clone(), day: e.day, sport: e.sport, minutes: e.moving_s / 60.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// The session, or 0 for the plan as a whole.
    pub session: u32,
    pub text: String,
}

struct Work<'a> {
    plan: &'a mut Plan,
    status: &'a Status,
    changes: Vec<Change>,
}

/// Changes the plan and tells what was changed. Doing it twice with the same facts changes nothing
/// more.
pub fn adapt(plan: &mut Plan, finished: &[Finished], status: &Status) -> Vec<Change> {
    match_finished(plan, finished, status.today);
    let mut work = Work { plan, status, changes: Vec::new() };
    let was_away = work.after_a_break(finished);
    work.busy_days();
    work.lighter_away();
    if status.ill {
        work.ill();
    } else {
        if !was_away {
            work.move_missed();
        }
        work.tired_today();
        if !was_away {
            work.after_too_much(finished);
        }
    }
    work.plan.sessions.sort_by_key(|s| (s.day, s.id));
    work.changes
}

fn fits(s: &Session, f: &Finished) -> bool {
    let ride = s.sport.is_ride();
    let kind = match s.sport {
        _ if ride => f.sport.is_ride(),
        Sport::PoolSwim => matches!(f.sport, Sport::PoolSwim | Sport::OpenSwim),
        Sport::IndoorRow => matches!(f.sport, Sport::IndoorRow | Sport::Row),
        Sport::Elliptical | Sport::Stairs => f.sport == s.sport,
        _ => f.sport.is_run() || (f.sport.is_walk() && !s.kind.is_key()),
    };
    kind && f.minutes >= s.minutes * 0.6
}

/// Finds the activity for each session: on its day, or else one day before or after.
fn match_finished(plan: &mut Plan, finished: &[Finished], today: NaiveDate) {
    let mut used: Vec<String> = plan.sessions.iter().filter_map(|s| s.activity.clone()).collect();
    for apart in [0, 1] {
        for s in plan
            .sessions
            .iter_mut()
            .filter(|s| s.day <= today && !s.by_hand && matches!(s.state, State::Planned | State::Missed))
        {
            // On another day it has to look like the session and not only be long enough.
            let alike = |f: &Finished| apart == 0 || f.minutes <= s.minutes * 1.6;
            let near =
                |f: &&Finished| (f.day - s.day).num_days().abs() == apart && alike(f) && !used.contains(&f.activity);
            if let Some(f) = finished.iter().filter(near).find(|f| fits(s, f)) {
                s.state = State::Done;
                s.activity = Some(f.activity.clone());
                used.push(f.activity.clone());
            }
        }
    }
    for s in plan.sessions.iter_mut().filter(|s| s.day < today && s.is_open()) {
        s.state = State::Missed;
    }
}

impl Work<'_> {
    fn say(&mut self, i: usize, text: String) {
        let s = &mut self.plan.sessions[i];
        self.changes.push(Change { session: s.id, text: text.clone() });
        s.changed = Some(text);
    }

    /// Like `say`, for a cause that may not act on this session again.
    fn say_once(&mut self, i: usize, cause: Cause, text: String) {
        self.plan.sessions[i].causes.push(cause);
        self.say(i, text);
    }

    fn open_from(&self, day: NaiveDate) -> Vec<usize> {
        let open = |s: &Session| s.day >= day && s.is_open() && s.kind != Kind::Event;
        (0..self.plan.sessions.len()).filter(|i| open(&self.plan.sessions[*i])).collect()
    }

    /// The index of the session on a day.
    fn at(&self, day: NaiveDate) -> Option<usize> {
        self.plan.sessions.iter().position(|s| s.day == day && !matches!(s.state, State::Dropped | State::Missed))
    }

    fn event_day(&self) -> Option<NaiveDate> {
        self.plan.sessions.iter().find(|s| s.kind == Kind::Event).map(|s| s.day)
    }

    /// Whether a key session may be on `day`: nothing hard or long next to it, and no event close.
    fn has_room(&self, day: NaiveDate, but: usize) -> bool {
        let calm = |d: NaiveDate| self.at(d).is_none_or(|i| i == but || !self.plan.sessions[i].kind.is_key());
        !self.status.is_blocked(day)
            && !self.status.is_away(day)
            && calm(day)
            && calm(day - Days::new(1))
            && calm(day + Days::new(1))
            && self.event_day().is_none_or(|e| (e - day).num_days() >= 4 || day > e)
    }

    /// Puts a key session on the first day with room, up to `last`. An easy session there gives way.
    fn relocate(&mut self, i: usize, from: NaiveDate, last: NaiveDate) -> Option<NaiveDate> {
        let day = from.iter_days().take_while(|d| *d <= last).find(|d| self.has_room(*d, i))?;
        if let Some(other) = self.at(day).filter(|o| *o != i) {
            if self.plan.sessions[other].state != State::Planned {
                return None;
            }
            self.plan.sessions[other].state = State::Dropped;
            self.plan.sessions[other].changed = Some("Gave its day to a more important session.".into());
        }
        let s = &mut self.plan.sessions[i];
        s.day = day;
        s.state = State::Planned;
        Some(day)
    }

    fn sunday(&self, day: NaiveDate) -> NaiveDate {
        super::monday(day) + Days::new(6)
    }

    /// A missed key session moves when its week still has room. All others are let go.
    fn move_missed(&mut self) {
        let today = self.status.today;
        let missed = |s: &Session| {
            s.state == State::Missed
                && s.kind.is_key()
                && s.changed.is_none()
                && (1..=4).contains(&(today - s.day).num_days())
        };
        for i in 0..self.plan.sessions.len() {
            let s = &self.plan.sessions[i];
            if !missed(s) {
                continue;
            }
            let (name, was) = (s.kind.name().to_lowercase(), s.day);
            let last = self.sunday(was).max(today);
            match self.relocate(i, today, last) {
                Some(day) => {
                    let text = format!(
                        "Moved from {} to {}, because the {name} session was missed and there is room.",
                        weekday(was),
                        weekday(day)
                    );
                    self.say(i, text);
                }
                None => self.say(
                    i,
                    format!("The {name} session of {} is let go. One missed session changes nothing.", weekday(was)),
                ),
            }
        }
    }

    fn busy_days(&mut self) {
        let away = |t: Trip| t.from.iter_days().take_while(move |d| *d <= t.to).filter(move |_| !t.trains);
        let mut days: Vec<NaiveDate> = self.status.trip.into_iter().flat_map(away).collect();
        days.extend(&self.status.busy);
        for day in days {
            let why = if self.status.is_away(day) { "you are away then" } else { "you have no time that day" };
            let Some(i) = self.at(day).filter(|i| day >= self.status.today && self.plan.sessions[*i].is_open()) else {
                continue;
            };
            if self.plan.sessions[i].kind == Kind::Event {
                continue;
            }
            let key = self.plan.sessions[i].kind.is_key();
            let monday = super::monday(day).max(self.status.today);
            let moved =
                if key { self.relocate(i, monday, self.sunday(day)) } else { self.find_empty_day(i, monday, day) };
            match moved {
                Some(to) => self.say(i, format!("Moved from {} to {}, because {why}.", weekday(day), weekday(to))),
                None => {
                    self.plan.sessions[i].state = State::Dropped;
                    self.say(i, format!("Left out, because {why} and the week is full."));
                }
            }
        }
    }

    fn find_empty_day(&mut self, i: usize, from: NaiveDate, busy: NaiveDate) -> Option<NaiveDate> {
        let last = self.sunday(busy);
        let before_event = |d: NaiveDate| self.event_day().is_some_and(|e| (e - d).num_days() == 1 || e == d);
        let free = |d: &NaiveDate| self.at(*d).is_none() && !self.status.is_blocked(*d) && !before_event(*d);
        let day = from.iter_days().take_while(|d| *d <= last).find(free)?;
        self.plan.sessions[i].day = day;
        Some(day)
    }

    /// On a trip with a little training, long and hard sessions go to a day at home or become light.
    fn lighter_away(&mut self) {
        let Some(trip) = self.status.trip.filter(|t| t.trains) else { return };
        for i in self.open_from(self.status.today.max(trip.from)) {
            let s = &self.plan.sessions[i];
            let (day, kind) = (s.day, s.kind);
            if day > trip.to || s.causes.contains(&Cause::Trip) {
                continue;
            }
            let name = kind.name().to_lowercase();
            if kind.is_key() {
                let monday = super::monday(day).max(self.status.today);
                if let Some(to) = self.relocate(i, monday, self.sunday(day)) {
                    let text = format!(
                        "The {name} session moves from {} to {}, because you are away then.",
                        weekday(day),
                        weekday(to)
                    );
                    self.say_once(i, Cause::Trip, text);
                    continue;
                }
            }
            let how = if kind.is_hard() { "Easy instead of hard" } else { "Shorter" };
            self.lighten(i, 0.7);
            self.say_once(i, Cause::Trip, format!("{how}, because you are away."));
        }
    }

    fn ill(&mut self) {
        let today = self.status.today;
        for i in self.open_from(today) {
            let days = (self.plan.sessions[i].day - today).num_days();
            if days < 3 {
                self.plan.sessions[i].state = State::Dropped;
                self.say(i, "Rest, because you feel ill. Training does not help now. See a doctor if it is strong or does not pass.".into());
            } else if days < 10 && self.plan.sessions[i].changed.is_none() {
                self.lighten(i, 0.7);
                self.say(i, "Shorter and easy, to come back slowly after being ill.".into());
            }
        }
    }

    fn lighten(&mut self, i: usize, share: f64) {
        let targets = self.plan.setup.targets;
        let s = &self.plan.sessions[i];
        let mut lighter = s.clone();
        lighter.minutes =
            (s.minutes * share).max(if s.kind == Kind::WalkRun { s.minutes } else { 15.0 }).min(s.minutes);
        self.plan.sessions[i] = match s.kind {
            // Beginners keep their walk with jogs, only with fewer of them.
            Kind::WalkRun => s.scaled(share),
            Kind::Long | Kind::LongPace => {
                let (workout, purpose) = super::sessions::steady(Kind::Long, s.sport, lighter.minutes, &targets);
                Session { kind: Kind::Long, minutes: lighter.minutes.round(), workout, purpose, ..lighter }
            }
            _ => lighter.easier(&targets),
        };
    }

    /// Low readiness or sore legs change today's session only.
    fn tired_today(&mut self) {
        let today = self.status.today;
        let low = self.status.readiness.filter(|r| *r < LOW_READINESS);
        let sore = self.status.soreness >= 2;
        let Some(i) = self.at(today).filter(|i| self.plan.sessions[*i].is_open()) else { return };
        let s = &self.plan.sessions[i];
        if !(low.is_some() || sore) || s.kind == Kind::Event || s.causes.contains(&Cause::Tired) {
            return;
        }
        let cause = match (low, sore) {
            (Some(r), false) => format!("your readiness is low today ({r:.0} of 100)"),
            (Some(r), true) => format!("you are sore and your readiness is low today ({r:.0} of 100)"),
            _ => "you are sore today".into(),
        };
        if self.status.soreness >= 3 && !s.kind.is_key() {
            self.plan.sessions[i].state = State::Dropped;
            return self.say(i, format!("Rest, because {cause}. If a pain stays or gets worse, see a doctor."));
        }
        let (kind, name) = (s.kind, s.kind.name().to_lowercase());
        if kind.is_key() {
            let from = today + Days::new(if self.status.soreness >= 3 { 2 } else { 1 });
            if let Some(day) = self.relocate(i, from, self.sunday(today)) {
                return self.say_once(
                    i,
                    Cause::Tired,
                    format!("The {name} session moves to {}, because {cause}.", weekday(day)),
                );
            }
        }
        let how = if kind.is_hard() { "Easy instead of hard" } else { "Shorter" };
        self.lighten(i, 0.7);
        self.say_once(i, Cause::Tired, format!("{how}, because {cause}."));
    }

    /// The last seven days had far more than the plan wanted.
    fn after_too_much(&mut self, finished: &[Finished]) {
        let today = self.status.today;
        let recent = |d: NaiveDate| (1..=7).contains(&(today - d).num_days());
        let ride = self.plan.setup.aim.sport().is_ride();
        let same = |f: &&Finished| if ride { f.sport.is_ride() } else { f.sport.is_run() };
        let done: f64 = finished.iter().filter(|f| recent(f.day)).filter(same).map(|f| f.minutes).sum();
        let wanted: f64 =
            self.plan.sessions.iter().filter(|s| recent(s.day) && s.state != State::Dropped).map(|s| s.minutes).sum();
        if wanted < 40.0 || done < wanted * 1.4 {
            return;
        }
        let already = |s: &Session| s.causes.contains(&Cause::TooMuch);
        if self.plan.sessions.iter().any(|s| already(s) && (s.day - today).num_days().abs() <= 7) {
            return;
        }
        let next = self.open_from(today).into_iter().find(|i| self.plan.sessions[*i].kind.is_hard());
        if let Some(i) = next.filter(|i| (self.plan.sessions[*i].day - today).num_days() <= 4) {
            self.lighten(i, 1.0);
            let text = "Easy instead of hard, because the last seven days had much more than planned.";
            self.say_once(i, Cause::TooMuch, text.into());
        }
    }

    /// Seven days and more without training: the next two weeks start lower.
    fn after_a_break(&mut self, finished: &[Finished]) -> bool {
        let today = self.status.today;
        let begun = self.plan.sessions.first().map_or(today, |s| s.day);
        let last = finished.iter().map(|f| f.day).filter(|d| *d <= today).max().unwrap_or(begun).max(begun);
        let away = (today - last).num_days();
        let missed = self.plan.sessions.iter().filter(|s| s.state == State::Missed && s.day > last).count();
        if away < 7 || missed < 2 {
            return false;
        }
        let (first, second) = match away {
            7..=13 => (0.8, 1.0),
            14..=27 => (0.6, 0.8),
            _ => (0.5, 0.65),
        };
        for i in self.open_from(today) {
            let s = &self.plan.sessions[i];
            let ahead = (s.day - today).num_days();
            if ahead >= 14 || s.causes.contains(&Cause::Break) {
                continue;
            }
            let share = if ahead < 7 { first } else { second };
            if share < 1.0 {
                self.lighten(i, share);
                let text = format!(
                    "Easier and shorter after {away} days without training. It comes back sooner than it was built."
                );
                self.say_once(i, Cause::Break, text);
            }
        }
        let has_event = self.event_day().is_some_and(|e| (e - today).num_days() < 42);
        if away >= 28 && !self.plan.advice.iter().any(|a| a.contains("new plan")) {
            let text = if has_event {
                "After four weeks away, take the event as a day to enjoy, or make a new plan with a later one."
            } else {
                "After four weeks away, a new plan from where you are now fits better."
            };
            self.plan.advice.push(text.into());
            self.changes.push(Change { session: 0, text: text.into() });
        }
        true
    }
}

fn weekday(day: NaiveDate) -> String {
    day.format("%A").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{build, build::tests::setup, Aim};

    fn done(s: &Session) -> Finished {
        Finished { activity: format!("a{}", s.id), day: s.day, sport: s.sport, minutes: s.minutes }
    }

    fn on(today: NaiveDate) -> Status {
        Status { today, ..Status::default() }
    }

    /// A 10 km plan, a session of the kind in the third week, and everything before it done.
    fn until(kind: fn(Kind) -> bool) -> (Plan, usize, Vec<Finished>) {
        let p = build(&setup(Aim::Ten));
        let i = p.sessions.iter().position(|s| s.week == 3 && kind(s.kind)).unwrap();
        let list = p.sessions[..i].iter().map(done).collect();
        (p, i, list)
    }

    fn check(p: &Plan) {
        let open: Vec<_> = p.sessions.iter().filter(|s| s.is_open() || s.state == State::Done).collect();
        for w in open.windows(2) {
            assert!(w[0].day < w[1].day, "two on {}", w[1].day);
            let near = (w[1].day - w[0].day).num_days() == 1;
            assert!(!(near && w[0].kind.is_key() && w[1].kind.is_key()), "{} and {}", w[0].day, w[1].day);
        }
    }

    #[test]
    fn a_kept_plan_stays_as_it_is() {
        let (mut p, i, list) = until(Kind::is_hard);
        let before = p.clone();
        let today = p.sessions[i].day;
        assert!(adapt(&mut p, &list, &on(today)).is_empty());
        assert_eq!(p.kept(today), (i, i));
        assert_eq!(p.sessions[i..], before.sessions[i..]);
        assert_eq!(p.next(today).unwrap().id, before.sessions[i].id);
    }

    #[test]
    fn the_activity_of_a_session_can_be_set_by_hand() {
        let (mut p, i, list) = until(Kind::is_hard);
        let today = p.sessions[i].day;
        adapt(&mut p, &list, &on(today));
        let (last, before) = (p.sessions[i - 1].clone(), p.sessions[i - 2].id);
        assert!(last.state == State::Done && !last.by_hand);
        // None of them: it is not found again by itself.
        p.link(last.id, None, today);
        adapt(&mut p, &list, &on(today));
        let of = |p: &Plan, id: u32| p.sessions.iter().find(|s| s.id == id).unwrap().clone();
        assert!(of(&p, last.id).activity.is_none() && of(&p, last.id).state != State::Done);
        // The activity of another session: that one is open again.
        let taken = of(&p, before).activity.unwrap();
        p.link(last.id, Some(&taken), today);
        assert_eq!((of(&p, last.id).state, of(&p, last.id).activity), (State::Done, Some(taken)));
        assert_eq!((of(&p, before).state, of(&p, before).activity), (State::Missed, None));
    }

    #[test]
    fn a_missed_key_session_moves_and_an_easy_one_goes() {
        let (mut p, i, list) = until(Kind::is_hard);
        let (id, was) = (p.sessions[i].id, p.sessions[i].day);
        let changes = adapt(&mut p, &list, &on(was + Days::new(1)));
        assert_eq!(changes.len(), 1);
        assert!(changes[0].text.starts_with("Moved from Wednesday to Thursday"), "{changes:?}");
        assert_eq!(changes[0].session, id);
        check(&p);
        let again = adapt(&mut p, &list, &on(was + Days::new(1)));
        assert!(again.is_empty(), "{again:?}");

        let (mut p, i, list) = until(|k| k == Kind::Easy || k == Kind::Strides);
        let was = p.sessions[i].day;
        assert!(adapt(&mut p, &list, &on(was + Days::new(1))).is_empty());
        assert_eq!(p.sessions[i].state, State::Missed);
    }

    #[test]
    fn a_tired_day_is_no_hard_day() {
        let (p, i, list) = until(Kind::is_hard);
        let today = p.sessions[i].day;
        for status in [
            Status { readiness: Some(20.0), ..on(today) },
            Status { soreness: 2, ..on(today) },
            Status { soreness: 3, readiness: Some(10.0), ..on(today) },
        ] {
            let mut p = p.clone();
            let changes = adapt(&mut p, &list, &status);
            assert_eq!(changes.len(), 1, "{status:?}");
            assert!(changes[0].text.contains("because"));
            assert!(p.on(today).all(|s| !s.kind.is_hard()));
            check(&p);
            assert!(adapt(&mut p, &list, &status).is_empty(), "twice is the same");
        }
        let mut fine = p.clone();
        assert!(adapt(&mut fine, &list, &Status { readiness: Some(60.0), soreness: 1, ..on(today) }).is_empty());
    }

    #[test]
    fn illness_means_rest() {
        let (mut p, i, list) = until(Kind::is_hard);
        let today = p.sessions[i].day;
        let changes = adapt(&mut p, &list, &Status { ill: true, ..on(today) });
        assert!(changes.len() >= 3 && changes[0].text.contains("doctor"));
        assert!((0..3).all(|d| p.on(today + Days::new(d)).count() == 0));
        assert!((3..10).all(|d| p.on(today + Days::new(d)).all(|s| !s.kind.is_hard())));
        check(&p);
    }

    #[test]
    fn after_a_break_it_starts_lower() {
        let (p, i, list) = until(Kind::is_hard);
        for away in [8, 16, 30] {
            let mut p = p.clone();
            let today = p.sessions[i - 1].day + Days::new(away);
            let before = p.clone();
            let changes = adapt(&mut p, &list, &on(today));
            let sum = |p: &Plan| -> f64 {
                let near = |s: &&Session| s.day >= today && s.day < today + Days::new(7) && s.kind != Kind::Event;
                p.sessions.iter().filter(near).filter(|s| s.is_open()).map(|s| s.minutes).sum()
            };
            assert!(sum(&p) < sum(&before) * 0.9, "{away}: {} of {}", sum(&p), sum(&before));
            assert_eq!(changes.iter().any(|c| c.session == 0), away >= 28);
            assert!(p
                .sessions
                .iter()
                .filter(|s| s.is_open() && s.day < today + Days::new(7))
                .all(|s| !s.kind.is_hard()));
            check(&p);
            assert!(adapt(&mut p, &list, &on(today)).is_empty());
        }
    }

    #[test]
    fn sore_after_a_break_is_shorter_only_once() {
        let (mut p, i, list) = until(Kind::is_hard);
        let today = p.sessions.iter().find(|s| s.week == 5 && s.kind == Kind::Easy).unwrap().day;
        let status = Status { soreness: 2, ..on(today) };
        assert_eq!(list.len(), i);
        adapt(&mut p, &list, &status);
        let first = p.clone();
        assert!(p.on(today).any(|s| s.causes == [Cause::Break, Cause::Tired]), "{:?}", p.on(today).collect::<Vec<_>>());
        for _ in 0..3 {
            assert!(adapt(&mut p, &list, &status).is_empty());
        }
        assert_eq!(p, first);
    }

    #[test]
    fn busy_days_are_left_free() {
        let (mut p, i, list) = until(Kind::is_long);
        let day = p.sessions[i].day;
        let today = day - Days::new(5);
        let status = Status { busy: vec![day], ..on(today) };
        let changes = adapt(&mut p, &list[..i - 3], &status);
        assert!(!changes.is_empty());
        assert_eq!(p.on(day).count(), 0);
        check(&p);
    }

    #[test]
    fn a_trip_stays_free_or_light() {
        for trains in [false, true] {
            let (mut p, i, list) = until(Kind::is_long);
            let day = p.sessions[i].day;
            let trip = Trip { from: day - Days::new(2), to: day + Days::new(1), trains };
            let status = Status { trip: Some(trip), ..on(day - Days::new(5)) };
            let changes = adapt(&mut p, &list[..i - 3], &status);
            assert!(changes.iter().any(|c| c.text.contains("you are away")), "{changes:?}");
            let there: Vec<&Session> = p.sessions.iter().filter(|s| s.is_open() && trip.holds(s.day)).collect();
            assert!(there.iter().all(|s| trains && !s.kind.is_hard()), "{there:?}");
            check(&p);
            assert!(adapt(&mut p, &list[..i - 3], &status).is_empty());
        }
    }

    #[test]
    fn too_much_makes_the_next_hard_one_easy() {
        let (mut p, i, mut list) = until(Kind::is_hard);
        let today = p.sessions[i].day;
        list.push(Finished { activity: "x".into(), day: today - Days::new(1), sport: Sport::Run, minutes: 200.0 });
        let changes = adapt(&mut p, &list, &on(today));
        assert!(changes[0].text.contains("more than planned"), "{changes:?}");
        assert_eq!(p.sessions[i].kind, Kind::Easy);
    }

    #[test]
    fn a_year_of_chance_keeps_the_rules() {
        let mut x = 88_172_645_463_325_252u64;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as f64 / (1u64 << 53) as f64
        };
        for round in 0..60 {
            let aim = Aim::ALL[round % Aim::ALL.len()];
            let mut p = build(&crate::plan::Setup { days_per_week: 3 + (round % 4) as u8, ..setup(aim) });
            let end = p.end();
            let mut list: Vec<Finished> = Vec::new();
            let begin = p.sessions[0].day;
            for today in begin.iter_days().take_while(|d| *d <= end) {
                let status = Status {
                    today,
                    soreness: if next() < 0.1 { 2 + u8::from(next() < 0.3) } else { 0 },
                    readiness: (next() < 0.7).then(|| next() * 100.0),
                    ill: next() < 0.01,
                    busy: if next() < 0.1 { vec![today + Days::new((next() * 6.0) as u64)] } else { vec![] },
                    trip: (next() < 0.05).then(|| {
                        let from = today + Days::new((next() * 9.0) as u64);
                        Trip { from, to: from + Days::new((next() * 12.0) as u64), trains: next() < 0.5 }
                    }),
                };
                for c in adapt(&mut p, &list, &status) {
                    assert!(!c.text.is_empty());
                }
                check(&p);
                assert!(p.sessions.iter().filter(|s| s.is_open()).all(|s| s.day >= today));
                if next() < 0.75 {
                    list.extend(p.on(today).filter(|s| s.is_open()).map(done));
                }
            }
            if let Some(event) = aim.event() {
                assert!(event > 0.0 && p.sessions.iter().any(|s| s.kind == Kind::Event && s.day == end));
            }
        }
    }
}
