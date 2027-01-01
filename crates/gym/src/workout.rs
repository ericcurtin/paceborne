// SPDX-License-Identifier: Apache-2.0
//! A workout is a few blocks, and a block repeats its steps for some rounds.

use crate::moves::{self, Count, Exercise, Gear, Group};
use paceborne_core::units::Units;
use paceborne_diary::Keep;
use paceborne_health::{energy, Figure, Missing};
use paceborne_words::say;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Amount {
    Reps(u32),
    Seconds(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub exercise: String,
    pub amount: Amount,
    /// Of one weight, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kg: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub name: String,
    pub rounds: u32,
    pub steps: Vec<Step>,
    /// Seconds between two steps, and between two rounds.
    pub rest: u32,
    pub round_rest: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workout {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub text: String,
    /// Exercises that a physiotherapist or doctor gave. Pain is asked for afterwards.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rehab: bool,
    pub blocks: Vec<Block>,
}

impl Keep for Workout {
    const KIND: &'static str = "workout";
    fn id(&self) -> &str {
        &self.id
    }
}

/// Seconds to change from one side to the other.
pub const TURN: u32 = 5;

impl Step {
    pub fn new(exercise: &str, amount: Amount) -> Step {
        Step { exercise: exercise.into(), amount, kg: None }
    }

    /// A useful start for the builder.
    pub fn usual(e: &Exercise) -> Step {
        let amount = match (e.count, e.group) {
            (Count::Reps, _) => Amount::Reps(10),
            (Count::Seconds, Group::Core | Group::Legs) => Amount::Seconds(20),
            (Count::Seconds, _) => Amount::Seconds(30),
        };
        Step::new(e.key, amount)
    }

    pub fn find(&self) -> Option<&'static Exercise> {
        moves::find(&self.exercise)
    }

    /// Seconds of work. Repetitions take as long as the figure needs for them.
    pub fn seconds(&self) -> f32 {
        let Some(e) = self.find() else { return 0.0 };
        let one = match self.amount {
            Amount::Reps(n) => n as f32 * e.moving.seconds(),
            Amount::Seconds(s) => s as f32,
        };
        if e.sides {
            one * 2.0 + TURN as f32
        } else {
            one
        }
    }

    /// `12 times` or `30 s each side`.
    pub fn text(&self, weights: Units) -> String {
        let sides = if self.find().is_some_and(|e| e.sides) { " each side" } else { "" };
        let weight = self.kg.map(|k| say!(" with {}", weights.load(k))).unwrap_or_default();
        match self.amount {
            Amount::Reps(1) => say!("once{sides}{weight}"),
            Amount::Reps(n) => say!("{n} times{sides}{weight}"),
            Amount::Seconds(s) => say!("{s} s{sides}{weight}"),
        }
    }
}

impl Block {
    pub fn new(name: &str, rounds: u32, rest: u32, round_rest: u32, steps: Vec<Step>) -> Block {
        Block { name: name.into(), rounds, steps, rest, round_rest }
    }

    pub fn seconds(&self) -> f32 {
        let n = self.steps.len().max(1) as u32;
        let round = self.steps.iter().map(Step::seconds).sum::<f32>() + ((n - 1) * self.rest) as f32;
        round * self.rounds as f32 + (self.rounds.saturating_sub(1) * self.round_rest) as f32
    }
}

impl Workout {
    pub fn new(id: &str, name: &str, text: &str, blocks: Vec<Block>) -> Workout {
        Workout { id: id.into(), name: name.into(), text: text.into(), rehab: false, blocks }
    }

    pub fn steps(&self) -> impl Iterator<Item = &Step> {
        self.blocks.iter().flat_map(|b| &b.steps)
    }

    /// What stops it from being saved or started, in words for the screen.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.name.trim().is_empty() {
            out.push("Give the workout a name.".to_string());
        }
        if self.steps().next().is_none() {
            out.push("Add at least one exercise.".into());
        }
        for b in self.blocks.iter().filter(|b| !(1..=50).contains(&b.rounds)) {
            out.push(say!("{}: choose 1 to 50 rounds.", b.name));
        }
        for s in self.steps() {
            let Some(e) = s.find() else {
                out.push(say!("{} is not in the library.", s.exercise));
                continue;
            };
            let fine = match s.amount {
                Amount::Reps(n) => (1..=200).contains(&n),
                Amount::Seconds(n) => (5..=3600).contains(&n),
            };
            if !fine {
                out.push(say!("{}: choose 1 to 200 times, or 5 seconds to an hour.", e.name));
            }
            if s.kg.is_some_and(|k| !(0.0..=300.0).contains(&k)) {
                out.push(say!("{}: choose a weight up to 300 kg.", e.name));
            }
        }
        out
    }

    /// Rounded to whole minutes, with the rests between the blocks.
    pub fn minutes(&self) -> u32 {
        let breaks = self.blocks.windows(2).map(|w| w[0].round_rest as f32).sum::<f32>();
        ((self.blocks.iter().map(Block::seconds).sum::<f32>() + breaks) / 60.0).round().max(1.0) as u32
    }

    pub fn gear(&self) -> BTreeSet<Gear> {
        self.steps().filter_map(|s| s.find()?.gear).collect()
    }

    pub fn groups(&self) -> BTreeSet<Group> {
        self.steps().filter_map(|s| Some(s.find()?.group)).collect()
    }

    /// The groups of the longest part, so without those of the warm-up.
    pub fn aims(&self) -> BTreeSet<Group> {
        let main = self.blocks.iter().max_by(|a, b| a.seconds().total_cmp(&b.seconds()));
        main.iter().flat_map(|b| &b.steps).filter_map(|s| Some(s.find()?.group)).collect()
    }

    pub fn has_jumps(&self) -> bool {
        self.steps().any(|s| s.find().is_some_and(|e| e.jumps))
    }

    /// Changes an exercise for another one, everywhere. The amount stays when it still makes sense.
    pub fn swap(&mut self, old: &str, new: &str) {
        let Some(e) = moves::find(new) else { return };
        for s in self.blocks.iter_mut().flat_map(|b| &mut b.steps).filter(|s| s.exercise == old) {
            let kept = matches!((s.amount, e.count), (Amount::Reps(_), Count::Reps) | (Amount::Seconds(_), _));
            let amount = if kept { s.amount } else { Step::usual(e).amount };
            *s = Step { exercise: new.into(), amount, kg: s.kg.filter(|_| e.gear == Some(Gear::Dumbbells)) };
        }
    }

    /// Energy above rest from the kind of exercise, the weight and the working time.
    pub fn energy(&self, weight_kg: Option<f64>) -> Figure {
        let Some(kg) = weight_kg else {
            return Figure::none(
                "workout-energy",
                "kcal",
                vec![Missing::new("Weight", "enter it once in the body page.")],
            );
        };
        let sets: Vec<(f64, f64)> = (self.blocks.iter())
            .flat_map(|b| (0..b.rounds).flat_map(move |_| &b.steps))
            .filter_map(|s| Some((s.find()?.met(), f64::from(s.seconds()))))
            .collect();
        let sum = burnt(&sets, self.blocks.iter().map(|b| f64::from(b.seconds())).sum(), kg);
        Figure::new("workout-energy", sum.round(), "kcal").estimate()
    }
}

/// Kilocalories above rest for sets of a value from the compendium and seconds, in a session of
/// `all` seconds. The values were measured over sessions with short pauses, so up to a minute of
/// pause for each set counts like the sets.
pub(crate) fn burnt(sets: &[(f64, f64)], all: f64, weight_kg: f64) -> f64 {
    let work: f64 = sets.iter().map(|s| s.1).sum();
    if work <= 0.0 {
        return 0.0;
    }
    let pauses = (all - work).clamp(0.0, sets.len() as f64 * 60.0);
    let sum: f64 = sets.iter().map(|(met, s)| energy::by_met(*met, s / 60.0, weight_kg)).sum();
    sum * (work + pauses) / work
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Workout {
        let steps = vec![Step::new("squat", Amount::Reps(10)), Step::new("side-plank", Amount::Seconds(20))];
        Workout::new("a", "Test", "", vec![Block::new("Main", 3, 15, 60, steps)])
    }

    #[test]
    fn adds_up_its_time() {
        let w = sample();
        // 10 squats of 3.1 s, 15 s rest, two sides of 20 s and a turn.
        assert!((w.blocks[0].seconds() - (3.0 * (31.0 + 15.0 + 45.0) + 120.0)).abs() < 0.1);
        assert_eq!(w.minutes(), 7);
        assert!(w.gear().is_empty() && !w.has_jumps() && w.problems().is_empty());
        assert_eq!(w.blocks[0].steps[1].text(Units::Metric), "20 s each side");
    }

    #[test]
    fn says_what_is_wrong() {
        let mut w = sample();
        w.name = " ".into();
        w.blocks[0].rounds = 0;
        w.blocks[0].steps[0].amount = Amount::Reps(0);
        w.blocks[0].steps[1].exercise = "flying".into();
        assert_eq!(w.problems().len(), 4);
        w.blocks.clear();
        assert!(w.problems().contains(&"Add at least one exercise.".to_string()));
    }

    #[test]
    fn pauses_count_up_to_a_minute() {
        // Ten minutes of work at 4 METs and 70 kg are 35 kcal above rest.
        let sets = [(4.0, 60.0); 10];
        assert_eq!(burnt(&sets, 600.0, 70.0).round(), 35.0);
        assert_eq!(burnt(&sets, 900.0, 70.0).round(), 53.0);
        assert_eq!(burnt(&sets, 7200.0, 70.0).round(), 70.0);
        // A session that was clicked through is as long as its sets.
        assert_eq!(burnt(&sets, 5.0, 70.0).round(), 35.0);
        assert_eq!(burnt(&[], 900.0, 70.0), 0.0);
    }

    #[test]
    fn swaps_and_estimates() {
        let mut w = sample();
        w.swap("squat", "wall-sit");
        assert_eq!(w.blocks[0].steps[0].amount, Amount::Seconds(20));
        w.swap("wall-sit", "nothing");
        assert_eq!(w.blocks[0].steps[0].exercise, "wall-sit");
        let e = w.energy(Some(70.0));
        assert!(e.estimate && (5.0..40.0).contains(&e.value.unwrap()), "{e:?}");
        assert!(w.energy(None).value.is_none());
        let back: Workout = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
        assert_eq!(back, w);
    }
}
