// SPDX-License-Identifier: Apache-2.0
//! Draws the symbols of the app into the build folder, and the Windows program icon when needed. Lists
//! the recorded voices that go into the program.

#[allow(dead_code)]
#[path = "../xtask/src/icon.rs"]
mod icon;

use std::{fmt::Write as _, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=../xtask/src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=PACEBORNE_VERSION");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("looks.rs"), looks(&out)).unwrap();
    fs::write(out.join("packs.rs"), packs()).unwrap();
    fs::write(out.join("licences.txt"), licences()).unwrap();
    #[cfg(windows)]
    windows_icon(&out);
}

/// Every symbol twice: as plain pixels for the window, and as a picture for the page where it is chosen.
fn looks(out: &std::path::Path) -> String {
    const SIZE: u32 = 128;
    let mut list = String::from("[");
    for look in &icon::LOOKS {
        let pixels = icon::draw(look, SIZE, icon::Shape::Rounded);
        let (plain, picture) = (out.join(format!("{}.rgba", look.key)), out.join(format!("{}.png", look.key)));
        fs::write(&plain, &pixels).unwrap();
        let mut encoder = png::Encoder::new(fs::File::create(&picture).unwrap(), SIZE, SIZE);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
        let (key, name) = (look.key, look.name);
        write!(
            list,
            "Look {{ key: {key:?}, name: {name:?}, pixels: include_bytes!({plain:?}), picture: include_bytes!({picture:?}) }},"
        )
        .unwrap();
    }
    list + "]"
}

/// What `cargo xtask licences` has gathered, beside the packs. A build for development does without.
fn licences() -> String {
    let file =
        PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../generated/assets/licences.txt");
    fs::read_to_string(file).unwrap_or_default()
}

/// The packs that `cargo xtask assets` has fetched. Android carries them beside the program.
fn packs() -> String {
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../generated/assets");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<PathBuf> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.retain(|f| f.extension().is_some_and(|e| e == "pack"));
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "android") {
        files.clear();
    }
    files.sort();
    let mut code = String::from("pub const INSIDE: &[(&str, &[u8])] = &[");
    for file in files {
        let file = file.canonicalize().unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        write!(code, "({name:?}, include_bytes!({:?})),", file.display().to_string()).unwrap();
    }
    code + "];\n"
}

#[cfg(windows)]
fn windows_icon(out: &std::path::Path) {
    let path = out.join("app.ico");
    fs::write(&path, ico(&[16, 24, 32, 48, 64])).unwrap();
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon(path.to_str().unwrap())
        .set("ProductName", "Paceborne")
        .set("FileDescription", "Paceborne")
        .set("LegalCopyright", "Apache-2.0");
    resource.compile().unwrap();
}

/// An icon file of plain 32-bit bitmaps.
#[cfg(windows)]
fn ico(sizes: &[u32]) -> Vec<u8> {
    let mut head = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut body = Vec::new();
    for &size in sizes {
        let pixels = icon::draw(&icon::LOOKS[0], size, icon::Shape::Rounded);
        let mask = (size.div_ceil(32) * 4 * size) as usize;
        let start = 6 + 16 * sizes.len() + body.len();
        let length = 40 + pixels.len() + mask;
        head.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        head.extend((length as u32).to_le_bytes());
        head.extend((start as u32).to_le_bytes());
        for v in [40, size, size * 2, 1 | 32 << 16, 0, pixels.len() as u32, 0, 0, 0, 0] {
            body.extend(v.to_le_bytes());
        }
        for row in pixels.chunks(size as usize * 4).rev() {
            for p in row.chunks(4) {
                body.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        body.extend(vec![0; mask]);
    }
    head.extend(body);
    head
}
