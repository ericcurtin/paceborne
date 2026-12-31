// SPDX-License-Identifier: Apache-2.0
//! Music that the app plays for the whole run: a beat at the runner's steps, or files that the
//! runner brings.

use super::{maps::bytes, settings::Loudness};
use crate::{
    model::App,
    run, system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Segments, Stepper, Switch},
        pictures,
    },
    voices::is_in_use,
};
use dioxus::prelude::*;
use paceborne_audio::{songs, Playing, RATES, USUAL};
use paceborne_session::Music;
use paceborne_store::profile::Headset;
use paceborne_tracker::link::{Ask, MusicAsk};
use std::path::{Path, PathBuf};

pub fn name(music: Music) -> &'static str {
    match music {
        Music::None => "Off",
        Music::Beat { .. } => "Beat",
        Music::Files { .. } => "Files",
    }
}

#[derive(Clone, Debug, PartialEq)]
struct File {
    path: PathBuf,
    seconds: Option<f64>,
    size: u64,
}

fn files(dir: &Path) -> Vec<File> {
    let file = |path: PathBuf| File {
        seconds: songs::check(&path).flatten(),
        size: path.metadata().map_or(0, |m| m.len()),
        path,
    };
    songs::list(dir).into_iter().map(file).collect()
}

/// Copies what can be played, and gives back the names of the others.
fn keep(dir: &Path, picked: &[PathBuf], copies: bool) -> Vec<String> {
    let to = dir.join(songs::FOLDER);
    let mut left = Vec::new();
    for file in picked {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let known = Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| songs::KINDS.contains(&e.to_lowercase().as_str()));
        let good = known
            && songs::check(file).is_some()
            && std::fs::create_dir_all(&to).and_then(|()| std::fs::copy(file, to.join(&name))).is_ok();
        if !good {
            left.push(name);
        }
        if copies {
            let _ = std::fs::remove_file(file);
        }
    }
    left
}

#[component]
pub fn MusicPage() -> Element {
    let app = use_context::<App>();
    let (music, loud, headset) = {
        let p = app.profile.read();
        (p.cues.music, p.cues.loud.music, p.headset)
    };
    let choose = move |music| app.set(|p| p.cues.music = music);
    rsx! {
        Head { title: "Music for the whole run" }
        section { class: "card",
            Segments { label: "Music", options: vec!["Off".into(), "A beat".into(), "Your files".into()],
                chosen: match music { Music::None => 0, Music::Beat { .. } => 1, Music::Files { .. } => 2 },
                onchange: move |i: usize| choose([Music::None, Music::Beat { rate: None }, Music::Files { mixed: false }][i]) }
            p { class: "muted",
                match music {
                    Music::None => "The app plays no music of its own. Any music player works beside it, and goes quieter while somebody speaks.",
                    Music::Beat { .. } => "The app makes this music itself while you go. It gets quieter while somebody speaks and rests when you pause.",
                    Music::Files { .. } => "The app plays your files one after another. They get quieter while somebody speaks and rest when you pause.",
                }
            }
            if music != Music::None {
                Loudness { name: "This music", value: loud, onchange: move |v| app.set(|p| p.cues.loud.music = v) }
            }
        }
        if let Music::Beat { rate } = music {
            div { class: "rows",
                Switch { title: "At your own steps", text: "It follows how quickly you step. Off: always the same, to hold on to.", on: rate.is_none(),
                    onchange: move |on: bool| choose(Music::Beat { rate: (!on).then_some(USUAL) }) }
            }
            if let Some(steps) = rate {
                section { class: "card",
                    Stepper { label: "Steps a minute", text: "{steps} steps a minute",
                        onstep: move |d: i32| choose(Music::Beat { rate: Some((i32::from(steps) + d * 2).clamp(i32::from(*RATES.start()), i32::from(*RATES.end())) as u8) }) }
                    p { class: "fine", "Most people step 150 to 180 times a minute when they run, and 100 to 130 times when they walk." }
                }
            }
        }
        if let Music::Files { mixed } = music { Files { mixed } }
        if system::IS_ANDROID {
            section { class: "card",
                div { class: "field", span { "The buttons of your headset" }
                    Segments { label: "Buttons of the headset", options: vec!["Music".into(), "Recording".into(), "Nothing".into()],
                        chosen: match headset { Headset::Music => 0, Headset::Recording => 1, Headset::Nothing => 2 },
                        onchange: move |i: usize| app.set(|p| p.headset = [Headset::Music, Headset::Recording, Headset::Nothing][i]) }
                }
                p { class: "fine",
                    match headset {
                        Headset::Music => "One press stops this music or lets it go on. Two presses take the next song.",
                        Headset::Recording => "One press pauses the recording or lets it go on. Two presses end a lap. While another player plays, the buttons belong to that one.",
                        Headset::Nothing => "The buttons do nothing here.",
                    }
                }
            }
        }
        p { class: "fine", "For the next recording." }
    }
}

#[component]
fn Files(mixed: bool) -> Element {
    let app = use_context::<App>();
    let mut busy = use_signal(|| false);
    let mut mine = use_resource(move || async move {
        let dir = app.dir();
        tokio::task::spawn_blocking(move || files(&dir)).await.unwrap_or_default()
    });
    let used = is_in_use(app);
    let add = move |_| async move {
        let picked = pictures::files().await;
        if picked.is_empty() {
            return;
        }
        busy.set(true);
        let dir = app.dir();
        let left = tokio::task::spawn_blocking(move || keep(&dir, &picked, system::IS_PHONE)).await.unwrap_or_default();
        busy.set(false);
        if let Some(first) = left.first() {
            let more = if left.len() > 1 { format!(" and {} more", left.len() - 1) } else { String::new() };
            app.warn(format!(
                "{first}{more} cannot be played. MP3, M4A, AAC, FLAC, OGG and WAV can, without copy protection."
            ));
        }
        mine.restart();
    };
    let mut remove = move |path: PathBuf| {
        if std::fs::remove_file(path).is_err() {
            app.warn("The file could not be removed.");
        }
        mine.restart();
    };
    let list = mine.read().clone();
    rsx! {
        if let Some(list) = list {
            if list.is_empty() {
                p { class: "muted", "There are no files yet." }
            } else {
                div { class: "rows",
                    Switch { title: "In mixed order", text: "Another order for every run", on: mixed, onchange: move |mixed| app.set(|p| p.cues.music = Music::Files { mixed }) }
                }
                div { class: "rows",
                    for file in list {
                        div { key: "{file.path:?}", class: "row",
                            span { class: "row-text", b { "{songs::name(&file.path)}" }
                                span { if let Some(s) = file.seconds { "{paceborne_core::units::duration(s)} \u{b7} " } "{bytes(file.size)}" }
                            }
                            button { class: "icon-button", disabled: used, "aria-label": "Remove {songs::name(&file.path)}", onclick: { let path = file.path.clone(); move |_| remove(path.clone()) }, Glyph { icon: Icon::Trash, size: 20 } }
                        }
                    }
                }
            }
        }
        button { class: "button second full", disabled: used || *busy.read(), onclick: add, if *busy.read() { "Copying" } else { "Add files" } }
        if used { p { class: "muted", role: "status", "A run is not finished yet. The files can be changed after it." } }
        p { class: "fine", "They are copied into the app's own folder and leave it only when you remove them here. A backup does not have them." }
    }
}

/// What plays now, on the live screen.
#[component]
pub fn Strip(playing: Playing) -> Element {
    let app = use_context::<App>();
    let title = match (&playing.title, playing.rate) {
        (Some(title), _) => title.clone(),
        (_, Some(rate)) => format!("{rate} steps a minute"),
        _ => "Your music".into(),
    };
    let stopped = playing.stopped;
    rsx! {
        div { class: "music-strip", role: "group", "aria-label": "Music",
            Glyph { icon: Icon::Song, size: 22 }
            span { class: "row-text", b { "{title}" } if stopped { span { "Stopped" } } }
            button { class: "round-button", "aria-label": if stopped { "Play the music" } else { "Stop the music" },
                onclick: move |_| run::tell(app, Ask::Music(if stopped { MusicAsk::Go } else { MusicAsk::Stop })),
                Glyph { icon: if stopped { Icon::Go } else { Icon::Pause }, size: 22 } }
            if playing.rate.is_none() {
                button { class: "round-button", "aria-label": "Next song", onclick: move |_| run::tell(app, Ask::Music(MusicAsk::Next)), Glyph { icon: Icon::NextSong, size: 22 } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_with_sound_are_kept() {
        let dir = std::env::temp_dir().join(format!("paceborne-music-{}", std::process::id()));
        let from = dir.join("from");
        std::fs::create_dir_all(&from).unwrap();
        let sound: Vec<i16> = (0..48_000).map(|i| ((i as f32 * 0.05).sin() * 9000.0) as i16).collect();
        std::fs::write(from.join("Tune.wav"), paceborne_audio::wav::encode(24_000, &sound)).unwrap();
        std::fs::write(from.join("Words.mp3"), "not music").unwrap();
        std::fs::write(from.join("run.gpx"), "<gpx/>").unwrap();
        let picked: Vec<PathBuf> = ["Tune.wav", "Words.mp3", "run.gpx"].map(|n| from.join(n)).into();
        assert_eq!(keep(&dir, &picked, false), ["Words.mp3", "run.gpx"]);
        let mine = files(&dir);
        assert_eq!(mine.len(), 1);
        assert!(mine[0].seconds.is_some_and(|s| (s - 2.0).abs() < 0.1), "{mine:?}");
        assert!(picked[0].exists());
        keep(&dir, &picked, true);
        assert!(!picked[0].exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
