// SPDX-License-Identifier: Apache-2.0
//! Makes a workout from a sentence, such as `20 minutes for legs and core without jumps, easy`.
//! Fixed rules on the device: they look for a time, parts of the body, a level and gear.

use crate::{
    moves::{all, Exercise, Filter, Gear, Group, Level},
    ready::{cool, warm},
    workout::{Block, Step, Workout},
};
use paceborne_words::say;

#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub minutes: u32,
    pub groups: Vec<Group>,
    pub level: Level,
    pub gear: Vec<Gear>,
    pub quiet: bool,
    /// Words after `without` that are no gear and no jumps.
    pub without: Vec<String>,
    /// Something hurts, so the app says what it cannot know.
    pub hurts: bool,
    /// The parts of the body that hurt. They are left out.
    pub spare: Vec<Group>,
}

const GROUPS: [(Group, &[&str]); 6] = [
    (Group::Legs, &["leg", "legs", "hip", "hips", "bottom", "thigh", "thighs", "knee", "knees", "lower"]),
    (Group::Upper, &["arm", "arms", "chest", "shoulder", "shoulders", "upper", "push-ups", "pull-ups"]),
    (Group::Core, &["core", "belly", "abs", "middle", "stomach", "back"]),
    (Group::Cardio, &["cardio", "interval", "intervals", "hiit", "sweat", "breath", "endurance"]),
    (Group::Mobility, &["mobility", "stretch", "stretching", "supple", "stiff", "loosen", "recovery"]),
    (Group::Yoga, &["yoga", "flow"]),
];

const GEAR: [(Gear, &[&str]); 4] = [
    (Gear::Dumbbells, &["dumbbell", "dumbbells", "weights", "weight"]),
    (Gear::Band, &["band", "bands"]),
    (Gear::Bar, &["bar", "pull-up"]),
    (Gear::Chair, &["chair", "step", "box"]),
];

fn words(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut out = Vec::new();
    for w in lower.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == ',' || c == '\'')) {
        // A comma ends what `without` belongs to, so it stays as a word.
        let (word, comma) = w.strip_suffix(',').map_or((w, false), |w| (w, true));
        out.extend(word.split(',').filter(|w| !w.is_empty()).map(String::from));
        if comma {
            out.push(",".into());
        }
    }
    out
}

/// Numbers of minutes and hours as they are said.
const SPOKEN: [(&str, u32); 12] = [
    ("one", 1),
    ("two", 2),
    ("five", 5),
    ("ten", 10),
    ("fifteen", 15),
    ("twenty", 20),
    ("twenty-five", 25),
    ("thirty", 30),
    ("forty", 40),
    ("forty-five", 45),
    ("fifty", 50),
    ("sixty", 60),
];

/// Reads the sentence. `have` is the gear that somebody owns.
pub fn read(text: &str, have: &[Gear]) -> Wish {
    let words = words(text);
    let mut wish = Wish {
        minutes: 20,
        groups: Vec::new(),
        level: Level::Middle,
        gear: have.to_vec(),
        quiet: false,
        without: Vec::new(),
        hurts: false,
        spare: Vec::new(),
    };
    let mut not = false;
    // What was named and whether something hurts since the last comma.
    let (mut named, mut hurts) = (None, false);
    for (i, w) in words.iter().enumerate() {
        let w = w.as_str();
        let gear = GEAR.iter().find(|g| g.1.contains(&w)).map(|g| g.0);
        let group = GROUPS.iter().find(|g| g.1.contains(&w)).map(|g| g.0);
        match w {
            "without" | "no" | "not" => {
                not = true;
                continue;
            }
            "," | "but" | "with" | "for" => {
                not = false;
                if w != "with" {
                    (named, hurts) = (None, false);
                }
            }
            "and" | "or" | "any" | "the" | "my" | "a" => continue,
            "quiet" | "quietly" | "neighbours" => wish.quiet = true,
            "easy" | "gentle" | "light" | "beginner" | "tired" => wish.level = Level::Easy,
            "hard" | "tough" | "strong" => wish.level = Level::Hard,
            "hurts" | "hurt" | "pain" | "painful" | "sore" | "injury" | "injured" | "ache" | "aches" => {
                (wish.hurts, hurts) = (true, true);
                wish.spare.extend(named);
            }
            "half" if words.get(i + 1).is_some_and(|n| n == "an" || n == "hour") => wish.minutes = 30,
            _ => {}
        }
        if not {
            match (w, gear, group) {
                ("gear" | "equipment" | "anything", ..) => wish.gear.clear(),
                ("jump" | "jumps" | "jumping" | "noise", ..) => wish.quiet = true,
                (_, Some(g), _) => wish.gear.retain(|h| *h != g),
                _ if w.len() > 3 => wish.without.push(w.trim_end_matches('s').into()),
                _ => {}
            }
            continue;
        }
        if let Some(g) = gear.filter(|g| !wish.gear.contains(g)) {
            wish.gear.push(g);
        }
        if let Some(g) = group {
            named = group;
            if hurts {
                wish.spare.push(g);
            } else if !wish.groups.contains(&g) {
                wish.groups.push(g);
            }
        }
        let digits = w.trim_end_matches(|c: char| c.is_alphabetic() || c == '-');
        let spoken = match w {
            "an" if i > 0 && words[i - 1] == "half" => None,
            "an" => Some(1),
            _ => SPOKEN.iter().find(|s| s.0 == w).map(|s| s.1),
        };
        if let Some(n) = spoken.or(digits.parse::<u32>().ok()) {
            let unit = if spoken.is_none() && digits.len() < w.len() {
                &w[digits.len()..]
            } else {
                words.get(i + 1).map_or("", |w| w)
            };
            let unit = unit.trim_start_matches('-');
            if unit.starts_with("min") {
                wish.minutes = n;
            } else if matches!(unit, "h" | "hour" | "hours") {
                wish.minutes = n * 60;
            }
        }
    }
    wish.groups.retain(|g| !wish.spare.contains(g));
    if wish.groups.is_empty() {
        wish.groups =
            [Group::Legs, Group::Upper, Group::Core].into_iter().filter(|g| !wish.spare.contains(g)).collect();
    }
    wish.minutes = wish.minutes.clamp(5, 90);
    wish.quiet |= wish.hurts;
    wish
}

impl Wish {
    /// What was understood, for the screen.
    pub fn text(&self) -> String {
        let groups: Vec<String> = self.groups.iter().map(|g| g.name().to_lowercase()).collect();
        let level = match self.level {
            Level::Easy => "easy",
            Level::Middle => "medium",
            Level::Hard => "hard",
        };
        let mut out = say!("About {} minutes, {level}: {}", self.minutes, groups.join("; "));
        if self.quiet {
            out.push_str(&say!("; without jumps"));
        }
        for w in &self.without {
            out.push_str(&say!("; without {w}"));
        }
        out + "."
    }

    fn fits(&self, e: &Exercise) -> bool {
        let filter = Filter {
            groups: self.groups.clone(),
            gear: Some(self.gear.clone()),
            most: Some(self.level),
            quiet: self.quiet,
            ..Filter::default()
        };
        let text = format!("{} {} {}", e.name, e.key, e.works).to_lowercase();
        filter.fits(e) && !self.without.iter().any(|w| text.contains(w.as_str()))
    }

    /// The exercises, one group after the other. Each `turn` begins at another one.
    fn pick(&self, count: usize, turn: usize) -> Vec<&'static Exercise> {
        let mut lists: Vec<Vec<&'static Exercise>> = Vec::new();
        for g in &self.groups {
            let mut list: Vec<_> = all().filter(|e| e.group == *g && self.fits(e)).collect();
            // The ones of the wished level come first, then the others from a different start each time.
            list.sort_by_key(|e| (self.level as i32 - e.level as i32).abs());
            if !list.is_empty() {
                let by = turn * count.div_ceil(self.groups.len()) % list.len();
                list.rotate_left(by);
                lists.push(list);
            }
        }
        let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
        (0..longest).flat_map(|i| lists.iter().filter_map(move |l| l.get(i).copied())).take(count).collect()
    }

    /// Nothing when no exercise fits.
    pub fn workout(&self, id: &str, turn: usize) -> Option<Workout> {
        let calm = self.groups.iter().all(|g| matches!(g, Group::Mobility | Group::Yoga));
        let whole = !calm && self.minutes >= 15;
        let around = if whole { warm().seconds() + cool().seconds() } else { 0.0 };
        let left = (self.minutes * 60) as f32 - around;
        let (rest, round_rest) = match (calm, self.level) {
            (true, _) => (5, 10),
            (_, Level::Easy) => (30, 60),
            (_, Level::Middle) => (25, 60),
            (_, Level::Hard) => (20, 60),
        };
        // Of all numbers of exercises and rounds, the ones that come closest to the time.
        let mut best: Option<(f32, Block)> = None;
        for count in if calm { 4..=12 } else { 3..=7 } {
            let steps: Vec<Step> = self.pick(count, turn).into_iter().map(Step::usual).collect();
            if steps.is_empty() {
                return None;
            }
            for rounds in 1..=if calm { 3 } else { 6 } {
                let block = Block::new("Main part", rounds, rest, round_rest, steps.clone());
                let off = (block.seconds() - left).abs();
                if best.as_ref().is_none_or(|b| off < b.0) {
                    best = Some((off, block));
                }
            }
        }
        let main = best?.1;
        let blocks = if whole { vec![warm(), main, cool()] } else { vec![main] };
        let mut names: Vec<String> = self.groups.iter().map(|g| g.name().to_lowercase()).collect();
        if let Some(first) = names.first_mut() {
            *first = self.groups[0].name().into();
        }
        let name = if self.groups.len() == 3 { "Whole body".to_string() } else { names.join("; ") };
        let w = Workout::new(id, &name, "", blocks);
        Some(Workout { name: say!("{name}, {} min", w.minutes()), ..w })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_sentence() {
        let w = read("20 minutes for legs and core without jumps, easy", &[Gear::Bar]);
        assert_eq!((w.minutes, w.level, w.quiet, w.hurts), (20, Level::Easy, true, false));
        assert_eq!(w.groups, [Group::Legs, Group::Core]);
        assert_eq!(w.gear, [Gear::Bar]);
        assert!(w.without.is_empty());
        assert_eq!(w.text(), "About 20 minutes, easy: legs and hips; core; without jumps.");
    }

    #[test]
    fn gear_time_and_what_to_leave_out() {
        let w = read("half an hour, arms with dumbbells, no squats, hard", &[]);
        assert_eq!((w.minutes, w.level), (30, Level::Hard));
        assert_eq!(
            (w.gear, w.groups, w.without),
            (vec![Gear::Dumbbells], vec![Group::Upper], vec!["squat".to_string()])
        );
        assert!(read("no gear, 10min", &[Gear::Band]).gear.is_empty());
        assert_eq!(read("10min", &[]).minutes, 10);
        assert_eq!(read("1 hour of yoga", &[]).minutes, 60);
        assert_eq!(read("an hour of yoga", &[]).minutes, 60);
        assert_eq!(read("ten minutes, half an hour is too long", &[]).minutes, 30);
        assert_eq!(read("Forty-five minutes for one arm", &[]).minutes, 45);
        let sore = read("my knee hurts", &[]);
        assert!(sore.hurts && sore.quiet);
        assert_eq!(sore.groups, [Group::Upper, Group::Core]);
        assert_eq!(read("legs, but pain in my back", &[]).groups, [Group::Legs]);
    }

    #[test]
    fn comes_close_to_the_time() {
        for text in [
            "10 min",
            "20 min legs easy",
            "30 min core hard",
            "45 min",
            "15 min yoga",
            "25 min cardio quiet",
            "12 min stretch",
        ] {
            let wish = read(text, &[]);
            for turn in 0..4 {
                let w = wish.workout("x", turn).expect(text);
                assert!(w.problems().is_empty(), "{text}: {:?}", w.problems());
                let off = (f64::from(w.minutes()) - f64::from(wish.minutes)).abs();
                assert!(off <= (f64::from(wish.minutes) * 0.2).max(2.0), "{text} {turn}: {}", w.minutes());
                assert!(w.gear().iter().all(|g| wish.gear.contains(g) || *g == Gear::Chair));
                assert!(!(wish.quiet && w.has_jumps()));
            }
        }
    }

    #[test]
    fn another_turn_is_another_workout() {
        let wish = read("20 min whole body", &[]);
        assert_ne!(wish.workout("x", 0), wish.workout("x", 1));
    }
}
