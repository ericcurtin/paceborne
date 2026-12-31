// SPDX-License-Identifier: Apache-2.0
//! Puts the texts of the `story` folder into the library.

use std::{fmt::Write as _, fs, path::Path};

fn main() {
    let story = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../story");
    println!("cargo:rerun-if-changed={}", story.display());
    let mut missions = Vec::new();
    find(&story, &mut missions);
    missions.sort();
    let mut out = String::from("pub static MISSIONS: &[(&str, &str)] = &[\n");
    for path in &missions {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        writeln!(out, "    ({name:?}, include_str!({path:?})),").unwrap();
    }
    out.push_str("];\n");
    for name in ["cast", "codex", "extras", "puzzles", "series", "steps"] {
        let path = story.join(format!("{name}.md"));
        writeln!(out, "static {}: &str = include_str!({path:?});", name.to_uppercase()).unwrap();
    }
    fs::write(Path::new(&std::env::var_os("OUT_DIR").unwrap()).join("texts.rs"), out).unwrap();
}

fn find(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            find(&path, out);
        } else if path.extension().is_some_and(|e| e == "mission") {
            out.push(path);
        }
    }
}
