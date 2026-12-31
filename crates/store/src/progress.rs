// SPDX-License-Identifier: Apache-2.0
//! How far somebody is in the story.

use chrono::{Days, NaiveDate};
use paceborne_story::{base::Base, director::Outcome};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MissionDone {
    /// How often it was finished.
    pub times: u32,
    pub last_ms: i64,
    /// Where a mission that was left goes on.
    pub next_scene: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoryProgress {
    pub missions: BTreeMap<String, MissionDone>,
    pub flags: BTreeSet<String>,
    pub codex: BTreeSet<String>,
    pub base: Base,
    pub escaped: u32,
    pub caught: u32,
    pub walk: Option<Walk>,
    /// Missions of a shared season that somebody else ran.
    pub told: BTreeSet<String>,
}

/// The story that goes on with the steps of every day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Walk {
    /// The day from which on steps count.
    pub from: NaiveDate,
    /// Steps of that day that were made before the story began.
    pub before: f64,
    /// Steps of days before `from`.
    pub earlier: f64,
    /// Pages that were open once. They stay open when values are deleted.
    pub pages: usize,
}

impl Walk {
    pub fn new(today: NaiveDate, by_day: &BTreeMap<NaiveDate, f64>) -> Walk {
        Walk { from: today, before: by_day.get(&today).copied().unwrap_or(0.0), ..Walk::default() }
    }

    pub fn steps(&self, by_day: &BTreeMap<NaiveDate, f64>) -> f64 {
        self.earlier + (by_day.range(self.from..).map(|(_, n)| n).sum::<f64>() - self.before).max(0.0)
    }

    /// Only the last months are at hand, so older days are added up. A tracker may still bring
    /// steps of the last weeks.
    pub fn draw_in(&mut self, today: NaiveDate, by_day: &BTreeMap<NaiveDate, f64>) {
        let from = today - Days::new(30);
        if self.from < from - Days::new(30) {
            let old: f64 = by_day.range(self.from..from).map(|(_, n)| n).sum();
            self.earlier += (old - self.before).max(0.0);
            (self.from, self.before) = (from, 0.0);
        }
    }
}

impl StoryProgress {
    pub fn is_done(&self, mission: &str) -> bool {
        self.missions.get(mission).is_some_and(|m| m.times > 0)
    }

    /// Heard on a run, or told by somebody who takes part in the same season.
    pub fn knows(&self, mission: &str) -> bool {
        self.is_done(mission) || self.told.contains(mission)
    }

    pub fn add(&mut self, outcome: &Outcome, now_ms: i64) {
        let mission = self.missions.entry(outcome.mission.clone()).or_default();
        mission.last_ms = now_ms;
        if outcome.finished {
            mission.times += 1;
            mission.next_scene = 0;
        } else {
            mission.next_scene = outcome.next_scene;
        }
        outcome.flags_into(&mut self.flags);
        self.codex.extend(outcome.codex.iter().cloned());
        self.base.add(&outcome.items);
        self.escaped += outcome.escaped;
        self.caught += outcome.caught;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_walk_counts_from_its_beginning() {
        let first = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let mut by_day = BTreeMap::from([(first - Days::new(1), 9000.0), (first, 2500.0)]);
        let mut walk = Walk::new(first, &by_day);
        assert_eq!(walk.steps(&by_day), 0.0);
        by_day.insert(first, 4000.0);
        by_day.extend((1..100).map(|n| (first + Days::new(n), 1000.0)));
        assert_eq!(walk.steps(&by_day), 100_500.0);
        walk.draw_in(first + Days::new(99), &by_day);
        assert_eq!((walk.from, walk.steps(&by_day)), (first + Days::new(69), 100_500.0));
        by_day.retain(|day, _| *day >= first + Days::new(60));
        assert_eq!(walk.steps(&by_day), 100_500.0);
    }

    #[test]
    fn remembers_where_a_mission_was_left() {
        let mut p = StoryProgress::default();
        let mut o =
            Outcome { mission: "m".into(), next_scene: 3, flags: ["road-a".to_string()].into(), ..Outcome::default() };
        p.add(&o, 10);
        assert!(!p.is_done("m") && p.missions["m"].next_scene == 3);
        o.finished = true;
        o.flags = ["road-b".to_string()].into();
        p.add(&o, 20);
        assert!(p.is_done("m") && p.missions["m"].next_scene == 0);
        p.told.insert("n".into());
        assert!(p.knows("m") && p.knows("n") && !p.is_done("n") && !p.knows("o"));
        assert_eq!(p.flags.iter().map(String::as_str).collect::<Vec<_>>(), ["road-b"]);
    }
}
