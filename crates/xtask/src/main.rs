// SPDX-License-Identifier: Apache-2.0
//! Build helper. Run `cargo xtask help` for the commands.

mod android;
mod assets;
mod check;
mod demo;
mod icon;
mod images;
mod notices;
mod package;
mod phone;
mod speed;
mod watch;
mod words;

use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

pub type Result<T = ()> = std::result::Result<T, String>;

pub const ID: &str = "io.github.ericcurtin.paceborne";

const HELP: &str = "Usage: cargo xtask <command>

  check                   Fail if git tracks, or would add, a binary file, an image or a file without its licence line
  assets                  Fetch the files listed in assets.toml into generated/
  licences                Gather the licences of the libraries into generated/
  icons [DIR]             Draw the app icon as PNG, ICO and ICNS (default dist/icons)
  package TARGET          Build a release package for one target:
                            android, android-emulator, linux, windows, macos, ios, ios-sim
  demo PLATFORM           Record the tour of the running app as a video:
                            android, ios-sim, linux, windows, macos
  speed [APK]             Measure the installed app on a connected Android device: start, frames, memory.
                          With a package, install it first and measure its first start too
  words                   List the text that the other languages lack
  words all               List every text, with its place
  words sort              Sort the lists, and drop what nobody uses any more

The version of a package comes from PACEBORNE_VERSION, or from Cargo.toml.";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let result = match (arg(0), arg(1)) {
        (Some("check"), _) => check::run(),
        (Some("assets"), _) => assets::fetch().map(drop),
        (Some("licences"), _) => notices::gather("paceborne-app", None),
        (Some("icons"), dir) => images::write_all(Path::new(dir.unwrap_or("dist/icons"))),
        (Some("package"), Some("android")) => show(android::package(false)),
        (Some("package"), Some("android-emulator")) => show(android::package(true)),
        (Some("package"), Some(target)) => {
            package::package(target).map(|all| all.iter().for_each(|p| println!("{}", p.display())))
        }
        (Some("demo"), Some(platform)) => demo::run(platform),
        (Some("speed"), package) => speed::run(package),
        (Some("words"), what) => words::run(what),
        _ => {
            println!("{HELP}");
            Ok(())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn show(path: Result<PathBuf>) -> Result {
    println!("{}", path?.display());
    Ok(())
}

pub fn version() -> String {
    env::var("PACEBORNE_VERSION").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| env!("CARGO_PKG_VERSION").into())
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().to_path_buf()
}

pub fn target_dir() -> PathBuf {
    env::var_os("CARGO_TARGET_DIR").map_or_else(|| root().join("target"), PathBuf::from)
}

pub fn dist() -> PathBuf {
    root().join("dist")
}

pub fn run(command: &mut Command) -> Result {
    eprintln!("+ {command:?}");
    match command.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("{:?} ended with {s}", command.get_program())),
        Err(e) => Err(format!("{:?} did not start: {e}", command.get_program())),
    }
}

pub fn output(command: &mut Command) -> Result<String> {
    let out = command.output().map_err(|e| format!("{:?} did not start: {e}", command.get_program()))?;
    if !out.status.success() {
        return Err(format!("{:?} failed: {}", command.get_program(), String::from_utf8_lossy(&out.stderr)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn write(path: &Path, bytes: &[u8]) -> Result {
    if let Some(dir) = path.parent() {
        make_dir(dir)?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn copy(from: &Path, to: &Path) -> Result {
    if let Some(dir) = to.parent() {
        make_dir(dir)?;
    }
    std::fs::copy(from, to).map(drop).map_err(|e| format!("{} to {}: {e}", from.display(), to.display()))
}

pub fn copy_all(from: &Path, to: &Path) -> Result {
    for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?.flatten() {
        let (path, to) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy_all(&path, &to)?;
        } else {
            copy(&path, &to)?;
        }
    }
    Ok(())
}

pub fn make_dir(dir: &Path) -> Result {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// An empty folder at `dir`.
pub fn fresh(dir: &Path) -> Result {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    make_dir(dir)
}
