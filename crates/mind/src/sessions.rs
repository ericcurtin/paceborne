// SPDX-License-Identifier: Apache-2.0
//! Guided quiet times. The words are spoken with pauses, and the pauses stretch to the time that
//! somebody has.

pub use crate::texts::SESSIONS;

/// A line and how much of the silence follows it, compared with the other lines.
pub type Line = (&'static str, f32);

pub struct Session {
    pub key: &'static str,
    pub name: &'static str,
    pub text: &'static str,
    /// The shortest and the longest time that make sense, in minutes.
    pub minutes: (u32, u32),
    /// The kind of quiet time, for the filter.
    pub group: &'static str,
    pub lines: &'static [Line],
}

/// Something to say or to sound at a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    Bell,
    Say(&'static str),
}

/// Seconds that a line takes when it is spoken slowly.
pub fn spoken(line: &str) -> f32 {
    1.0 + line.split_whitespace().count() as f32 / 2.0
}

pub fn find(key: &str) -> Option<&'static Session> {
    SESSIONS.iter().find(|s| s.key == key)
}

impl Session {
    /// It is there to fall asleep with, so nothing may ring at its end.
    fn for_sleep(&self) -> bool {
        self.group == crate::nights::GROUP || self.key == "evening"
    }

    /// The least time in which all lines fit with a short pause after each.
    fn least(&self) -> f32 {
        8.0 + self.lines.iter().map(|l| spoken(l.0) + 2.0).sum::<f32>()
    }

    /// All cues with their seconds, and the whole length.
    pub fn cues(&self, minutes: u32) -> (Vec<(f32, Cue)>, f32) {
        let whole = (minutes.clamp(self.minutes.0, self.minutes.1) as f32 * 60.0).max(self.least());
        let silence = whole - 8.0 - self.lines.iter().map(|l| spoken(l.0)).sum::<f32>();
        let shares: f32 = self.lines.iter().map(|l| l.1).sum();
        let mut at = 4.0;
        let mut out = vec![(0.0, Cue::Bell)];
        // Every pause has two seconds, the rest is shared out.
        let spare = silence - 2.0 * self.lines.len() as f32;
        for (line, share) in self.lines {
            out.push((at, Cue::Say(line)));
            at += spoken(line) + 2.0 + spare * share / shares.max(0.001);
        }
        if !self.for_sleep() {
            out.push((whole - 4.0, Cue::Bell));
        }
        (out, whole)
    }
}

/// A time without words: a bell at both ends, and one every few minutes if wanted.
pub fn silent(minutes: u32, every: Option<u32>) -> Vec<(f32, Cue)> {
    let minutes = minutes.clamp(1, 180);
    let step = every.filter(|e| (1..minutes).contains(e)).unwrap_or(minutes);
    let mut at: Vec<u32> = (0..minutes).step_by(step as usize).collect();
    at.push(minutes);
    at.into_iter().map(|m| (m as f32 * 60.0, Cue::Bell)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_stretch_and_nothing_overlaps() {
        for s in SESSIONS {
            assert!(s.lines.len() >= 8 && s.minutes.0 <= s.minutes.1, "{}", s.key);
            assert!(s.least() <= s.minutes.0 as f32 * 60.0, "{} needs {} s", s.key, s.least());
            for minutes in [s.minutes.0, s.minutes.1, 500] {
                let (cues, whole) = s.cues(minutes);
                assert_eq!(whole, minutes.min(s.minutes.1) as f32 * 60.0);
                for w in cues.windows(2) {
                    let takes = if let Cue::Say(l) = w[0].1 { spoken(l) } else { 3.0 };
                    assert!(w[1].0 >= w[0].0 + takes, "{} {:?}", s.key, w[0]);
                }
            }
            for (line, share) in s.lines {
                assert!(line.ends_with(['.', '?']) && !line.contains("  ") && *share > 0.0, "{line}");
            }
        }
        let keys: std::collections::BTreeSet<_> = SESSIONS.iter().map(|s| s.key).collect();
        assert!(keys.len() == SESSIONS.len() && find("scan").is_some());
    }

    #[test]
    fn nothing_rings_at_the_end_of_a_story_for_the_night() {
        let bells = |key| find(key).unwrap().cues(10).0.iter().filter(|c| c.1 == Cue::Bell).count();
        assert_eq!(["ferry", "train", "greenhouse", "hut", "evening", "first"].map(bells), [1, 1, 1, 1, 1, 2]);
    }

    #[test]
    fn bells_only() {
        assert_eq!(silent(10, None).iter().map(|c| c.0).collect::<Vec<_>>(), [0.0, 600.0]);
        assert_eq!(silent(10, Some(4)).iter().map(|c| c.0).collect::<Vec<_>>(), [0.0, 240.0, 480.0, 600.0]);
        assert_eq!(silent(0, Some(0)).len(), 2);
    }
}
