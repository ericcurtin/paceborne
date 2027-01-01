// SPDX-License-Identifier: Apache-2.0
//! Private places. What was recorded in them is left out of what is shared.

use super::maps::MapPage;
use crate::{
    model::App,
    ui::{
        map::{use_chart, Layers, Tap},
        parts::{Stepper, Switch},
    },
    ways,
};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    track::summarize,
    units::Units,
    Activity, Point,
};
use paceborne_formats::course::Course;
use paceborne_map::Overlay;
use paceborne_route::privacy::{cut, cut_line, Zone};
use paceborne_words::{rsx, say};

pub const KEY: &str = "hidden-places";

/// Nothing when they cannot be read. Then nothing may be shared either.
pub fn zones(app: App) -> Option<Vec<Zone>> {
    app.store().borrow().get(KEY).ok()
}

/// What is left out when something is shared, or a word to the user and nothing.
pub fn to_leave_out(app: App, private: bool) -> Option<Vec<Zone>> {
    if !private {
        return Some(Vec::new());
    }
    let zones = zones(app);
    if zones.is_none() {
        app.warn("Your private places could not be read, so nothing was shared.");
    }
    zones
}

/// The choice next to a share button. It is only there when something would be left out.
#[component]
pub fn LeaveOut(hidden: bool, on: Signal<bool>) -> Element {
    let mut on = on;
    if !hidden {
        return rsx! {};
    }
    rsx! { Switch { title: "Leave out private places", text: "The part in them is not in the file", on: on(), onchange: move |v| on.set(v) } }
}

/// An activity as others may see it. Its totals are those of the part that is left. Nothing when
/// all of it lies in private places.
pub fn shown(activity: &Activity, points: &[Point], zones: &[Zone]) -> Option<(Activity, Vec<Point>)> {
    let left = cut(points, zones);
    if left.len() == points.len() {
        return Some((activity.clone(), left));
    }
    let first = left.iter().find(|p| p.pos.is_some())?;
    let from = points.iter().find(|p| p.pos == first.pos).map_or(0, |p| p.t);
    let summary = summarize(&left);
    let activity =
        Activity { start_ms: activity.start_ms + i64::from(from), summary, laps: Vec::new(), ..activity.clone() };
    Some((activity, left))
}

/// A route without its private parts. Nothing when none is left.
pub fn shown_route(course: &Course, zones: &[Zone]) -> Option<Course> {
    let line: Vec<Pos> = course.places.iter().map(|p| p.pos).collect();
    if !touches(&line, zones) {
        return Some(course.clone());
    }
    let left: Vec<Pos> = cut_line(&line, zones).concat();
    let alt = |pos: Pos| course.places.iter().find(|p| p.pos == pos).and_then(|p| p.alt);
    (left.len() > 1).then(|| Course::new(&course.name, course.sport, left.into_iter().map(|p| (p, alt(p)))))
}

pub fn touches(line: &[Pos], zones: &[Zone]) -> bool {
    let left = cut_line(line, zones);
    line.len() > 1 && (left.len() != 1 || left[0].len() != line.len())
}

/// True when an activity leads through a private place.
pub fn is_hidden(app: App, id: &str) -> bool {
    let zones = zones(app).unwrap_or_default();
    if zones.is_empty() {
        return false;
    }
    let points = app.store().borrow().points(id).unwrap_or_default();
    touches(&points.iter().filter_map(|p| p.pos).collect::<Vec<_>>(), &zones)
}

/// Where the newest activity with a way began and ended.
fn ends(app: App) -> Option<(Pos, Pos)> {
    let store = app.store();
    let store = store.borrow();
    let all = app.activities.peek();
    all.iter().take(20).find_map(|a| {
        let points = store.points(&a.id).ok()?;
        points.iter().find_map(|p| p.pos).zip(points.iter().rev().find_map(|p| p.pos))
    })
}

#[component]
pub fn Private() -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let chart = use_chart();
    let mut all = use_signal(|| zones(app).unwrap_or_default());
    // A place with its radius, and its number when it is kept already.
    let mut draft = use_signal(|| None::<(Pos, f64, Option<usize>)>);
    let known = use_hook(|| ends(app));
    let look = move |pos: Pos, radius: f64| {
        let at = |angle: f64| pos.moved(angle, radius * 1.6);
        chart.fit(Bounds::of([at(0.0), at(90.0), at(180.0), at(270.0)]));
    };
    use_hook(|| {
        let area = Bounds::of(all.peek().iter().map(|z| z.place));
        match area {
            Some(_) if all.peek().len() == 1 => look(all.peek()[0].place, all.peek()[0].radius),
            Some(area) => chart.fit(Some(area)),
            None => match ways::last_place(app) {
                Some(pos) => chart.go(pos, 14.6),
                None => chart.go(Pos::new(48.0, 9.0), 4.2),
            },
        }
    });
    let layers = use_memo(move || {
        let (all, draft) = (all.read(), *draft.read());
        let mut out = Vec::new();
        let kept = all.iter().enumerate().filter(|(i, _)| draft.is_none_or(|d| d.2 != Some(*i)));
        for (pos, radius) in kept.map(|(_, z)| (z.place, z.radius)).chain(draft.map(|d| (d.0, d.1))) {
            out.push(Overlay::Circle { pos, radius });
            out.push(Overlay::Pin { pos, text: String::new() });
        }
        Layers::new(out)
    });
    let mut keep = move |next: Vec<Zone>, text: &str| {
        if app.store().borrow().put(KEY, &next).is_err() {
            return app.warn("The place could not be saved. Is the storage full?");
        }
        all.set(next);
        draft.set(None);
        app.say(text);
    };
    let tap = move |tap: Tap| {
        let hit = all.peek().iter().position(|z| z.place.distance(tap.pos) < z.radius.max(tap.reach));
        let next = match hit {
            Some(i) => (all.peek()[i].place, all.peek()[i].radius, Some(i)),
            None => (tap.pos, 200.0, None),
        };
        // A place that was not saved yet moves to where the finger is.
        let radius = draft.peek().filter(|d| d.2.is_none() && hit.is_none()).map_or(next.1, |d| d.1);
        draft.set(Some((next.0, radius, next.2)));
    };
    let mut choose = move |pos: Pos| {
        draft.set(Some((pos, 200.0, None)));
        look(pos, 200.0);
    };
    let count = all.read().len();
    let now = *draft.read();
    rsx! {
        MapPage { chart, title: "Private places", label: "Map of the private places. Enter chooses the middle.", layers: layers(), ontap: tap,
            if let Some((pos, radius, number)) = now {
                p { class: "muted", "Everything within this distance is left out of what you share." }
                Stepper { label: "Distance around the place", text: around(units, radius), onstep: move |d: i32| {
                    let step = if units == Units::Metric { 50.0 } else { 45.72 };
                    let next = (radius + f64::from(d) * if radius >= step * 10.0 { step * 2.0 } else { step }).clamp(step * 2.0, step * 40.0);
                    draft.set(Some((pos, next, number)));
                } }
                div { class: "actions",
                    if let Some(i) = number {
                        button { class: "button second", onclick: move |_| { let mut next = all.peek().clone(); next.remove(i); keep(next, "This place is no longer hidden."); }, "Delete" }
                    } else {
                        button { class: "button second", onclick: move |_| draft.set(None), "Cancel" }
                    }
                    button { class: "button lamp", onclick: move |_| {
                        let mut next = all.peek().clone();
                        match number {
                            // The same circle stays when nothing was changed.
                            Some(i) if next[i].radius == radius => {}
                            Some(i) => next[i] = Zone::new(pos, radius),
                            None => next.push(Zone::new(pos, radius)),
                        }
                        keep(next, "This place is left out of what you share.");
                    }, "Save" }
                }
            } else {
                p { class: "muted",
                    if count == 0 { "Hide your home or your work. What you recorded there is left out of the files and activities that you share. Touch the map to choose a place." }
                    else { "Touch a place to change it, or the map to add another one." }
                }
                if let Some((from, to)) = known {
                    div { class: "actions",
                        button { class: "button second", onclick: move |_| choose(from), if from.distance(to) < 150.0 { "Where my last activity began" } else { "My last start" } }
                        if from.distance(to) >= 150.0 {
                            button { class: "button second", onclick: move |_| choose(to), "My last end" }
                        }
                    }
                }
                p { class: "fine", "The places stay on this device. The part that is left out is larger than the circle and its middle is moved, so that the ends of your ways do not point to the place." }
            }
        }
    }
}

fn around(units: Units, meters: f64) -> String {
    if units == Units::Metric {
        say!("{meters:.0} m")
    } else {
        say!("{:.0} yd", meters / 0.9144)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_say_nothing_of_a_private_place() {
        let home = Pos::new(-48.9, -12.3);
        let points: Vec<Point> = (0..900u32)
            .map(|i| Point {
                t: i * 1000,
                pos: Some(home.moved(60.0, f64::from(i) * 3.0)),
                dist: f64::from(i) * 3.0,
                moving: true,
                ..Point::default()
            })
            .collect();
        let whole = Activity { start_ms: 5_000_000, summary: summarize(&points), ..Activity::default() };
        let zones = [Zone::new(home, 200.0)];
        let (a, left) = shown(&whole, &points, &zones).unwrap();
        assert!(left.iter().all(|p| p.pos.unwrap().distance(home) > 200.0));
        assert!(a.summary.meters < whole.summary.meters - 190.0 && a.start_ms > whole.start_ms + 60_000);
        assert_eq!((left[0].t, left[0].dist), (0, 0.0));
        assert!(shown(&whole, &points[..40], &zones).is_none());
        assert_eq!(shown(&whole, &points, &[]).unwrap().1.len(), points.len());

        let course = Course::new("Out", Default::default(), points.iter().map(|p| (p.pos.unwrap(), Some(5.0))));
        let open = shown_route(&course, &zones).unwrap();
        assert!(open.meters() < course.meters() - 190.0 && open.places[0].alt == Some(5.0));
        assert_eq!(shown_route(&course, &[]).unwrap(), course);
    }
}
