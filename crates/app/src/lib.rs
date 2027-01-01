// SPDX-License-Identifier: Apache-2.0
//! The screens. Everything they show and do comes from the other crates.

mod app;
mod atlas;
mod before;
mod circle;
mod desktop;
mod folder;
mod given;
pub mod glance;
#[cfg(target_os = "ios")]
mod ios;
mod lock;
mod marks;
mod model;
mod net;
pub mod night;
mod online;
mod options;
#[cfg(target_os = "android")]
mod pulse;
mod ready;
mod run;
mod said;
mod screens;
mod secret;
mod segments;
pub mod sending;
#[cfg(any(test, target_os = "ios"))]
mod shown;
mod sim;
#[cfg(debug_assertions)]
mod steps;
mod sync;
pub mod system;
mod tour;
mod town;
mod ui;
mod ways;

/// Starts the app, and returns when it is closed.
pub fn run() {
    let options = options::Options::from_env();
    if options.help {
        println!("{}", options::HELP);
        return;
    }
    if options.version {
        println!("paceborne {}", version());
        return;
    }
    if paceborne_setup::handle(version()) {
        return;
    }
    marks::mark("library runs");
    let home = options.data_dir.clone().unwrap_or_else(system::data_dir);
    if let Err(e) = unpack_voices(&home, INSIDE, version()) {
        eprintln!("The recorded voices could not be unpacked: {e}");
    }
    app::launch(options);
}

include!(concat!(env!("OUT_DIR"), "/packs.rs"));

/// Writes the coach's voice that comes with this version to the data folder, in place of whatever voices
/// were there. On Android the recording service does this.
fn unpack_voices(dir: &std::path::Path, inside: &[(&str, &[u8])], version: &str) -> std::io::Result<()> {
    let dir = dir.join("voices");
    let mark = dir.join("version");
    if inside.is_empty() || std::fs::read_to_string(&mark).is_ok_and(|v| v == version) {
        return Ok(());
    }
    std::fs::create_dir_all(&dir)?;
    for (name, bytes) in inside {
        let part = dir.join(format!("{name}.part"));
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, dir.join(name))?;
    }
    for entry in std::fs::read_dir(&dir)?.flatten() {
        if !inside.iter().any(|(name, _)| entry.file_name() == *name) {
            let old = entry.path();
            if old.is_dir() {
                std::fs::remove_dir_all(old)?
            } else {
                std::fs::remove_file(old)?
            }
        }
    }
    std::fs::write(mark, version)
}

/// The version of the package, or of the source when it was built by hand.
pub const VERSION: &str = match option_env!("PACEBORNE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

pub fn version() -> &'static str {
    VERSION
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_new_version_replaces_all_voices_once() {
        let home = std::env::temp_dir().join(format!("paceborne-voices-{}", std::process::id()));
        let dir = home.join("voices");
        fs::create_dir_all(dir.join("more")).unwrap();
        for old in ["voices-0123.pack", "voices-4567.pack.part", "more/voices-89ab.pack"] {
            fs::write(dir.join(old), "old").unwrap();
        }
        fs::write(dir.join("version"), "0.1.133").unwrap();
        let coach: &[(&str, &[u8])] = &[("voices-coach.pack", b"new")];
        unpack_voices(&home, coach, "0.1.134").unwrap();
        let mut left: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        left.sort();
        assert_eq!(left, ["version", "voices-coach.pack"]);
        fs::write(dir.join("voices-coach.pack"), "kept").unwrap();
        unpack_voices(&home, coach, "0.1.134").unwrap();
        assert_eq!(fs::read(dir.join("voices-coach.pack")).unwrap(), b"kept");
        fs::remove_dir_all(home).unwrap();
    }
}
