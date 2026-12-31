// SPDX-License-Identifier: Apache-2.0
//! Makes what is shared out of an activity. Everything that is to stay secret is taken out here, on
//! the device, so the server never gets it.

use crate::types::*;
use paceborne_core::{
    geo::simplify,
    track::{summarize, Activity, Point},
};
use paceborne_route::privacy::{cut, Zone};
use serde::{Deserialize, Serialize};

/// What is left away. The start says as little as possible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hide {
    pub heart: bool,
    pub power: bool,
    pub energy: bool,
    pub hour: bool,
    pub way: bool,
    pub gear: bool,
    pub note: bool,
}

impl Default for Hide {
    fn default() -> Hide {
        Hide { heart: true, power: false, energy: true, hour: false, way: false, gear: false, note: true }
    }
}

const DAY: i64 = 86_400_000;

/// Between two points that are sent.
const STEP_MS: u32 = 3000;

/// The activity and its track as they leave the device.
pub fn shared(
    activity: &Activity,
    points: &[Point],
    zones: &[Zone],
    hide: Hide,
    effort: Option<f64>,
) -> (Shared, Vec<Spot>) {
    let left = cut(points, zones);
    let is_cut = left.len() != points.len() || left.last().map(|p| p.t) != points.last().map(|p| p.t);
    // When something is hidden, the totals must not tell how much.
    let sum = if is_cut { summarize(&left) } else { activity.summary.clone() };
    let first = left.first().map_or(0, |a| points.iter().find(|p| p.pos == a.pos && p.alt == a.alt).map_or(0, |p| p.t));
    let start = activity.start_ms + if is_cut { i64::from(first) } else { 0 };
    let offset = i64::from(activity.offset_min) * 60_000;
    // The middle of the day, so that no clock moves it to another date.
    let start_ms = if hide.hour { (start + offset).div_euclid(DAY) * DAY + DAY / 2 - offset } else { start };
    let whole = |v: Option<f64>, hidden: bool| v.filter(|_| !hidden).map(f64::round);
    let shared = Shared {
        key: activity.id.clone(),
        sport: activity.sport,
        // A name made from the hour would tell it.
        name: if hide.hour && activity.name.is_empty() { activity.sport.name().into() } else { activity.title() },
        note: if hide.note { String::new() } else { activity.note.clone() },
        start_ms,
        offset_min: activity.offset_min,
        hour_hidden: hide.hour,
        race: activity.race,
        meters: sum.meters.round(),
        moving_s: sum.moving_s.round(),
        elapsed_s: sum.elapsed_s.round(),
        ascent: whole(sum.ascent, false),
        avg_heart: whole(sum.avg_heart, hide.heart),
        avg_power: whole(sum.avg_power, hide.power),
        kcal: whole(sum.kcal, hide.energy || is_cut),
        effort: whole(effort, is_cut),
        gear: activity.gear.clone().filter(|_| !hide.gear),
        missions: finished(activity),
    };
    let spots = if hide.way { Vec::new() } else { spots(&left, hide.heart) };
    (shared, spots)
}

/// The missions that were finished on it.
fn finished(activity: &Activity) -> Vec<String> {
    let more = activity.extra.get("more_missions").and_then(|m| m.as_array()).into_iter().flatten();
    let all = activity.extra.get("mission").into_iter().chain(more);
    all.filter(|m| m["finished"] == true).filter_map(|m| Some(m["mission"].as_str()?.to_string())).collect()
}

/// Every few seconds one place, rounded to what satellites can know.
pub fn spots(points: &[Point], hide_heart: bool) -> Vec<Spot> {
    let with: Vec<&Point> = points.iter().filter(|p| p.pos.is_some()).collect();
    let mut step = STEP_MS;
    if let Some(last) = with.last() {
        step = step.max(last.t / crate::MOST_POINTS as u32 + 1);
    }
    let mut out = Vec::new();
    let mut next = 0;
    for (i, p) in with.iter().enumerate() {
        let Some(pos) = p.pos.filter(|_| p.t >= next || i + 1 == with.len()) else { continue };
        next = p.t + step;
        out.push(Spot {
            t: (p.t as f32 / 100.0).round() / 10.0,
            lat: (pos.lat * 1e5).round() / 1e5,
            lon: (pos.lon * 1e5).round() / 1e5,
            alt: p.alt.map(f32::round),
            d: p.dist.round() as f32,
            heart: p.heart.filter(|_| !hide_heart),
        });
    }
    out
}

/// A way in at most so many places, for a small picture.
pub fn small(points: &[Spot], most: usize) -> Vec<paceborne_core::geo::Pos> {
    let line: Vec<_> = points.iter().map(|p| paceborne_core::geo::Pos { lat: p.lat, lon: p.lon }).collect();
    let mut meters = 10.0;
    loop {
        let keep = simplify(&line, meters);
        if keep.len() <= most || meters > 1e6 {
            return keep.into_iter().map(|i| line[i]).collect();
        }
        meters *= 1.6;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::{geo::Pos, Sport};

    fn home() -> Pos {
        Pos { lat: 1.0, lon: 2.0 }
    }

    /// 3 km away from home at 3 m a second.
    fn run() -> (Activity, Vec<Point>) {
        let points: Vec<Point> = (0..1000)
            .map(|i| Point {
                t: i * 1000,
                pos: Some(home().moved(90.0, f64::from(i) * 3.0)),
                dist: f64::from(i) * 3.0,
                heart: Some(150),
                moving: true,
                ..Default::default()
            })
            .collect();
        let activity = Activity {
            id: "a".into(),
            sport: Sport::Run,
            start_ms: 1_700_000_000_000,
            offset_min: 60,
            note: "Door code 1234".into(),
            summary: summarize(&points),
            ..Default::default()
        };
        (activity, points)
    }

    #[test]
    fn says_which_missions_were_finished() {
        let (mut activity, points) = run();
        let told = |a: &Activity| shared(a, &points, &[], Hide::default(), None).0.missions;
        assert!(told(&activity).is_empty());
        let outcome = |id: &str, finished: bool| serde_json::json!({ "mission": id, "finished": finished });
        activity.extra.insert("mission".into(), outcome("one", true));
        activity
            .extra
            .insert("more_missions".into(), serde_json::json!([outcome("two", true), outcome("three", false)]));
        assert_eq!(told(&activity), ["one", "two"]);
    }

    #[test]
    fn nothing_secret_is_in_what_is_sent() {
        let (activity, points) = run();
        let zone = Zone::new(home(), 200.0);
        let (shared, spots) = shared(&activity, &points, &[zone], Hide { hour: true, ..Hide::default() }, None);
        assert!(spots.iter().all(|s| Pos { lat: s.lat, lon: s.lon }.distance(home()) > 199.0));
        assert!(spots.iter().all(|s| s.heart.is_none()));
        assert!(shared.meters < 2800.0 && shared.meters > 1500.0, "{}", shared.meters);
        assert_eq!((spots[0].t, spots[0].d), (0.0, 0.0));
        assert_eq!((shared.avg_heart, shared.kcal), (None, None));
        assert_eq!(shared.name, "Run");
        assert_eq!((shared.start_ms + 3_600_000) % DAY, DAY / 2);
        assert!(!serde_json::to_string(&(shared, spots)).unwrap().contains("1234"));
    }

    #[test]
    fn the_start_moves_with_the_cut() {
        let (activity, points) = run();
        let (shared, _) = shared(&activity, &points, &[Zone::new(home(), 200.0)], Hide::default(), None);
        assert!(shared.start_ms >= activity.start_ms + 60_000);
    }

    #[test]
    fn without_zones_the_totals_stay() {
        let (activity, points) = run();
        let (shared, spots) = shared(&activity, &points, &[], Hide { heart: false, ..Hide::default() }, Some(40.2));
        assert_eq!(shared.meters, 2997.0);
        assert_eq!((shared.avg_heart, shared.effort), (Some(150.0), Some(40.0)));
        assert!((330..=336).contains(&spots.len()), "{}", spots.len());
        assert!(small(&spots, 60).len() <= 60);
    }
}
