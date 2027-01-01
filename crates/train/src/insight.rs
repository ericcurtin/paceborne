// SPDX-License-Identifier: Apache-2.0
//! Everything that is worked out once from the points of an activity and then kept, and what a
//! whole history says without reading any points again.

use crate::{
    athlete::Athlete,
    best::{self, Kind, Mark, Records},
    courses::{self, Shape},
    drift::{drift, Drift},
    effort::{self, Effort},
    fitness::Loads,
    grade,
    race::{self, Prediction, Shown},
    rest::{self, Fall},
    totals::Entry,
    vo2::{self, Estimate},
    zones::{intensity_minutes, intensity_minutes_by_sport, IntensityMinutes, Zones},
};
use chrono::NaiveDate;
use paceborne_core::{
    edit::BY_STEPS,
    sport::Sport,
    track::{Activity, Point},
};
use serde::{Deserialize, Serialize};

/// Goes up when a method changes, so that kept values are worked out again.
const VERSION: u32 = 6;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Insight {
    /// The name of the activity.
    pub id: String,
    /// What went in, see `stamp`.
    pub stamp: String,
    pub entry: Entry,
    pub race: bool,
    pub effort: Option<Effort>,
    pub intensity: IntensityMinutes,
    pub vo2: Option<Estimate>,
    /// Seconds in each heart-rate zone.
    pub heart_zones: Vec<f64>,
    pub marks: Vec<Mark>,
    pub shape: Option<Shape>,
    /// Best mean power by seconds.
    pub power: Vec<(u32, f64)>,
    /// Mean speed on level ground for the same effort.
    pub flat_speed: Option<f64>,
    /// How the heart kept up, for long even sessions.
    pub drift: Option<Drift>,
    /// How quickly the heart calmed down after an effort.
    pub rest: Option<Fall>,
}

/// Changes when the activity or what is known about the person changes. Small changes of the
/// person, as of the weight from day to day, do not count.
pub fn stamp(a: &Activity, who: &Athlete) -> String {
    let round = |v: Option<f64>, step: f64| v.map_or(-1, |v| (v / step).round() as i64);
    let sum = |limits: Option<[f64; 5]>| limits.map_or(0, |l| l.iter().fold(0, |sum, v| sum * 251 + *v as i64));
    let own = sum(who.own_heart);
    let zones = who.in_sport(a.sport);
    let ride = if zones == *who {
        String::new()
    } else {
        let max = round(who.ride_max_heart, 1.0);
        format!(".ride-{}-{max}-{}", sum(zones.own_heart), round(zones.threshold_heart, 1.0))
    };
    let left_out = if is_left_out(a) { ".no-records" } else { "" };
    let apart = if a.sport.has_own_records() { ".apart" } else { "" };
    let official = official(a).map_or(String::new(), |(m, s)| format!(".{m:.0}-{s:.0}"));
    format!(
        "{VERSION}.{own}.{:?}.{}.{:.0}.{:.0}.{}.{}.{}.{}.{}.{}.{}{left_out}{official}{ride}{apart}",
        a.sport,
        crate::day_of(a),
        a.summary.meters,
        a.summary.moving_s,
        a.felt.unwrap_or(0),
        u8::from(a.race),
        round(who.rest_heart(), 3.0),
        round(who.max_heart().map(|m| m.value), 2.0),
        round(who.threshold_heart, 1.0),
        round(who.threshold_speed, 0.1),
        round(who.threshold_power, 5.0),
    )
}

/// The key in `Activity::extra` of an activity that sets no records.
pub const NO_RECORDS: &str = "no_records";

/// The person left it out, or its speed was typed in or estimated from steps, and not measured.
pub fn is_left_out(a: &Activity) -> bool {
    let has = |key: &str| a.extra.get(key).and_then(|v| v.as_bool()) == Some(true);
    has(NO_RECORDS) || has("pace_by_hand") || has(BY_STEPS)
}

/// The key in `Activity::extra` of the metres and seconds in the list of results of a race.
pub const OFFICIAL: &str = "official";

/// The official distance and time of a race.
pub fn official(a: &Activity) -> Option<(f64, f64)> {
    let (meters, seconds) = serde_json::from_value(a.extra.get(OFFICIAL)?.clone()).ok()?;
    (a.race && meters > 0.0 && seconds > 0.0).then_some((meters, seconds))
}

/// The time over the usual distance that a result stands for: up to 1 % more, as roads are never
/// exact, and a little less, as 13.1 miles are not quite a half marathon.
fn result(sport: Sport, meters: f64, seconds: f64) -> Option<(Kind, f64)> {
    let (m, _) = best::distances(sport).iter().find(|(m, _)| (0.998..=1.01).contains(&(meters / m)))?;
    Some((Kind::time_over(sport, m.round() as u32), seconds * m / meters))
}

impl Insight {
    pub fn new(a: &Activity, points: &[Point], who: &Athlete) -> Insight {
        let effort = effort::score(who, a.sport, a.summary.moving_s, a.felt, points);
        let intensity = if points.is_empty() {
            intensity_minutes_by_sport(a.sport, a.summary.moving_s, a.summary.avg_speed)
        } else {
            intensity_minutes(who, a.sport, points)
        };
        let day = crate::day_of(a);
        let mut marks = best::marks(&a.id, day, a.sport, points);
        if points.is_empty() && a.summary.meters > 0.0 {
            // Entered by hand: the length, and the time where it was a usual distance.
            let kind = Kind::longest(a.sport);
            marks.extend(kind.map(|kind| Mark { kind, value: a.summary.meters, activity: a.id.clone(), day }));
            if a.summary.moving_s > 0.0 {
                let time = result(a.sport, a.summary.meters, a.summary.moving_s);
                marks.extend(time.map(|(kind, value)| Mark { kind, value, activity: a.id.clone(), day }));
            }
        }
        // The record says the same as the activity itself.
        if let (Some(m), Some(up)) = (marks.iter_mut().find(|m| m.kind == Kind::MostClimbing), a.summary.ascent) {
            m.value = up;
        }
        if let Some((kind, value)) = official(a).and_then(|(m, s)| result(a.sport, m, s)) {
            marks.retain(|m| m.kind != kind);
            marks.push(Mark { kind, value, activity: a.id.clone(), day });
        }
        let left_out = is_left_out(a);
        if left_out {
            marks.clear();
        }
        Insight {
            id: a.id.clone(),
            stamp: stamp(a, who),
            entry: Entry::of(a, effort.map(|e| e.score), intensity.total()),
            race: a.race,
            effort,
            intensity,
            vo2: vo2::estimate(who, a.sport, points).filter(|_| !left_out),
            heart_zones: Zones::heart(who, a.sport).map(|z| z.time(points)).unwrap_or_default(),
            marks,
            shape: courses::shape(points),
            power: if left_out { Vec::new() } else { best::power_curve(points, best::POWER_TIMES) },
            flat_speed: grade::adjust(a.sport, points)
                .and_then(|g| g.dist.last().copied())
                .filter(|_| a.summary.moving_s > 0.0)
                .map(|d| d / a.summary.moving_s),
            drift: drift(a.sport, points),
            rest: rest::fall(points, who.in_sport(a.sport).max_heart().map(|m| m.value)),
        }
    }
}

/// The best efforts of running as a base for predictions. A run without points has no best parts,
/// so the whole of it stands for what was possible.
pub fn shown(all: &[Insight]) -> Vec<Shown> {
    let of = |i: &Insight| {
        let show = |meters, seconds| Shown { meters, seconds, day: i.entry.day, race: i.race };
        let mut out: Vec<Shown> = i
            .marks
            .iter()
            .filter_map(|m| match m.kind {
                Kind::RunTime(meters) => Some(show(f64::from(meters), m.value)),
                _ => None,
            })
            .collect();
        if out.is_empty() && i.entry.moving_s > 0.0 && i.marks.iter().any(|m| m.kind == Kind::LongestRun) {
            out.push(show(i.entry.meters, i.entry.moving_s));
        }
        out
    };
    all.iter().flat_map(of).collect()
}

/// The running fitness that the best effort of the last three months shows.
pub fn running_index(all: &[Insight], today: NaiveDate) -> Option<f64> {
    let p: Prediction = race::predict(&shown(all), 10_000.0, today)?;
    Some(race::running_index(p.from.meters, p.from.seconds))
}

pub fn records(all: &[Insight]) -> Records {
    Records::new(all.iter().flat_map(|i| i.marks.iter().cloned()))
}

pub fn loads(all: &[Insight]) -> Loads {
    let mut out = Loads::new();
    for i in all {
        if let Some(effort) = i.effort {
            *out.entry(i.entry.day).or_default() += effort.score;
        }
    }
    out
}

/// A value of the outings of the same sort before one of them, the newest first.
pub fn before<'a, T>(all: &'a [Insight], id: &str, of: impl Fn(&Insight) -> Option<T>) -> Vec<(&'a Insight, T)> {
    let Some(this) = all.iter().find(|i| i.id == id) else { return Vec::new() };
    let sort = |s: Sport| (s.is_ride(), s.is_run());
    let mut out: Vec<_> = all
        .iter()
        .filter(|i| i.id != id && i.entry.day <= this.entry.day && sort(i.entry.sport) == sort(this.entry.sport))
        .filter_map(|i| Some((i, of(i)?)))
        .collect();
    out.sort_by_key(|(i, _)| std::cmp::Reverse(i.entry.day));
    out
}

/// The other outings on the course of one of them, oldest first, this one included. Empty when
/// there is no other.
pub fn matched<'a>(all: &'a [Insight], id: &str) -> Vec<&'a Insight> {
    let Some(this) = all.iter().find(|i| i.id == id) else { return Vec::new() };
    let Some(shape) = &this.shape else { return Vec::new() };
    let same = |i: &&Insight| {
        i.entry.sport == this.entry.sport
            && (i.id == id || i.shape.as_ref().is_some_and(|s| courses::apart(shape, s).is_some()))
    };
    let mut out: Vec<&Insight> = all.iter().filter(same).collect();
    out.sort_by_key(|i| i.entry.day);
    if out.len() > 1 {
        out
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    #[test]
    fn what_is_left_out_sets_no_records() {
        let mut a = Activity { sport: paceborne_core::sport::Sport::Run, ..Activity::default() };
        a.summary.meters = 10_000.0;
        a.summary.moving_s = 3000.0;
        let who = Athlete::default();
        let before = Insight::new(&a, &[], &who);
        a.extra.insert(NO_RECORDS.into(), true.into());
        let after = Insight::new(&a, &[], &who);
        assert_eq!((before.marks.len(), after.marks.len()), (2, 0));
        assert!(before.stamp != after.stamp && before.entry == after.entry);
    }

    #[test]
    fn heart_rates_for_rides_change_only_rides() {
        let who = Athlete { max_heart: Some(180.0), ..Athlete::default() };
        let on_bike = Athlete { ride_max_heart: Some(172.0), ..who };
        let of = |sport| Activity { sport, ..Activity::default() };
        assert_eq!(stamp(&of(Sport::Run), &who), stamp(&of(Sport::Run), &on_bike));
        assert_ne!(stamp(&of(Sport::Ride), &who), stamp(&of(Sport::Ride), &on_bike));
    }

    #[test]
    fn results_count_as_times() {
        let mut a = Activity { sport: Sport::Run, race: true, ..Activity::default() };
        (a.summary.meters, a.summary.moving_s) = (10_050.0, 3015.0);
        let who = Athlete::default();
        let times = |a: &Activity| -> Vec<(u32, f64)> {
            let all = Insight::new(a, &[], &who).marks.into_iter();
            all.filter_map(|m| if let Kind::RunTime(d) = m.kind { Some((d, m.value.round())) } else { None }).collect()
        };
        assert_eq!(times(&a), [(10_000, 3000.0)]);
        let before = stamp(&a, &who);
        a.extra.insert(OFFICIAL.into(), serde_json::json!([10_000.0, 2990.0]));
        assert_eq!(times(&a), [(10_000, 2990.0)]);
        assert_ne!(before, stamp(&a, &who));
        // Only for a race, and only for a usual distance.
        a.race = false;
        assert_eq!(times(&a), [(10_000, 3000.0)]);
        a.summary.meters = 8300.0;
        assert_eq!(times(&a), []);
        let index = |a: &Activity| running_index(&[Insight::new(a, &[], &who)], crate::day_of(a));
        // Without points the whole of it counts for predictions.
        assert!((31.0..32.0).contains(&index(&a).unwrap()));
        a.summary.meters = 5000.0;
        a.summary.moving_s = 1500.0;
        assert!((36.0..41.0).contains(&index(&a).unwrap()));
    }

    #[test]
    fn a_history_in_few_numbers() {
        let today = crate::tests::day("2026-06-30");
        let who = sample::athlete();
        let all: Vec<Insight> = sample::history(3, today)
            .filter(|(a, _)| (today - crate::day_of(a)).num_days() < 80)
            .map(|(a, points)| Insight::new(&a, &points, &who))
            .collect();
        assert!(all.len() > 20, "{}", all.len());
        let index = running_index(&all, today).unwrap();
        assert!((36.0..48.0).contains(&index), "{index}");
        assert!(loads(&all).values().sum::<f64>() > 500.0);
        assert!(!records(&all).best(&Kind::RunTime(5000)).is_empty());
        let on_course = all.iter().map(|i| matched(&all, &i.id).len()).max().unwrap();
        assert!(on_course > 1, "the same course was never used twice");
        let text = serde_json::to_string(&all[0]).unwrap();
        assert_eq!(serde_json::from_str::<Insight>(&text).unwrap().id, all[0].id);
        assert!(text.len() < 12_000, "{}", text.len());
    }

    #[test]
    fn an_entry_by_hand_counts_too() {
        let mut a =
            Activity { id: "a".into(), sport: paceborne_core::Sport::Run, felt: Some(7), ..Activity::default() };
        a.summary.meters = 10_000.0;
        a.summary.moving_s = 3600.0;
        let i = Insight::new(&a, &[], &Athlete::default());
        // The length and the time over 10 km.
        assert_eq!((i.effort.unwrap().score.round(), i.marks.len()), (100.0, 2));
        assert!(i.entry.intensity > 0.0);
        let same = stamp(&a, &Athlete { weight_kg: Some(80.0), ..Athlete::default() });
        assert_eq!(i.stamp, same, "the weight changes nothing here");
        a.felt = Some(3);
        assert_ne!(i.stamp, stamp(&a, &Athlete::default()));
        // An unusual length sets no best time, but says what was possible.
        a.summary.meters = 7300.0;
        let odd = Insight::new(&a, &[], &Athlete::default());
        assert_eq!(odd.marks.len(), 1);
        assert_eq!(shown(&[odd]).iter().map(|s| s.meters).collect::<Vec<_>>(), [7300.0]);
        a.extra.insert(BY_STEPS.into(), true.into());
        assert!(shown(&[Insight::new(&a, &[], &Athlete::default())]).is_empty());
    }
}
