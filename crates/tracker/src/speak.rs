// SPDX-License-Identifier: Apache-2.0
//! Lines that nobody has recorded, such as those of a mission of one's own. The phone's own speech
//! engine can say them.

use paceborne_audio::Voices;
use paceborne_session::{Coach, Plan};
use paceborne_story::{
    format::{clip_id, Beat},
    library::library,
};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub clip: String,
    pub text: String,
    /// Always the same for the same person, to choose one of the engine's voices.
    pub voice: usize,
    /// Around 1.
    pub pitch: f32,
    pub rate: f32,
}

/// In the order in which they are heard, the coach first.
pub fn missing(plan: &Plan, voices: &Voices) -> Vec<Line> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for line in include_str!("../../../story/cues.txt").lines().filter(|l| !l.starts_with('#')) {
        if let Some((id, text)) = line.split_once(": ") {
            let clip = format!("cue-{id}");
            if !voices.has(&clip) || plan.cues.coach == Coach::Phone {
                out.push(Line { clip, text: text.into(), voice: 0, pitch: 1.0, rate: 1.05 });
            }
        }
    }
    let places = plan.course.iter().flat_map(|c| &c.cues).filter_map(paceborne_session::cues::place);
    for (id, text) in places {
        let clip = format!("cue-{id}");
        if !voices.has(&clip) && seen.insert(clip.clone()) {
            out.push(Line { clip, text, voice: 0, pitch: 1.0, rate: 1.05 });
        }
    }
    for mission in plan.mission.iter().chain(&plan.then).map(|m| &m.mission) {
        mission.walk(&mut |beat| {
            let Beat::Say { who, style, text } = beat else { return };
            let clip = clip_id(&mission.id, who, style, text);
            if !voices.has(&clip) && seen.insert(clip.clone()) {
                let (voice, pitch, rate) = manner(who);
                out.push(Line { clip, text: text.clone(), voice, pitch, rate });
            }
        });
    }
    out
}

/// A pitch and speed that fit the person as far as one engine can.
fn manner(who: &str) -> (usize, f32, f32) {
    let library = library();
    let place = library.cast.iter().position(|p| p.id == who);
    let voice = place.map_or("", |i| &library.cast[i].voice);
    let mut parts = voice.split(',').map(str::trim);
    let man = matches!(parts.next(), Some("man" | "boy"));
    let age: f32 = parts.next().and_then(|a| a.parse().ok()).unwrap_or(35.0);
    let base = if man { 0.82 } else { 1.12 };
    let pitch = base + if age < 14.0 { 0.35 } else { (35.0 - age) * 0.0035 };
    (place.unwrap_or(0) + 1, pitch.clamp(0.6, 1.6), if age > 65.0 { 0.9 } else { 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_session::{CueSettings, MissionPlan};
    use paceborne_story::director::Plan as Length;

    #[test]
    fn everything_unrecorded_is_listed_once() {
        let mission = library().mission("s01m01").unwrap().clone();
        let plan = Plan {
            mission: Some(MissionPlan {
                mission,
                length: Length::Seconds(900.0),
                chase: Default::default(),
                flags: Default::default(),
                from_scene: 0,
                seed: 1,
            }),
            ..Plan::default()
        };
        let all = missing(&plan, &Voices::default());
        let clips: BTreeSet<&str> = all.iter().map(|l| l.clip.as_str()).collect();
        assert!(all.len() > 200 && clips.len() == all.len());
        let phone = Plan { cues: CueSettings { coach: Coach::Phone, ..Default::default() }, ..Plan::default() };
        assert!(missing(&phone, &Voices::default()).iter().all(|l| l.clip.starts_with("cue-")));
        let (iona, tam) = (manner("iona"), manner("tam"));
        assert!(iona.1 > tam.1 && iona.0 != tam.0 && tam.2 < 1.0);
        assert!(all.iter().all(|l| l.clip.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')));
    }
}
