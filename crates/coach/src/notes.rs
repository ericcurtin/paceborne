// SPDX-License-Identifier: Apache-2.0
//! Short words for the morning, after a training and for the evening, from values only.

use crate::advice::{advise, Known, Muted};
use chrono::Weekday;
use paceborne_core::{units::duration, Units};
use paceborne_drive::{
    facts::What,
    goals::{Every, Goal},
};
use paceborne_train::totals::Entry;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    pub title: String,
    /// One sentence each. They can be read aloud.
    pub lines: Vec<String>,
}

/// The night, how ready the body is, and the plan. `plan` is the name of today's training.
pub fn morning(k: &Known, plan: Option<&str>, name: Option<&str>) -> Note {
    let mut lines = Vec::new();
    let slept = k.facts.on(What::Sleep, k.today);
    if slept > 0.0 {
        lines.push(format!("You slept {}.", duration(slept * 60.0)));
    }
    if let Some(value) = k.readiness.and_then(|r| r.figure.value) {
        let word = match value {
            v if v >= 80.0 => "You are well rested.",
            v if v >= 60.0 => "You are ready for a normal day.",
            v if v >= 45.0 => "Your body is still working on something. Start gently.",
            _ => "Your body asks for an easy day.",
        };
        lines.push(format!("Readiness is {value:.0} of 100. {word}"));
    }
    if let Some(p) = plan.or(k.hard_today) {
        lines.push(format!("In your plan today: {p}."));
    }
    if let Some(a) = advise(k, &Muted::new(), 1).first().filter(|a| a.weight >= 3) {
        lines.push(a.text.clone());
    }
    if lines.is_empty() {
        lines.push("There are no values of the night yet. How do you feel? That is the best measure anyway.".into());
    }
    let name = name.map(|n| format!(", {}", n.trim())).unwrap_or_default();
    Note { title: format!("Good morning{name}"), lines }
}

/// What stands out about the training that just ended, compared with earlier ones of the same sport.
pub fn after(k: &Known, done: &Entry, units: Units) -> Note {
    let before: Vec<&Entry> =
        k.facts.entries.iter().filter(|e| e.sport == done.sport && e.id != done.id && e.day <= done.day).collect();
    let mut lines = Vec::new();
    if done.meters > 0.0 {
        lines.push(format!("{} in {}.", What::Meters.text(done.meters, units), duration(done.moving_s)));
    } else {
        lines.push(format!("{} done.", duration(done.moving_s)));
    }
    if before.is_empty() {
        lines.push(
            "That was the first one of its kind here. Every number from now on has something to compare with.".into(),
        );
    } else if before.len() >= 3 && done.meters > before.iter().map(|e| e.meters).fold(0.0, f64::max) {
        lines.push("It is the longest one you have recorded.".into());
    }
    let recent: Vec<f64> = before
        .iter()
        .filter(|e| (done.day - e.day).num_days() <= 42 && e.meters > 0.0 && e.moving_s > 0.0)
        .map(|e| e.moving_s / e.meters)
        .collect();
    if recent.len() >= 3 && done.meters >= 1000.0 {
        let usual = recent.iter().sum::<f64>() / recent.len() as f64;
        let change = done.moving_s / done.meters / usual - 1.0;
        match change {
            c if c < -0.05 => lines.push("You were faster than on your last ones.".into()),
            c if c > 0.05 => {
                lines.push("It was slower than your last ones. Easy days are what makes the fast ones possible.".into())
            }
            _ => {}
        }
    }
    let week = k.facts.sum(What::Active, k.today - chrono::Days::new(6), k.today);
    if week >= 150.0 {
        lines.push(format!("You have {week:.0} active minutes in seven days. 150 are advised."));
    }
    lines.push("Drink something, and eat within the next hours if you are hungry.".into());
    Note { title: "Well done".into(), lines }
}

/// The day in a few numbers, and when to sleep. `bed` are minutes since midnight.
pub fn evening(k: &Known, goals: &[Goal], bed: Option<u32>, units: Units) -> Note {
    let mut lines = Vec::new();
    let goals: Vec<&Goal> = goals.iter().filter(|g| g.every == Every::Day).collect();
    for g in &goals {
        // A goal of one day does not ask when the week begins.
        let p = g.progress(k.facts, Weekday::Mon, k.today);
        lines.push(format!("{}: {}", g.what.name(), g.text(&p, units)));
    }
    for what in [What::Steps, What::Meters, What::Calm] {
        if goals.iter().any(|g| g.what == what) {
            continue;
        }
        let value = k.facts.on(what, k.today);
        if value > 0.0 {
            lines.push(format!("{}: {}.", what.name(), what.text(value, units)));
        }
    }
    if lines.is_empty() {
        lines.push("A quiet day. Those belong to it.".into());
    }
    if let Some(m) = bed {
        let at = format!("{:02}:{:02}", m / 60 % 24, m % 60);
        lines.push(if m > 720 && k.minute >= m {
            format!("Lights out at {at} would have given you the sleep you need. Now is the next best time.")
        } else {
            format!("Lights out at {at} would give you the sleep you need.")
        });
    }
    Note { title: "Good evening".into(), lines }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use paceborne_core::Sport;
    use paceborne_drive::facts::Facts;
    use paceborne_health::Numbers;
    use paceborne_train::fitness::Loads;

    fn known<'a>(facts: &'a Facts, loads: &'a Loads) -> Known<'a> {
        Known {
            today: NaiveDate::from_ymd_opt(2026, 5, 10).unwrap(),
            minute: 480,
            facts,
            loads,
            readiness: None,
            together: None,
            sleep_debt: None,
            bed_spread: None,
            tension: None,
            low_mood: false,
            hard_today: None,
            water_goal: None,
        }
    }

    fn run(day: u32, km: f64, pace: f64) -> Entry {
        let day = NaiveDate::from_ymd_opt(2026, 5, day).unwrap();
        Entry {
            id: day.to_string(),
            day,
            sport: Sport::Run,
            meters: km * 1000.0,
            moving_s: km * pace,
            ..Entry::default()
        }
    }

    #[test]
    fn words_come_from_values() {
        let (facts, loads) = (Facts::new(vec![]), Loads::new());
        let empty = morning(&known(&facts, &loads), None, None);
        assert_eq!((empty.title.as_str(), empty.lines.len()), ("Good morning", 1));
        let today = NaiveDate::from_ymd_opt(2026, 5, 10).unwrap();
        let facts = facts.with(What::Sleep, Numbers::from([(today, 432.0)]));
        let m = morning(&known(&facts, &loads), Some("Easy run"), Some("Mara"));
        assert_eq!(m.title, "Good morning, Mara");
        assert!(m.lines[0].starts_with("You slept 7") && m.lines[1].contains("Easy run"), "{m:?}");
        let e = evening(&known(&facts, &loads), &[], Some(1350), Units::Metric);
        assert!(e.lines.last().unwrap().contains("22:30 would give"));
        let late = Known { minute: 1392, ..known(&facts, &loads) };
        let e = evening(&late, &[], Some(1350), Units::Metric);
        assert!(e.lines.last().unwrap().contains("22:30 would have given"));
        assert!(evening(&late, &[], Some(20), Units::Metric).lines.last().unwrap().contains("00:20 would give"));
        let facts = facts.with(What::Water, Numbers::from([(today, 1500.0)]));
        let goal = |what, every, target| Goal { what, every, target };
        let goals = [goal(What::Water, Every::Day, 2000.0), goal(What::Steps, Every::Week, 50_000.0)];
        let e = evening(&known(&facts, &loads), &goals, None, Units::Metric);
        assert_eq!(e.lines.len(), 1, "{e:?}");
        assert!(e.lines[0].starts_with("Water: ") && e.lines[0].contains("to go today"), "{e:?}");
    }

    #[test]
    fn compares_a_run() {
        let loads = Loads::new();
        let facts = Facts::new(vec![run(1, 5.0, 360.0), run(3, 6.0, 360.0), run(5, 5.0, 360.0), run(10, 8.0, 330.0)]);
        let k = known(&facts, &loads);
        let lines = after(&k, &facts.entries[3], Units::Metric).lines.join(" ");
        assert!(lines.contains("longest") && lines.contains("faster"), "{lines}");
        let first = Facts::new(vec![run(1, 5.0, 360.0)]);
        assert!(after(&known(&first, &loads), &first.entries[0], Units::Metric).lines[1].contains("first one"));
    }
}
