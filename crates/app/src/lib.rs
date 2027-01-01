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
mod voices;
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
    if let Err(e) = unpack_voices(&options.data_dir.clone().unwrap_or_else(system::data_dir)) {
        eprintln!("The recorded voices could not be unpacked: {e}");
    }
    app::launch(options);
}

include!(concat!(env!("OUT_DIR"), "/packs.rs"));

/// Writes the voices that come with this version to where downloaded ones are too. On Android the
/// recording service does this.
fn unpack_voices(dir: &std::path::Path) -> std::io::Result<()> {
    let dir = dir.join("voices");
    let mark = dir.join("version");
    if INSIDE.is_empty() || std::fs::read_to_string(&mark).is_ok_and(|v| v == version()) {
        return Ok(());
    }
    std::fs::create_dir_all(&dir)?;
    for (name, bytes) in INSIDE {
        let part = dir.join(format!("{name}.part"));
        std::fs::write(&part, bytes)?;
        // Packs of the app come first in the order of names, downloaded ones win over them.
        std::fs::rename(&part, dir.join(format!("0-{name}")))?;
    }
    std::fs::write(mark, version())
}

/// The version of the package, or of the source when it was built by hand.
pub fn version() -> &'static str {
    option_env!("PACEBORNE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}
