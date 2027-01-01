// SPDX-License-Identifier: Apache-2.0
//! The routes of the user: kept, planned, read from files and written to them.

use crate::{atlas::Shelf, model::App, system};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    track::Point,
    workout::Workout,
    Sport,
};
use paceborne_formats::{course::Course, fit, gpx, tcx};
use paceborne_map::Missing;
use paceborne_route::{
    cues,
    plan::{area_around, area_for_loops, router, straight, Land, Plan, PlanError},
    search::{Mix, NoWay},
    Mode, Pace, Profile,
};
use paceborne_words::say;
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc};

/// A route that is kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub id: String,
    pub course: Course,
    /// Metres up, where the heights are known.
    pub up: Option<f64>,
    pub seconds: f64,
    /// The places that were touched, so that it can be changed.
    pub through: Vec<Pos>,
    pub profile: Profile,
    /// The ground: from the planner, or looked up under the line.
    pub mix: Option<Mix>,
    pub starred: bool,
    pub made_ms: i64,
}

impl Saved {
    pub fn new(name: &str, plan: &Plan, through: Vec<Pos>, profile: Profile) -> Saved {
        let mut course = plan.course.clone();
        course.name = name.into();
        let made_ms = paceborne_tracker::link::now_ms();
        Saved {
            id: format!("route-{made_ms}"),
            course,
            up: plan.profile.as_ref().map(|p| p.up),
            seconds: plan.seconds,
            through,
            profile,
            mix: (!profile.straight).then_some(plan.mix),
            starred: false,
            made_ms,
        }
    }

    /// From a file or an activity.
    pub fn from_course(mut course: Course, number: usize) -> Saved {
        if !course.cues.iter().any(|c| c.turn.is_way()) {
            cues::from_line(&mut course);
        }
        let made_ms = paceborne_tracker::link::now_ms();
        let heights: Vec<f64> = course.places.iter().filter_map(|p| p.alt).map(f64::from).collect();
        let up = (heights.len() > course.places.len() / 2).then(|| climb(&heights));
        Saved {
            id: format!("route-{made_ms}-{number}"),
            seconds: Pace::usual(course.sport).seconds(course.meters(), None),
            profile: Profile::new(Mode::for_sport(course.sport)),
            course,
            up,
            made_ms,
            ..Saved::default()
        }
    }

    pub fn copy(&self) -> Saved {
        let mut other = Saved { made_ms: paceborne_tracker::link::now_ms(), starred: false, ..self.clone() };
        other.id = format!("route-{}", other.made_ms);
        other.course.name = say!("{}, copy", self.course.name);
        other
    }

    /// The way of an activity, to go it again.
    pub fn from_track(name: &str, sport: Sport, points: &[Point]) -> Option<Saved> {
        // Standing still, the positions wander about. A step of some metres leaves that out.
        let mut last = None::<Pos>;
        let ways = points.iter().filter_map(|p| Some((p.pos?, p.alt))).filter(|(pos, _)| {
            let far = last.is_none_or(|l| l.distance(*pos) >= 8.0);
            if far {
                last = Some(*pos);
            }
            far
        });
        let course = Course::new(name, sport, ways);
        (course.places.len() > 1 && course.meters() > 20.0).then(|| Saved::from_course(course, 0))
    }

    /// Takes over the places with names from the route as it was, as far as they are still on it.
    pub fn take_places(&mut self, old: &Course) {
        for cue in old.cues.iter().filter(|c| !c.turn.is_way()) {
            let near = self.course.places.iter().any(|p| p.pos.distance(cue.pos) < 60.0);
            if near {
                self.course.add_place(cue.clone());
            }
        }
    }

    pub fn line(&self) -> Vec<Pos> {
        self.course.places.iter().map(|p| p.pos).collect()
    }
}

/// Metres up. Steps below three metres are noise of the heights.
fn climb(heights: &[f64]) -> f64 {
    let (mut up, mut low) = (0.0, heights.first().copied().unwrap_or(0.0));
    for &h in heights {
        if h > low + 3.0 {
            up += h - low;
            low = h;
        } else {
            low = low.min(h);
        }
    }
    up
}

const KEY: &str = "routes";

/// All routes of the user, the newest first.
#[derive(Clone, Copy, PartialEq)]
pub struct Book {
    app: App,
    pub routes: Signal<Vec<Saved>>,
    /// The route for the next recording.
    pub chosen: Signal<Option<String>>,
    /// A time to reach on a route: its name tag and the seconds.
    pub paced: Signal<Option<(String, f64)>>,
}

impl Book {
    pub fn create(app: App) -> Book {
        let sample = *app.sample.peek();
        let routes = if sample { crate::town::routes() } else { app.store().borrow().get(KEY).unwrap_or_default() };
        Book { app, routes: Signal::new(routes), chosen: Signal::new(None), paced: Signal::new(None) }
    }

    /// Reads the kept routes again, as after bringing back a backup.
    pub fn reload(mut self) {
        if !*self.app.sample.peek() {
            self.routes.set(self.app.store().borrow().get(KEY).unwrap_or_default());
        }
    }

    /// Keeps routes that came with other files, except those that are here already.
    pub fn add(self, courses: &[Course]) {
        for (i, course) in courses.iter().enumerate().rev() {
            let known = |r: &Saved| r.course.name == course.name && (r.course.meters() - course.meters()).abs() < 1.0;
            if course.places.len() > 1 && !self.routes.peek().iter().any(known) {
                self.keep(Saved::from_course(course.clone(), i));
            }
        }
    }

    pub fn get(self, id: &str) -> Option<Saved> {
        self.routes.read().iter().find(|r| r.id == id).cloned()
    }

    /// The route for the next recording.
    pub fn course(self) -> Option<Course> {
        self.get(self.chosen.peek().as_deref()?).map(|r| r.course)
    }

    /// The seconds to reach on the route for the next recording.
    pub fn goal(self) -> Option<f64> {
        let chosen = self.chosen.read();
        self.paced.read().as_ref().filter(|p| chosen.as_ref() == Some(&p.0)).map(|p| p.1)
    }

    fn change(mut self, change: impl FnOnce(&mut Vec<Saved>)) -> bool {
        let before = self.routes.peek().clone();
        change(&mut self.routes.write());
        let fine = *self.app.sample.peek() || self.app.store().borrow().put(KEY, &*self.routes.peek()).is_ok();
        if !fine {
            self.routes.set(before);
            self.app.warn("The route could not be saved. Is the storage full?");
        }
        fine
    }

    /// Looks up the ground of a route that was not made by the planner.
    pub fn survey(self, maps: Arc<Shelf>, id: &str) {
        let Some(route) = self.routes.peek().iter().find(|r| r.id == id && r.mix.is_none()).cloned() else { return };
        dioxus::core::spawn_forever(async move {
            let line = route.line();
            let Some(mix) = survey(maps, line.clone()).await else { return };
            self.change(|all| {
                if let Some(r) = all.iter_mut().find(|r| r.id == route.id && r.line() == line) {
                    r.mix = Some(mix);
                }
            });
        });
    }

    /// Adds a route or replaces the one with the same name tag.
    pub fn keep(self, route: Saved) -> bool {
        self.change(|all| match all.iter_mut().find(|r| r.id == route.id) {
            Some(old) => *old = route,
            None => all.insert(0, route),
        })
    }

    pub fn delete(mut self, id: &str) -> bool {
        if self.chosen.peek().as_deref() == Some(id) {
            self.chosen.set(None);
        }
        self.change(|all| all.retain(|r| r.id != id))
    }

    /// Reads routes from the text of a file. Gives their number, or nothing if there is none in it.
    pub fn read(self, name: &str, bytes: &[u8]) -> Option<usize> {
        let courses = courses(name, bytes)?;
        let n = courses.len();
        for (i, course) in courses.into_iter().enumerate().rev() {
            if !self.keep(Saved::from_course(course, i)) {
                return None;
            }
        }
        (n > 0).then_some(n)
    }
}

/// The routes in a file.
pub fn courses(name: &str, bytes: &[u8]) -> Option<Vec<Course>> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_ascii_lowercase();
    let found = if fit::is_fit(bytes) {
        fit::read(bytes)
    } else if head.contains("trainingcenterdatabase") {
        tcx::read(bytes)
    } else {
        gpx::read(bytes)
    };
    let found = found.ok()?;
    let mut courses = found.courses;
    // Many programs write a route as a track without times.
    courses.extend(found.recordings.into_iter().map(|r| {
        let ways = r.points.iter().filter_map(|p| Some((p.pos?, p.alt)));
        Course::new(&r.activity.name, r.activity.sport, ways)
    }));
    courses.retain(|c| c.places.len() > 1 && c.meters() > 20.0);
    for course in courses.iter_mut().filter(|c| c.name.trim().is_empty()) {
        course.name = Path::new(name).file_stem().map_or("Route".into(), |s| s.to_string_lossy().into_owned());
    }
    Some(courses)
}

/// A name for a file from the name of a route.
pub fn file_name(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let short: String =
        plain.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-").chars().take(48).collect();
    if short.is_empty() {
        "route".into()
    } else {
        short
    }
}

/// Writes a file to the folder for sharing and hands it to the system.
pub fn share_file(app: App, name: &str, kind: &str, text: impl AsRef<[u8]>) {
    let to = system::share_dir().join(name);
    if std::fs::write(&to, text).is_err() {
        return app.warn("The file could not be written. Is the storage full?");
    }
    let what = if system::IS_PHONE { "share" } else { "save" };
    system::ask(serde_json::json!({ "do": what, "name": name, "type": kind }));
}

pub fn share_gpx(app: App, course: &Course, private: bool) {
    let Some(course) = seen(app, course, private) else { return };
    share_file(app, &format!("{}.gpx", file_name(&course.name)), "application/gpx+xml", gpx::write_course(&course));
}

pub fn share_tcx(app: App, course: &Course, private: bool) {
    let Some(course) = seen(app, course, private) else { return };
    let name = format!("{}.tcx", file_name(&course.name));
    share_file(app, &name, "application/vnd.garmin.tcx+xml", tcx::write_course(&course));
}

pub fn share_fit(app: App, course: &Course, private: bool) {
    let Some(course) = seen(app, course, private) else { return };
    let name = format!("{}.fit", file_name(&course.name));
    share_file(app, &name, "application/octet-stream", fit::write_course(&course));
}

/// A workout for the watch or bike computer that takes such files.
pub fn share_workout(app: App, workout: &Workout, sport: Sport) {
    let name = format!("{}.fit", file_name(&workout.name));
    share_file(
        app,
        &name,
        "application/octet-stream",
        fit::write_workout(workout, sport, paceborne_tracker::link::now_ms()),
    );
}

/// The route as it leaves the device.
pub fn seen(app: App, course: &Course, private: bool) -> Option<Course> {
    let zones = crate::screens::private::to_leave_out(app, private)?;
    let left = crate::screens::private::shown_route(course, &zones);
    if left.is_none() {
        app.warn("All of this route lies in your private places.");
    }
    left
}

/// What the planner is asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub places: Vec<Pos>,
    /// Metres of a round trip from the first place.
    pub round: Option<f64>,
    pub profile: Profile,
    pub pace: Pace,
}

/// The network that was used last. Most wishes are about the same area.
pub type LandShelf = std::sync::Mutex<Option<(Bounds, Arc<Land>)>>;

fn land_of(shelf: &Shelf, area: Bounds) -> Result<Arc<Land>, PlanError> {
    let corners = [Pos::new(area.south, area.west), Pos::new(area.north, area.east)];
    let mut last = shelf.land.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, land)) =
        last.as_ref().filter(|(known, land)| land.gaps == 0 && corners.iter().all(|c| known.contains(*c)))
    {
        return Ok(land.clone());
    }
    let land = Arc::new(Land::load(&shelf.maps(), area)?);
    *last = Some((area, land.clone()));
    Ok(land)
}

/// The ground under a line that came from elsewhere. Nothing where the map is not here.
pub async fn survey(shelf: Arc<Shelf>, line: Vec<Pos>) -> Option<Mix> {
    let (send, answer) = tokio::sync::oneshot::channel();
    let work = move || {
        let land = area_around(&line).and_then(|area| land_of(&shelf, area).ok());
        let mix = land.map(|land| (land.gaps, Mix::under(&land.graph, &line)));
        // With a part of the map missing, the unknown may be only that.
        let _ = send.send(mix.filter(|(gaps, m)| *gaps == 0 || m.unknown < m.meters * 0.1).map(|m| m.1));
    };
    std::thread::Builder::new().name("ground".into()).spawn(work).ok()?;
    answer.await.ok().flatten()
}

/// Works out routes. Takes a second or more when the area is new.
pub fn plan(shelf: &Shelf, wish: &Wish) -> Result<Vec<Arc<Plan>>, PlanError> {
    if wish.profile.straight && wish.round.is_none() {
        return Ok(vec![Arc::new(straight(&shelf.maps(), &wish.places, &wish.pace)?)]);
    }
    let area = match wish.round {
        Some(meters) => wish.places.first().and_then(|p| area_for_loops(*p, meters)),
        None => area_around(&wish.places),
    }
    .ok_or(PlanError::NoWay(NoWay::Few))?;
    let maps = shelf.maps();
    let land = land_of(shelf, area)?;
    let mut router = router(&land, wish.profile, None);
    let plans = match wish.round {
        Some(meters) => land.loops(&maps, &mut router, wish.places[0], meters, 3, &wish.pace)?,
        None => vec![land.route(&maps, &mut router, &wish.places, &wish.pace)?],
    };
    Ok(plans.into_iter().map(Arc::new).collect())
}

/// Why there is no route, in words for the screen.
pub fn trouble(e: &PlanError) -> String {
    match e {
        PlanError::TooLarge => "These places are too far apart for one route.".into(),
        PlanError::NoMap(Missing::Off) => {
            "The map is switched off. Routes are worked out from it on this device.".into()
        }
        PlanError::NoMap(_) => "The map of this area is not on this device, and it could not be loaded.".into(),
        PlanError::NoWay(NoWay::Far(0)) => "There is no street or path near the start.".into(),
        PlanError::NoWay(NoWay::Far(i)) => say!("There is no street or path near place {}.", i + 1),
        PlanError::NoWay(NoWay::Apart(i)) => say!("No street or path leads to place {}.", i + 1),
        PlanError::NoWay(NoWay::Few) => "No round trip was found here. Try another start or distance.".into(),
    }
}

/// The sport that goes with a way of moving.
pub fn sport_of(mode: Mode) -> Sport {
    match mode {
        Mode::Run => Sport::Run,
        Mode::Walk => Sport::Walk,
        Mode::Hike => Sport::Hike,
        Mode::Ride => Sport::Ride,
        Mode::Gravel => Sport::GravelRide,
    }
}

/// The speed of the user, from the last activities of the sport.
pub fn pace_of(app: App, sport: Sport) -> Pace {
    let store = app.store();
    let store = store.borrow();
    let past: Vec<_> = app
        .activities
        .peek()
        .iter()
        .filter(|a| a.sport == sport)
        .take(10)
        .filter_map(|a| store.points(&a.id).ok())
        .collect();
    Pace::from_past(sport, past.iter().map(Vec::as_slice)).unwrap_or_else(|| Pace::usual(sport))
}

/// Where the user was last, from the newest activity with a way.
pub fn last_place(app: App) -> Option<Pos> {
    let store = app.store();
    let store = store.borrow();
    let all = app.activities.peek();
    all.iter().take(20).find_map(|a| store.points(&a.id).ok()?.iter().find_map(|p| p.pos))
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_formats::course::{Cue, Turn};

    #[test]
    fn files_get_plain_names() {
        assert_eq!(file_name("Round the lake / 5 km"), "Round-the-lake-5-km");
        assert_eq!(file_name("../.."), "route");
    }

    #[test]
    fn small_steps_are_no_climb() {
        assert_eq!(climb(&[10.0, 11.0, 10.0, 11.5, 10.2]), 0.0);
        assert_eq!(climb(&[10.0, 20.0, 15.0, 25.0]), 20.0);
    }

    #[test]
    fn a_route_survives_a_file() {
        let made = crate::town::routes().remove(0);
        let text = gpx::write_course(&made.course);
        let back = gpx::read(text.as_bytes()).unwrap().courses.remove(0);
        assert!((back.meters() - made.course.meters()).abs() < 5.0);
        assert_eq!(back.name, made.course.name);
    }

    #[test]
    fn named_places_do_not_hide_the_turns() {
        let start = Pos::new(53.0, -6.0);
        let corner = start.moved(0.0, 300.0);
        let leg = |from: Pos, way: f64| (0..30).map(move |i| (from.moved(way, f64::from(i) * 10.0), None));
        let mut course = Course::new("Corner", Sport::Run, leg(start, 0.0).chain(leg(corner, 90.0)));
        course.add_place(Cue { pos: start.moved(0.0, 100.0), name: "Old pump".into(), ..Cue::default() });
        let turns: Vec<Turn> = Saved::from_course(course, 0).course.cues.iter().map(|c| c.turn).collect();
        assert_eq!(turns, [Turn::Note, Turn::Right]);
    }
}
