// SPDX-License-Identifier: Apache-2.0
//! Files that are too large or not text, such as recorded voices. They live in GitHub releases and
//! are named, with their checksums, in `assets.toml`.

use crate::{make_dir, root, run, Result};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use std::{fmt::Write as _, fs, path::PathBuf, process::Command};

#[derive(Deserialize)]
pub struct Asset {
    pub name: String,
    pub release: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Default, Deserialize)]
struct List {
    #[serde(default)]
    asset: Vec<Asset>,
}

pub fn list() -> Result<Vec<Asset>> {
    let path = root().join("assets.toml");
    let text = match fs::read_to_string(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other.map_err(|e| format!("{}: {e}", path.display()))?,
    };
    toml::from_str::<List>(&text).map(|l| l.asset).map_err(|e| format!("assets.toml: {e}"))
}

pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Downloads a file unless it is there already, and checks it.
pub fn download(url: &str, to: &PathBuf, sha256: &str) -> Result {
    if fs::read(to).is_ok_and(|b| digest(&b) == sha256) {
        return Ok(());
    }
    make_dir(to.parent().unwrap())?;
    let part = to.with_extension("part");
    run(Command::new("curl").args(["-fsSL", "--retry", "3", "-o"]).arg(&part).arg(url))?;
    let found = digest(&fs::read(&part).map_err(|e| e.to_string())?);
    if found != sha256 {
        return Err(format!("{url} has the checksum {found}, not {sha256}"));
    }
    fs::rename(&part, to).map_err(|e| e.to_string())
}

/// Fetches what goes into the app and returns the paths.
pub fn fetch() -> Result<Vec<PathBuf>> {
    let dir = root().join("generated/assets");
    let assets = list()?;
    // Packs of an older list would go into the packages too.
    for old in fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
        let listed = assets.iter().any(|a| old.file_name().is_some_and(|n| n == &a.name[..]));
        if old.extension().is_some_and(|e| e == "pack") && !listed {
            fs::remove_file(&old).map_err(|e| format!("{}: {e}", old.display()))?;
        }
    }
    let mut out = Vec::new();
    for asset in assets {
        let to = dir.join(&asset.name);
        let url = format!("{}/releases/download/{}/{}", env!("CARGO_PKG_REPOSITORY"), asset.release, asset.name);
        download(&url, &to, &asset.sha256)?;
        if fs::metadata(&to).map(|m| m.len()).ok() != Some(asset.size) {
            return Err(format!("{} does not have the size in assets.toml", asset.name));
        }
        out.push(to);
    }
    Ok(out)
}
