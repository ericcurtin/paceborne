// SPDX-License-Identifier: Apache-2.0
//! Words that nobody has recorded, such as the names of places on a route. The phone's own speech
//! engine can say them.

use paceborne_audio::Voices;
use paceborne_session::{Coach, Plan};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub clip: String,
    pub text: String,
}

/// In the order in which they are heard, the coach first.
pub fn missing(plan: &Plan, voices: &Voices) -> Vec<Line> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for line in include_str!("../../session/cues.txt").lines().filter(|l| !l.starts_with('#')) {
        if let Some((id, text)) = line.split_once(": ") {
            let clip = format!("cue-{id}");
            if !voices.has(&clip) || plan.cues.coach == Coach::Phone {
                out.push(Line { clip, text: text.into() });
            }
        }
    }
    let places = plan.course.iter().flat_map(|c| &c.cues).filter_map(paceborne_session::cues::place);
    for (id, text) in places {
        let clip = format!("cue-{id}");
        if !voices.has(&clip) && seen.insert(clip.clone()) {
            out.push(Line { clip, text });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_formats::course::{Course, Cue, Turn};
    use paceborne_session::CueSettings;

    #[test]
    fn everything_unrecorded_is_listed_once() {
        let cue = |text: &str| Cue { name: text.into(), turn: Turn::Note, ..Cue::default() };
        let course = Course { cues: vec![cue("Old Mill"), cue("Old Mill")], ..Course::default() };
        let plan = Plan { course: Some(course), ..Plan::default() };
        let all = missing(&plan, &Voices::default());
        let clips: BTreeSet<&str> = all.iter().map(|l| l.clip.as_str()).collect();
        assert!(all.len() > 200 && clips.len() == all.len());
        assert_eq!(all.iter().filter(|l| l.text.contains("Old Mill")).count(), 1);
        assert!(all.iter().all(|l| l.clip.starts_with("cue-") && !l.text.is_empty()));
        assert!(all.iter().all(|l| l.clip.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')));
        let phone = Plan { cues: CueSettings { coach: Coach::Phone, ..Default::default() }, ..Plan::default() };
        assert_eq!(missing(&phone, &Voices::default()).len() + 1, all.len());
    }
}
