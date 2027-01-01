// SPDX-License-Identifier: Apache-2.0
//! Release packages for everything but Android. Nothing here needs a signing account.

use crate::{
    assets, copy, copy_all, dist, fresh,
    icon::{self, Shape},
    images, notices, output, phone, root, target_dir, version, watch, write, Result, ID,
};
use std::{
    env::consts::ARCH,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const SUMMARY: &str = "Health, activity and story running in one private app";

pub fn package(target: &str) -> Result<Vec<PathBuf>> {
    match target {
        "linux" => linux(),
        "windows" => windows().map(|p| vec![p]),
        "macos" => macos().map(|p| vec![p]),
        "ios" => ios_device(),
        "ios-sim" => ios_simulator().map(|p| vec![p]),
        "watch" => watch::app(false).map(|p| vec![p]),
        "watch-sim" => watch::app(true).map(|p| vec![p]),
        other => Err(format!("unknown target {other}")),
    }
}

/// The kind of machine that this one is, such as `aarch64-unknown-linux-gnu`.
pub fn rustc_host() -> Result<String> {
    let text = output(Command::new("rustc").arg("-vV"))?;
    text.lines().find_map(|l| l.strip_prefix("host: ")).map(String::from).ok_or_else(|| "rustc names no host".into())
}

/// Builds the program with its voices inside and returns its path.
pub fn build(triple: Option<&str>) -> Result<PathBuf> {
    assets::fetch()?;
    notices::gather("paceborne-app", triple)?;
    let mut cargo = Command::new(env!("CARGO"));
    cargo.current_dir(root()).env("PACEBORNE_VERSION", version());
    cargo.args(["build", "--release", "--locked", "-p", "paceborne-app"]);
    let mut dir = target_dir();
    if let Some(t) = triple {
        cargo.args(["--target", t]);
        dir.push(t);
        if t == SIMULATOR {
            cargo.env("CARGO_TARGET_AARCH64_APPLE_IOS_SIM_RUSTFLAGS", simulated_rights()?);
        }
    }
    crate::run(&mut cargo)?;
    Ok(dir.join("release").join(if cfg!(windows) { "paceborne.exe" } else { "paceborne" }))
}

/// A simulator does not look at the signature for the rights of an app, but into the program.
fn simulated_rights() -> Result<String> {
    let name = format!("<key>application-identifier</key><string>SIMULATED0.{ID}</string>");
    let rights = rights("simulator", &(name + HEALTH))?;
    let binary = rights.with_extension("der");
    crate::run(
        Command::new("derq").args(["query", "-f", "xml", "-i"]).arg(&rights).arg("-o").arg(&binary).arg("--raw"),
    )?;
    let section = |name: &str, file: &Path| format!("-C link-arg=-Wl,-sectcreate,__TEXT,{name},{}", file.display());
    Ok([section("__entitlements", &rights), section("__ents_der", &binary)].join(" "))
}

fn make_executable(path: &Path) -> Result {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let _ = path;
    Ok(())
}

fn linux() -> Result<Vec<PathBuf>> {
    let program = build(None)?;
    Ok(vec![app_image(&program)?, deb(&program)?])
}

fn desktop_entry() -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Paceborne\nComment={SUMMARY}\nExec=paceborne\nIcon={ID}\nCategories=Sports;Utility;\nStartupWMClass=paceborne\nX-AppImage-Version={}\n",
        version()
    )
}

/// The program itself is the first part of the file, so it starts at once and needs no FUSE. The
/// file system behind it holds what menus and file managers want to know. The web view and GTK
/// are those of the system.
fn app_image(program: &Path) -> Result<PathBuf> {
    let tree = dist().join("appdir");
    fresh(&tree)?;
    let icon = images::png(256, Shape::Rounded);
    write(&tree.join(format!("{ID}.desktop")), desktop_entry().as_bytes())?;
    write(&tree.join(format!("{ID}.png")), &icon)?;
    write(&tree.join(format!("usr/share/icons/hicolor/256x256/apps/{ID}.png")), &icon)?;
    write(&tree.join(".DirIcon"), &icon)?;
    copy(&root().join("LICENSE"), &tree.join("usr/share/doc/paceborne/copyright"))?;
    copy(&root().join("NOTICE"), &tree.join("usr/share/doc/paceborne/NOTICE"))?;
    write(&tree.join("AppRun"), b"#!/bin/sh\nexec \"$APPIMAGE\" \"$@\"\n")?;
    make_executable(&tree.join("AppRun"))?;
    let files = dist().join("appdir.squashfs");
    let _ = fs::remove_file(&files);
    let mut squash = Command::new("mksquashfs");
    squash.arg(&tree).arg(&files).args(["-root-owned", "-noappend", "-no-progress", "-comp", "zstd"]);
    // The same source gives the same file.
    squash.args(["-mkfs-time", "0", "-all-time", "0"]);
    crate::run(&mut squash)?;

    let mut bytes = fs::read(program).map_err(|e| format!("{}: {e}", program.display()))?;
    let end = elf_end(&bytes).ok_or("the program is not a 64-bit ELF file")?;
    if end != bytes.len() {
        return Err(format!("the program has {} bytes, but its headers end at {end}", bytes.len()));
    }
    // The mark of this kind of file, in bytes that the loader does not read.
    bytes[8..11].copy_from_slice(b"AI\x02");
    bytes.extend(fs::read(&files).map_err(|e| e.to_string())?);
    let out = dist().join(format!("Paceborne-{}-linux-{ARCH}.AppImage", version()));
    write(&out, &bytes)?;
    make_executable(&out)?;
    Ok(out)
}

/// Where the section headers end. Readers of the package look for the file system there.
fn elf_end(elf: &[u8]) -> Option<usize> {
    if elf.get(..5)? != b"\x7fELF\x02" {
        return None;
    }
    let half = |at: usize| Some(usize::from(u16::from_le_bytes(elf.get(at..at + 2)?.try_into().ok()?)));
    let start = u64::from_le_bytes(elf.get(0x28..0x30)?.try_into().ok()?) as usize;
    Some(start + half(0x3A)? * half(0x3C)?)
}

fn deb(program: &Path) -> Result<PathBuf> {
    let tree = dist().join("deb");
    fresh(&tree)?;
    copy(program, &tree.join("usr/bin/paceborne"))?;
    write(&tree.join(format!("usr/share/applications/{ID}.desktop")), desktop_entry().as_bytes())?;
    for size in [48, 128, 256, 512] {
        let path = format!("usr/share/icons/hicolor/{size}x{size}/apps/{ID}.png");
        write(&tree.join(path), &images::png(size, Shape::Rounded))?;
    }
    copy(&root().join("LICENSE"), &tree.join("usr/share/doc/paceborne/copyright"))?;
    copy(&root().join("NOTICE"), &tree.join("usr/share/doc/paceborne/NOTICE"))?;
    let arch = if ARCH == "aarch64" { "arm64" } else { "amd64" };
    let size = fs::metadata(program).map_or(0, |m| m.len() / 1024);
    let control = format!(
        "Package: paceborne\nVersion: {}\nArchitecture: {arch}\nMaintainer: The Paceborne authors <noreply@github.com>\nInstalled-Size: {size}\nDepends: libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0, libssl3t64 | libssl3, libasound2t64 | libasound2, libdbus-1-3, libc6 (>= 2.35)\nSection: misc\nPriority: optional\nHomepage: {}\nDescription: {SUMMARY}\n Records runs, walks and rides, follows sleep and health, and turns a run into a story.\n All data stays on this computer.\n",
        version(),
        env!("CARGO_PKG_REPOSITORY"),
    );
    write(&tree.join("DEBIAN/control"), control.as_bytes())?;
    let out = dist().join(format!("paceborne_{}_{arch}.deb", version()));
    crate::run(Command::new("dpkg-deb").args(["--root-owner-group", "--build"]).arg(&tree).arg(&out))?;
    Ok(out)
}

/// The program installs itself when its name contains `-setup`.
fn windows() -> Result<PathBuf> {
    let program = build(None)?;
    let out = dist().join(format!("Paceborne-{}-windows-{ARCH}-setup.exe", version()));
    copy(&program, &out)?;
    Ok(out)
}

pub fn plist(id: &str, entries: &str) -> String {
    plist_of(id, "paceborne", "APPL", entries)
}

pub fn plist_of(id: &str, program: &str, kind: &str, entries: &str) -> String {
    let version = version();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>CFBundleDevelopmentRegion</key><string>en</string>\n<key>CFBundleName</key><string>Paceborne</string>\n<key>CFBundleDisplayName</key><string>Paceborne</string>\n<key>CFBundleExecutable</key><string>{program}</string>\n<key>CFBundleIdentifier</key><string>{id}</string>\n<key>CFBundlePackageType</key><string>{kind}</string>\n<key>CFBundleShortVersionString</key><string>{version}</string>\n<key>CFBundleVersion</key><string>{version}</string>\n<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>\n<key>ITSAppUsesNonExemptEncryption</key><false/>\n<key>NSBluetoothAlwaysUsageDescription</key><string>To read your heart-rate strap, foot pod or other sensor while you record.</string>\n{entries}</dict></plist>\n"
    )
}

/// The Mac app bundle, signed for this machine only.
pub fn mac_app() -> Result<PathBuf> {
    std::env::set_var("MACOSX_DEPLOYMENT_TARGET", "12.0");
    let program = build(Some("aarch64-apple-darwin"))?;
    let app = dist().join("Paceborne.app");
    fresh(&app)?;
    copy(&program, &app.join("Contents/MacOS/paceborne"))?;
    write(&app.join("Contents/Resources/paceborne.icns"), &images::icns())?;
    copy(&root().join("LICENSE"), &app.join("Contents/Resources/LICENSE"))?;
    copy(&root().join("NOTICE"), &app.join("Contents/Resources/NOTICE"))?;
    let info = plist(
        ID,
        "<key>CFBundleIconFile</key><string>paceborne</string>\n<key>LSMinimumSystemVersion</key><string>12.0</string>\n<key>LSApplicationCategoryType</key><string>public.app-category.healthcare-fitness</string>\n<key>NSHighResolutionCapable</key><true/>\n",
    );
    write(&app.join("Contents/Info.plist"), info.as_bytes())?;
    copy_all(&root().join(phone::WORDS), &app.join("Contents/Resources"))?;
    crate::run(Command::new("codesign").args(["--force", "--deep", "--sign", "-"]).arg(&app))?;
    Ok(app)
}

fn macos() -> Result<PathBuf> {
    let app = mac_app()?;
    let stage = dist().join("dmg");
    fresh(&stage)?;
    crate::run(Command::new("cp").arg("-R").arg(&app).arg(&stage))?;
    crate::run(Command::new("ln").args(["-s", "/Applications"]).arg(stage.join("Applications")))?;
    let dmg = dist().join(format!("Paceborne-{}-macos-aarch64.dmg", version()));
    let mut image = Command::new("hdiutil");
    image.args(["create", "-ov", "-format", "UDZO", "-volname", "Paceborne", "-srcfolder"]).arg(&stage).arg(&dmg);
    crate::run(&mut image)?;
    Ok(dmg)
}

const SIMULATOR: &str = "aarch64-apple-ios-sim";
pub const HEALTH: &str = "<key>com.apple.developer.healthkit</key><true/>";

/// Whoever signs an app for a phone or a watch finds here which rights it asks for.
pub fn rights(name: &str, asked: &str) -> Result<PathBuf> {
    let rights = dist().join(format!("rights-{name}.plist"));
    let text =
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>{asked}</dict></plist>\n");
    write(&rights, text.as_bytes())?;
    Ok(rights)
}

/// Signs for nobody. What lies inside has to be signed before.
pub fn sign(what: &Path, rights: Option<PathBuf>) -> Result {
    let mut sign = Command::new("codesign");
    sign.args(["--force", "--sign", "-"]);
    if let Some(rights) = rights {
        sign.arg("--entitlements").arg(rights);
    }
    crate::run(sign.arg(what))
}

/// The iPhone app bundle for a device or the simulator.
pub fn ios_app(simulator: bool) -> Result<PathBuf> {
    std::env::set_var("IPHONEOS_DEPLOYMENT_TARGET", "15.0");
    let triple = if simulator { SIMULATOR } else { "aarch64-apple-ios" };
    let program = build(Some(triple))?;
    let app = dist().join(triple).join("Paceborne.app");
    fresh(&app)?;
    copy(&program, &app.join("paceborne"))?;
    copy(&root().join("LICENSE"), &app.join("LICENSE"))?;
    copy(&root().join("NOTICE"), &app.join("NOTICE"))?;
    for (name, size) in [("Icon60@2x", 120), ("Icon60@3x", 180), ("Icon76@2x~ipad", 152), ("Icon83.5@2x~ipad", 167)] {
        write(&app.join(format!("{name}.png")), &images::png(size, Shape::Full))?;
    }
    let mut others = String::new();
    for look in icon::OTHERS {
        for (name, size) in [("@2x", 120), ("@3x", 180), ("@2x~ipad", 152)] {
            write(&app.join(format!("{}{name}.png", look.name)), &images::png_of(size, Shape::Full, &look))?;
        }
        others += &format!(
            "<key>{0}</key><dict><key>CFBundleIconFiles</key><array><string>{0}</string></array></dict>",
            look.name
        );
    }
    let others = format!("<key>CFBundleAlternateIcons</key><dict>{others}</dict>");
    let platform = if simulator { "iPhoneSimulator" } else { "iPhoneOS" };
    let info = plist(ID, &format!(
        "<key>LSRequiresIPhoneOS</key><true/>\n<key>NSSupportsLiveActivities</key><true/>\n<key>CFBundleURLTypes</key><array><dict><key>CFBundleURLName</key><string>{ID}</string><key>CFBundleURLSchemes</key><array><string>paceborne</string></array></dict></array>\n<key>UIBackgroundModes</key><array><string>location</string><string>audio</string><string>bluetooth-central</string><string>workout-processing</string></array>\n<key>NSLocationWhenInUseUsageDescription</key><string>To measure distance and pace and to draw your route while you record. It never leaves the phone.</string>\n<key>NSFaceIDUsageDescription</key><string>To unlock Paceborne, when you have switched on its lock.</string>\n<key>NSMotionUsageDescription</key><string>To count steps while you record. They carry the distance through tunnels and on a treadmill.</string>\n<key>NSHealthShareUsageDescription</key><string>To show your steps, sleep, heart rate and workouts from your watch and other apps. They never leave the phone.</string>\n<key>NSHealthUpdateUsageDescription</key><string>To give your recordings and your weight to your other health apps, when you have switched that on.</string>\n<key>MinimumOSVersion</key><string>15.0</string>\n<key>CFBundleSupportedPlatforms</key><array><string>{platform}</string></array>\n<key>UIDeviceFamily</key><array><integer>1</integer><integer>2</integer></array>\n<key>UILaunchScreen</key><dict/>\n<key>UIRequiredDeviceCapabilities</key><array><string>arm64</string></array>\n<key>UISupportedInterfaceOrientations</key><array><string>UIInterfaceOrientationPortrait</string><string>UIInterfaceOrientationLandscapeLeft</string><string>UIInterfaceOrientationLandscapeRight</string></array>\n<key>CFBundleIcons</key><dict>{others}<key>CFBundlePrimaryIcon</key><dict><key>CFBundleIconFiles</key><array><string>Icon60</string></array></dict></dict>\n<key>CFBundleIcons~ipad</key><dict>{others}<key>CFBundlePrimaryIcon</key><dict><key>CFBundleIconFiles</key><array><string>Icon60</string><string>Icon76</string><string>Icon83.5</string></array></dict></dict>\n"
    ));
    write(&app.join("Info.plist"), info.as_bytes())?;
    copy_all(&root().join(phone::WORDS), &app)?;
    phone::parts(&app, simulator)?;
    sign_ios(&app, simulator)?;
    Ok(app)
}

fn sign_ios(app: &Path, simulator: bool) -> Result {
    sign(app, (!simulator).then(|| rights("phone", &format!("{HEALTH}{}", phone::GROUP))).transpose()?)
}

fn ios_simulator() -> Result<PathBuf> {
    let app = ios_app(true)?;
    let name = format!("Paceborne-{}-ios-simulator-aarch64.zip", version());
    zip(app.parent().unwrap(), "Paceborne.app", &name)
}

/// Two files: many tools that sign an app for its owner cannot sign one for a watch inside of it.
fn ios_device() -> Result<Vec<PathBuf>> {
    let app = ios_app(false)?;
    let plain = ipa(&app, "ios")?;
    crate::run(Command::new("ditto").arg(watch::app(false)?).arg(app.join("Watch/PaceborneWatch.app")))?;
    sign_ios(&app, false)?;
    Ok(vec![plain, ipa(&app, "ios-with-watch")?])
}

fn ipa(app: &Path, name: &str) -> Result<PathBuf> {
    let folder = dist().join("ipa");
    fresh(&folder.join("Payload"))?;
    crate::run(Command::new("ditto").arg(app).arg(folder.join("Payload/Paceborne.app")))?;
    zip(&folder, "Payload", &format!("Paceborne-{}-{name}-aarch64-unsigned.ipa", version()))
}

fn zip(folder: &Path, inside: &str, name: &str) -> Result<PathBuf> {
    let out = dist().join(name);
    let _ = fs::remove_file(&out);
    crate::run(Command::new("zip").current_dir(folder).args(["-qry"]).arg(&out).arg(inside))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_end_of_a_program() {
        let mut elf = vec![0u8; 64];
        elf[..5].copy_from_slice(b"\x7fELF\x02");
        elf[0x28..0x30].copy_from_slice(&1000u64.to_le_bytes());
        elf[0x3A..0x3C].copy_from_slice(&64u16.to_le_bytes());
        elf[0x3C..0x3E].copy_from_slice(&30u16.to_le_bytes());
        assert_eq!(elf_end(&elf), Some(1000 + 64 * 30));
        assert_eq!(elf_end(b"MZ"), None);
    }

    #[test]
    fn the_description_of_the_app_is_whole() {
        let text = plist(ID, "");
        assert_eq!(text.matches("<key>").count(), text.matches("</key>").count());
        assert!(text.contains(ID) && text.trim_end().ends_with("</plist>"));
    }
}
