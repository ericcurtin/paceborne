// SPDX-License-Identifier: Apache-2.0
//! The Android package. Cargo builds the library with the compiler of the NDK, then Gradle builds
//! the project in `android/` around it.

use crate::{
    assets, copy, copy_all, dist, fresh,
    icon::{self, Shape},
    images, make_dir, notices, root, run, target_dir, version, write, Result,
};
use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Android 9.
const MIN_SDK: u32 = 28;
const GRADLE: &str = "9.9.4";
const GRADLE_SHA256: &str = "b2e9488498a2495d12f499d55c9a16fc48b1961ef051d384e13276e333de9f9b";
const KEY: &str = "PACEBORNE_KEYSTORE";
const PASSWORD: &str = "PACEBORNE_KEYSTORE_PASSWORD";

fn given(name: &str) -> Option<OsString> {
    env::var_os(name).filter(|v| !v.is_empty())
}

pub fn sdk() -> Result<PathBuf> {
    let dir =
        given("ANDROID_HOME").or_else(|| given("ANDROID_SDK_ROOT")).ok_or("set ANDROID_HOME to the Android SDK")?;
    Ok(dir.into())
}

/// The entry of a folder with the highest version number.
fn newest(dir: &Path) -> Result<PathBuf> {
    let version = |path: &PathBuf| -> Vec<u32> {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        name.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
    };
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    entries.flatten().map(|e| e.path()).max_by_key(version).ok_or_else(|| format!("{} is empty", dir.display()))
}

/// Android installs an update only when this number is higher than before.
fn version_code(version: &str) -> Result<u32> {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let parts: Vec<u32> = core.split('.').filter_map(|n| n.parse().ok()).collect();
    match parts[..] {
        [major, minor, patch] if major < 200 && minor < 100 && patch < 100_000 => {
            Ok(major * 10_000_000 + minor * 100_000 + patch)
        }
        _ => Err(format!("version {version} does not fit an Android version code")),
    }
}

/// Builds the app as a library. The web view's Kotlin files are written to `kotlin`.
fn library(triple: &str, kotlin: &Path) -> Result<PathBuf> {
    let ndk = given("ANDROID_NDK_HOME").map_or_else(|| newest(&sdk()?.join("ndk")), |p| Ok(p.into()))?;
    let bin = newest(&ndk.join("toolchains/llvm/prebuilt"))?.join("bin");
    let clang = bin.join(format!("{triple}{MIN_SDK}-clang"));
    let (small, big) = (triple.replace('-', "_"), triple.replace('-', "_").to_uppercase());
    // The web view looks for `main` by its name, so the library has to show it. Pages of 16 KB are
    // what newer phones use.
    let flags = "-C link-arg=-landroid -C link-arg=-llog -C link-arg=-Wl,--export-dynamic -C link-arg=-Wl,-z,max-page-size=16384";
    notices::gather("paceborne-android", Some(triple))?;
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .current_dir(root())
        .args(["build", "--release", "--locked", "-p", "paceborne-android", "--target", triple])
        .env(format!("CARGO_TARGET_{big}_LINKER"), &clang)
        .env(format!("CC_{small}"), &clang)
        .env(format!("CXX_{small}"), bin.join(format!("{triple}{MIN_SDK}-clang++")))
        .env(format!("AR_{small}"), bin.join("llvm-ar"))
        .env(format!("CARGO_TARGET_{big}_RUSTFLAGS"), flags)
        .env("PACEBORNE_VERSION", version())
        .env("WRY_ANDROID_PACKAGE", "dev.dioxus.main")
        .env("WRY_ANDROID_LIBRARY", "paceborne")
        .env("WRY_ANDROID_KOTLIN_FILES_OUT_DIR", kotlin);
    run(&mut cargo)?;
    Ok(target_dir().join(triple).join("release/libpaceborne.so"))
}

/// The screen of the web view ends the app when Android destroys it, which also happens while the app is in use.
/// Here the page and the native side stay, and move to the next screen.
const KEPT: [(&str, &str, &str); 4] = [
    (
        "WryActivity.kt",
        "    open val handleBackNavigation",
        "    open val kept = false\n    open val handleBackNavigation",
    ),
    ("WryActivity.kt", "        create(this)\n", "        if (!kept) create(this)\n"),
    ("WryActivity.kt", "        destroy()\n        onActivityDestroy()\n", ""),
    ("RustWebView.kt", ": WebView(context)", ": WebView(android.content.MutableContextWrapper(context))"),
];

fn keep_page(kotlin: &Path) -> Result {
    for (name, old, new) in KEPT {
        let file = kotlin.join(name);
        let text = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        if text.matches(old).count() != 1 {
            return Err(format!("{name} of the web view has changed: {old:?} is not there once"));
        }
        write(&file, text.replace(old, new).as_bytes())?;
    }
    Ok(())
}

pub fn package(emulator: bool) -> Result<PathBuf> {
    let (triple, abi, name) = if emulator {
        ("x86_64-linux-android", "x86_64", "android-emulator-x86_64")
    } else {
        ("aarch64-linux-android", "arm64-v8a", "android-aarch64")
    };
    let version = version();
    // Kotlin files of the web view stay between builds, or cargo would build it again each time.
    let kotlin = target_dir().join("android-webview-kotlin");
    make_dir(&kotlin)?;
    let library = library(triple, &kotlin)?;

    let project = dist().join("android");
    fresh(&project)?;
    copy_all(&root().join("android"), &project)?;
    let (main, watch) = (project.join("app/src/main"), project.join("wear/src/main"));
    copy(&library, &main.join("jniLibs").join(abi).join("libpaceborne.so"))?;
    for file in fs::read_dir(&kotlin).map_err(|e| e.to_string())?.flatten().map(|e| e.path()) {
        let to = match file.extension().and_then(|e| e.to_str()) {
            Some("kt") => main.join("kotlin/dev/dioxus/main"),
            _ => project.join("app"),
        };
        copy(&file, &to.join(file.file_name().unwrap()))?;
    }
    keep_page(&main.join("kotlin/dev/dioxus/main"))?;
    for (density, size) in [("mdpi", 108), ("hdpi", 162), ("xhdpi", 216), ("xxhdpi", 324), ("xxxhdpi", 432)] {
        for app in [&main, &watch] {
            write(&app.join(format!("res/mipmap-{density}/art.png")), &images::png(size, Shape::Masked))?;
        }
    }
    // One size is enough for the symbols that few people choose: the system scales it.
    for look in icon::OTHERS {
        let image = images::png_of(324, Shape::Masked, &look);
        write(&main.join(format!("res/mipmap-xxhdpi/art_{}.png", look.name)), &image)?;
        let xml = fs::read_to_string(main.join("res/mipmap-anydpi-v26/icon.xml")).map_err(|e| e.to_string())?;
        let xml = xml.replace("@mipmap/art", &format!("@mipmap/art_{}", look.name));
        write(&main.join(format!("res/mipmap-anydpi-v26/icon_{}.xml", look.name)), xml.as_bytes())?;
    }
    for drawing in ["mipmap-anydpi-v26/icon.xml", "drawable/ic_track.xml", "drawable/ic_symbol.xml"] {
        copy(&main.join("res").join(drawing), &watch.join("res").join(drawing))?;
    }
    for pack in assets::fetch()? {
        copy(&pack, &main.join("assets").join(pack.file_name().unwrap()))?;
    }
    copy(&root().join("LICENSE"), &main.join("assets/LICENSE.txt"))?;

    let sdk = sdk()?;
    write(&project.join("local.properties"), format!("sdk.dir={}\n", sdk.display()).as_bytes())?;
    let mut gradle = Command::new(gradle()?);
    gradle.current_dir(&project).args(["--no-daemon", "--console=plain", "-q", "assembleRelease"]).args([
        format!("-PversionName={version}"),
        format!("-PversionCode={}", version_code(&version)?),
        format!("-PminSdk={MIN_SDK}"),
    ]);
    // Google builds this tool for x86_64 only; Debian has one for arm64.
    if let Some(aapt2) = given("PACEBORNE_AAPT2") {
        gradle.arg(format!("-Pandroid.aapt2FromMavenOverride={}", aapt2.to_string_lossy()));
    }
    run(&mut gradle)?;
    let apk = dist().join(format!("paceborne-{version}-{name}.apk"));
    sign(&sdk, &project.join("app/build/outputs/apk/release/app-release-unsigned.apk"), &apk)?;
    // The same for all watches, for it has no machine code.
    let for_watch = dist().join(format!("paceborne-{version}-wear-os.apk"));
    sign(&sdk, &project.join("wear/build/outputs/apk/release/wear-release-unsigned.apk"), &for_watch)?;
    Ok(apk)
}

fn gradle() -> Result<PathBuf> {
    let dir = target_dir().join("gradle");
    let program = dir.join(format!("gradle-{GRADLE}/bin/gradle"));
    if !program.is_file() {
        let zip = dir.join("gradle.zip");
        let url = format!("https://services.gradle.org/distributions/gradle-{GRADLE}-bin.zip");
        assets::download(&url, &zip, GRADLE_SHA256)?;
        run(Command::new("unzip").args(["-q", "-o"]).arg(&zip).arg("-d").arg(&dir))?;
    }
    Ok(program)
}

/// Signs with the release key when one is given. Android accepts an update only from the same key.
fn sign(sdk: &Path, from: &Path, to: &Path) -> Result {
    let jar = newest(&sdk.join("build-tools"))?.join("lib/apksigner.jar");
    let tool = || {
        let mut java = Command::new("java");
        java.arg("-jar").arg(&jar);
        java
    };
    let mut signer = tool();
    signer.args(["sign", "--v4-signing-enabled", "false", "--ks"]);
    if let (Some(key), Some(_)) = (given(KEY), given(PASSWORD)) {
        signer.arg(key).args(["--ks-pass", &format!("env:{PASSWORD}")]);
    } else {
        eprintln!("warning: {KEY} and {PASSWORD} are not set, so this package gets a throwaway key.");
        eprintln!("warning: it cannot update an installed release, nor be updated by one.");
        signer.arg(debug_key()?).args(["--ks-pass", "pass:android"]);
    }
    run(signer.arg("--out").arg(to).arg(from))?;
    run(tool().args(["verify", "--print-certs"]).arg(to))
}

fn debug_key() -> Result<PathBuf> {
    let key = target_dir().join("debug.keystore");
    if !key.is_file() {
        run(Command::new("keytool").args(["-genkeypair", "-keystore"]).arg(&key).args([
            "-storepass",
            "android",
            "-alias",
            "debug",
            "-keyalg",
            "RSA",
            "-keysize",
            "2048",
            "-validity",
            "10000",
            "-dname",
            "CN=Android Debug,O=Android,C=US",
        ]))?;
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::version_code;

    #[test]
    fn version_codes_grow() {
        let codes = ["0.1.0", "0.1.27", "0.1.1027", "0.1.99999", "0.2.0", "0.10.0", "1.0.0", "1.0.1"]
            .map(|v| version_code(v).unwrap());
        assert!(codes.windows(2).all(|w| w[0] < w[1]), "{codes:?}");
        assert!(version_code("1.2").is_err() && version_code("0.1.100000").is_err());
    }
}
