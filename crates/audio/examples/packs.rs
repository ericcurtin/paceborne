// SPDX-License-Identifier: Apache-2.0
//! Opens voice packs as the app does, decodes every cue of the coach from them and says what is
//! missing: `cargo run --release -p paceborne-audio --example packs -- FILE...`

use paceborne_audio::{Pack, Voices};
use std::{path::Path, process::ExitCode};

fn main() -> ExitCode {
    let mut voices = Voices::default();
    let mut clips = 0;
    for file in std::env::args().skip(1) {
        match Pack::open(Path::new(&file)) {
            Ok(pack) => {
                println!("{file}: {} clips", pack.len());
                clips += pack.len();
                voices.add(pack);
            }
            Err(e) => {
                eprintln!("{file}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    let cues = include_str!("../../session/cues.txt").lines().filter(|l| !l.starts_with('#'));
    let (mut bad, mut missing, mut seconds) = (0, 0, 0.0);
    for id in cues.filter_map(|l| l.split_once(": ")).map(|(id, _)| format!("cue-{id}")) {
        if !voices.has(&id) {
            println!("{id} is not there");
            missing += 1;
            continue;
        }
        let sound = voices.load(&id).unwrap_or_default();
        let peak = sound.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        if sound.len() < 4_800 || !(0.05..=1.0).contains(&peak) {
            println!("bad clip {id}: {} samples, peak {peak:.2}", sound.len());
            bad += 1;
        }
        seconds += sound.len() as f64 / 48_000.0;
    }
    println!("{clips} clips, {:.1} minutes, {bad} bad, {missing} missing", seconds / 60.0);
    if bad + missing == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
