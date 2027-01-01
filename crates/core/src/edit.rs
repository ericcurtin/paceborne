// SPDX-License-Identifier: Apache-2.0
//! Cutting, dividing and joining recordings. The parts are new activities, so the originals stay
//! as they are and every change can be taken back.

use crate::track::{climb, summarize, Activity, Lap, Point};

/// The ids of the activities that this one was made from, under `Activity::extra`.
const MADE_FROM: &str = "made_from";

/// The key in `Activity::extra` of an activity whose distance is an estimate from steps.
pub const BY_STEPS: &str = "by_steps";

pub type Part = (Activity, Vec<Point>);

pub fn made_from(activity: &Activity) -> Vec<String> {
    let list = activity.extra.get(MADE_FROM).and_then(|v| v.as_array());
    list.into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect()
}

/// What happened between two moments, in milliseconds after the start. `None` if too little is left.
pub fn crop(activity: &Activity, points: &[Point], from: u32, to: u32) -> Option<Part> {
    let inside: Vec<Point> = points.iter().filter(|p| (from..=to).contains(&p.t)).copied().collect();
    let (first, last) = (*inside.first()?, *inside.last()?);
    if last.t - first.t < 1000 {
        return None;
    }
    let points: Vec<Point> =
        inside.into_iter().map(|p| Point { t: p.t - first.t, dist: p.dist - first.dist, ..p }).collect();
    let mut out = activity.clone();
    out.id = format!("{}-{}-{}", activity.id, first.t / 1000, last.t / 1000);
    out.start_ms += i64::from(first.t);
    out.laps = activity.laps.iter().filter(|l| l.from >= first.t && l.to <= last.t).cloned().collect();
    for lap in &mut out.laps {
        (lap.from, lap.to) = (lap.from - first.t, lap.to - first.t);
    }
    // Known for the whole only: shared out by the time in motion, and steps only where they were seen.
    let mut sum = summarize(&points);
    let whole = &activity.summary;
    let share = if whole.moving_s > 0.0 { (sum.moving_s / whole.moving_s).min(1.0) } else { 0.0 };
    sum.kcal = whole.kcal.map(|k| k * share);
    sum.steps = whole.steps.and_then(|_| steps(&points));
    out.summary = sum;
    out.extra.insert(MADE_FROM.into(), vec![activity.id.clone()].into());
    out.extra.remove("temperature");
    Some((out, points))
}

/// Where somebody was really on the way, in seconds after the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ends {
    pub from: u32,
    pub to: u32,
    /// What lies outside was too fast for feet.
    pub driven: bool,
}

/// The ends to cut off where the recording began long before or went on long after. `None` if two
/// minutes or less would go at either end.
pub fn ends(activity: &Activity, points: &[Point]) -> Option<Ends> {
    const BLOCK: u32 = 30;
    let last = points.last()?.t / 1000;
    if !activity.sport.is_outdoor() || activity.summary.meters < 500.0 || last < 600 {
        return None;
    }
    let (mut blocks, mut at) = (Vec::new(), 0);
    for end in (1..=last / BLOCK).map(|n| n * BLOCK * 1000) {
        let begin = at;
        while at + 1 < points.len() && points[at + 1].t <= end {
            at += 1;
        }
        let (a, b) = (points[begin], points[at]);
        let straight = a.pos.zip(b.pos).map_or(0.0, |(a, b)| a.distance(b));
        let speed = (b.dist - a.dist).max(straight) / f64::from(BLOCK);
        // Nobody holds 25 km/h on foot for long, and below 1 km/h it is a stop.
        let fast = activity.sport.has_steps() && speed > 7.0;
        blocks.push((speed > 0.28 && !fast, fast));
    }
    // Two minutes on the way, so that a few steps at home do not count.
    let steady = |four: &[(bool, bool)]| four.iter().all(|b| b.0);
    let first = blocks.windows(4).position(steady)?;
    let end = blocks.windows(4).rposition(steady)? + 4;
    let from = if first as u32 * BLOCK > 120 { first as u32 * BLOCK } else { 0 };
    let to = if last - end as u32 * BLOCK > 120 { end as u32 * BLOCK } else { last };
    let driven = [&blocks[..first], &blocks[end..]].iter().any(|part| part.iter().filter(|b| b.1).count() >= 3);
    (to - from >= 300 && (from > 0 || to < last)).then_some(Ends { from, to, driven })
}

/// Counted from the cadence. `None` if it is missing for more than a tenth of the time in motion.
fn steps(points: &[Point]) -> Option<u32> {
    let (mut steps, mut known, mut all) = (0.0, 0.0, 0.0);
    for pair in points.windows(2).filter(|p| p[1].moving) {
        let minutes = f64::from(pair[1].t - pair[0].t) / 60_000.0;
        all += minutes;
        if let Some(c) = pair[1].cadence {
            steps += f64::from(c) * minutes;
            known += minutes;
        }
    }
    (known > all * 0.9).then_some(steps.round() as u32)
}

/// Two parts, before and after a moment. What the story gained stays with the first.
pub fn split(activity: &Activity, points: &[Point], at: u32) -> Option<(Part, Part)> {
    let first = crop(activity, points, 0, at)?;
    let mut second = crop(activity, points, at, u32::MAX)?;
    second.0.extra.remove("mission");
    second.0.extra.remove("more_missions");
    second.0.extra.remove("workout");
    Some((first, second))
}

/// The same activity with another distance, other heights, or both. `heights` has one for each point.
pub fn correct(activity: &Activity, points: &[Point], meters: Option<f64>, heights: Option<&[Option<f32>]>) -> Part {
    let whole = &activity.summary;
    let scale = meters.filter(|m| *m > 0.0 && whole.meters > 0.0).map_or(1.0, |m| m / whole.meters);
    let points: Vec<Point> = points
        .iter()
        .enumerate()
        .map(|(i, p)| Point {
            dist: p.dist * scale,
            speed: p.speed.map(|v| v * scale as f32),
            alt: heights.map_or(p.alt, |h| h.get(i).copied().flatten()),
            ..*p
        })
        .collect();
    let mut out = activity.clone();
    out.id = format!("{}-corrected", activity.id);
    let sum = &mut out.summary;
    sum.meters *= scale;
    sum.avg_speed = sum.avg_speed.map(|v| v * scale);
    sum.max_speed = sum.max_speed.map(|v| v * scale);
    // Energy on foot goes with the distance.
    if activity.sport.is_run() || activity.sport.is_walk() {
        sum.kcal = sum.kcal.map(|k| k * scale);
    }
    if heights.is_some() {
        let climb = climb(points.iter().filter_map(|p| p.alt.map(f64::from)), 3.0);
        (sum.ascent, sum.descent) = (climb.map(|c| c.0), climb.map(|c| c.1));
    }
    for lap in &mut out.laps {
        lap.meters *= scale;
    }
    out.extra.insert(MADE_FROM.into(), vec![activity.id.clone()].into());
    if meters.is_some() {
        out.extra.remove(BY_STEPS);
    }
    (out, points)
}

/// One activity from several. The time between them counts as a pause. `None` if two of them
/// happened at the same time, or if they are not of one sport.
pub fn join(mut parts: Vec<Part>) -> Option<Part> {
    parts.sort_by_key(|p| p.0.start_ms);
    let apart = parts.windows(2).all(|p| p[0].0.end_ms() <= p[1].0.start_ms + 1000 && p[0].0.sport == p[1].0.sport);
    if parts.len() < 2 || !apart {
        return None;
    }
    let ids: Vec<String> = parts.iter().map(|p| p.0.id.clone()).collect();
    let start = parts[0].0.start_ms;
    let mut out = parts[0].0.clone();
    out.id = format!("{}-with-{}", ids[0], ids.len() - 1);
    out.laps.clear();
    let mut points: Vec<Point> = Vec::new();
    let (mut meters, mut moving, mut kcal, mut count) = (0.0, 0.0, Some(0.0), Some(0));
    for (a, list) in &parts {
        let shift = (a.start_ms - start).max(0) as u32;
        for (i, p) in list.iter().enumerate() {
            points.push(Point { t: p.t + shift, dist: p.dist + meters, moving: p.moving && i > 0, ..*p });
        }
        let laps = a.laps.iter().cloned();
        out.laps.extend(laps.map(|l| Lap { from: l.from + shift, to: l.to + shift, ..l }));
        meters += a.summary.meters;
        moving += a.summary.moving_s;
        kcal = kcal.zip(a.summary.kcal).map(|(x, y)| x + y);
        count = count.zip(a.summary.steps).map(|(x, y)| x + y);
        if out.note.is_empty() {
            out.note.clone_from(&a.note);
        }
        for (key, value) in &a.extra {
            out.extra.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
    let last = &parts[parts.len() - 1].0;
    let mut sum = summarize(&points);
    sum.meters = meters;
    sum.moving_s = moving;
    sum.elapsed_s = (last.end_ms() - start) as f64 / 1000.0;
    sum.avg_speed = (moving > 0.0 && meters > 0.0).then_some(meters / moving);
    (sum.kcal, sum.steps) = (kcal, count);
    out.summary = sum;
    out.extra.insert(MADE_FROM.into(), ids.into());
    out.extra.remove("temperature");
    Some((out, points))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sport;

    /// Ten minutes at 3 m/s with 160 steps a minute.
    fn run(id: &str, start_ms: i64) -> Part {
        let points: Vec<Point> = (0..=600)
            .map(|i| Point {
                t: i * 1000,
                dist: f64::from(i) * 3.0,
                cadence: Some(160),
                moving: i > 0,
                ..Point::default()
            })
            .collect();
        let mut summary = summarize(&points);
        (summary.kcal, summary.steps) = (Some(100.0), Some(1600));
        let laps = vec![
            Lap { from: 0, to: 300_000, meters: 900.0, ..Lap::default() },
            Lap { from: 300_000, to: 600_000, meters: 900.0, ..Lap::default() },
        ];
        (Activity { id: id.into(), sport: Sport::Run, start_ms, summary, laps, ..Activity::default() }, points)
    }

    #[test]
    fn a_wrong_distance_is_put_right() {
        let (a, points) = run("a", 5_000);
        let (new, list) = correct(&a, &points, Some(2000.0), None);
        assert_eq!(
            (new.id.as_str(), new.summary.meters, made_from(&new)),
            ("a-corrected", 2000.0, vec!["a".to_string()])
        );
        assert!((list.last().unwrap().dist - 2000.0).abs() < 1e-6 && (new.laps[1].meters - 1000.0).abs() < 1e-6);
        assert_eq!((new.summary.moving_s, new.summary.steps), (a.summary.moving_s, a.summary.steps));
        // Heights alone leave the distance.
        let hill: Vec<Option<f32>> = (0..points.len()).map(|i| Some(i as f32 / 10.0)).collect();
        let (new, list) = correct(&a, &points, None, Some(&hill));
        assert_eq!((new.summary.meters, list[10].alt), (1800.0, Some(1.0)));
        assert!((new.summary.ascent.unwrap() - 60.0).abs() < 3.1, "{:?}", new.summary.ascent);
    }

    /// Parts of so many seconds at so many metres in a second.
    fn outing(parts: &[(u32, f64)]) -> Option<Ends> {
        let (mut points, mut dist) = (vec![Point::default()], 0.0);
        for (seconds, speed) in parts {
            for _ in 0..*seconds {
                dist += speed;
                points.push(Point { t: points.len() as u32 * 1000, dist, moving: *speed > 0.0, ..Point::default() });
            }
        }
        let a = Activity { sport: Sport::Run, summary: summarize(&points), ..Activity::default() };
        ends(&a, &points)
    }

    #[test]
    fn a_recording_that_went_on_has_an_end_to_cut() {
        assert_eq!(outing(&[(1800, 3.0)]), None);
        assert_eq!(outing(&[(60, 0.0), (1800, 3.0), (90, 0.0)]), None);
        assert_eq!(outing(&[(1800, 3.0), (900, 0.0)]), Some(Ends { from: 0, to: 1800, driven: false }));
        // A few steps at home are not the run, and a long stop in the middle stays.
        let home = outing(&[(600, 0.0), (900, 3.0), (600, 0.0), (900, 3.0), (600, 0.0), (40, 1.0), (300, 0.0)]);
        assert_eq!(home, Some(Ends { from: 600, to: 3000, driven: false }));
        assert_eq!(outing(&[(1800, 3.0), (600, 14.0)]), Some(Ends { from: 0, to: 1800, driven: true }));
        assert_eq!(outing(&[(900, 0.0)]), None);
    }

    #[test]
    fn a_crop_starts_at_nothing() {
        let (a, points) = run("a", 1_000_000);
        let (b, cut) = crop(&a, &points, 60_000, 360_000).unwrap();
        assert_eq!((b.start_ms, cut[0].t, cut[0].dist), (1_060_000, 0, 0.0));
        assert_eq!((b.summary.meters, b.summary.moving_s, b.summary.steps), (900.0, 300.0, Some(800)));
        assert_eq!(b.summary.kcal, Some(50.0));
        assert!(b.laps.is_empty());
        assert_eq!(made_from(&b), ["a"]);
        assert!(crop(&a, &points, 60_000, 60_500).is_none());
    }

    #[test]
    fn two_parts_and_together_again() {
        let (mut a, points) = run("a", 1_000_000);
        a.extra.insert("mission".into(), "x".into());
        let (x, y) = split(&a, &points, 300_000).unwrap();
        assert_eq!((x.0.laps.len(), y.0.laps.len()), (1, 1));
        assert!(x.0.extra.contains_key("mission") && !y.0.extra.contains_key("mission"));
        let (whole, all) = join(vec![y, x]).unwrap();
        assert_eq!((whole.summary.meters, whole.summary.moving_s), (1800.0, 600.0));
        assert_eq!((whole.start_ms, whole.summary.steps, whole.laps.len()), (a.start_ms, Some(1600), 2));
        assert!(all.windows(2).all(|p| p[0].t <= p[1].t && p[0].dist <= p[1].dist));
    }

    #[test]
    fn the_time_between_is_a_pause() {
        let (whole, points) = join(vec![run("a", 0), run("b", 1_200_000)]).unwrap();
        assert_eq!((whole.summary.elapsed_s, whole.summary.moving_s), (1800.0, 1200.0));
        assert!((summarize(&points).moving_s - 1200.0).abs() < 0.1);
        assert!(join(vec![run("a", 0), run("b", 300_000)]).is_none());
    }
}
