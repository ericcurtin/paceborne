// SPDX-License-Identifier: Apache-2.0
//! A mission for somebody who sits still: the sounds of each scene, without chases, efforts and finds.

use crate::{
    director::{Outcome, Sound},
    format::{clip_id, Beat, Mission},
};
use std::collections::BTreeSet;

/// The sounds of every scene, and what the mission leaves behind. Chases are won. A choice goes the
/// way it went when the mission was run, or the second way, as when nobody chooses.
pub fn listen(mission: &Mission, flags: &BTreeSet<String>) -> (Vec<Vec<Sound>>, Outcome) {
    let mut flags = flags.clone();
    let mut outcome =
        Outcome { mission: mission.id.clone(), finished: true, next_scene: mission.scenes.len(), ..Outcome::default() };
    let scenes = mission
        .scenes
        .iter()
        .map(|scene| {
            let mut out = Vec::new();
            walk(&scene.beats, &mut flags, &mut outcome, &mut out);
            out
        })
        .collect();
    (scenes, outcome)
}

fn walk(beats: &[Beat], flags: &mut BTreeSet<String>, outcome: &mut Outcome, out: &mut Vec<Sound>) {
    for beat in beats {
        match beat {
            Beat::Say { who, style, text } => out.push(Sound::Voice {
                clip: clip_id(&outcome.mission, who, style, text),
                who: who.clone(),
                style: style.clone(),
                text: text.clone(),
            }),
            Beat::Sfx(name) => out.push(Sound::Sfx(name.clone())),
            Beat::Music(name) => out.push(Sound::Music(name.clone())),
            Beat::Pause(s) => out.push(Sound::Pause(*s)),
            Beat::Give { item, count } => *outcome.items.entry(item.clone()).or_default() += count,
            Beat::Set(flag) => {
                flags.insert(flag.clone());
                outcome.flags.insert(flag.clone());
            }
            Beat::Codex(page) => {
                outcome.codex.insert(page.clone());
            }
            Beat::Effort { .. } | Beat::Move { .. } => {}
            Beat::Chase { win, .. } => walk(win, flags, outcome, out),
            Beat::Choice { id, a, b, .. } => {
                let first = flags.contains(&format!("{id}-a"));
                let mark = format!("{id}-{}", if first { "a" } else { "b" });
                flags.insert(mark.clone());
                outcome.flags.insert(mark);
                outcome.choices.insert(id.clone(), usize::from(!first));
                walk(if first { a } else { b }, flags, outcome, out);
            }
            Beat::If { flag, yes, no } => walk(if flags.contains(flag) { yes } else { no }, flags, outcome, out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::parse;

    #[test]
    fn tells_it_as_it_was_run() {
        let mission = parse(
            r#"mission t
title T
scene start
  IONA: Run!
  effort hard 30
  chase walkers 60
  win
    IONA: Away.
    set clean
  lose
    IONA: Caught.
  end
  choice road 20 "Bridge" "Tunnel"
  a
    IONA: Bridge.
  b
    IONA: Tunnel.
  end
scene end
  if clean
    IONA: Clean.
  else
    IONA: Not clean.
  end
  give rope 2
"#,
        )
        .unwrap();
        let heard = |flags: &[&str]| {
            let (scenes, outcome) = listen(&mission, &flags.iter().map(ToString::to_string).collect());
            let words = |s: Vec<Sound>| {
                let text = |s| if let Sound::Voice { text, .. } = s { text } else { String::new() };
                s.into_iter().map(text).collect::<Vec<_>>()
            };
            (scenes.into_iter().map(words).collect::<Vec<_>>(), outcome)
        };
        let (scenes, outcome) = heard(&[]);
        assert_eq!(scenes, [vec!["Run!", "Away.", "Tunnel."], vec!["Clean."]]);
        assert!(outcome.finished && outcome.flags.contains("road-b") && outcome.items["rope"] == 2);
        assert_eq!(heard(&["road-a"]).0[0][2], "Bridge.");
    }
}
