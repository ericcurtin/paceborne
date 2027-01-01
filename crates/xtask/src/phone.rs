// SPDX-License-Identifier: Apache-2.0
//! The parts of the iPhone app that only Swift can do: the recording on the lock screen and the
//! widgets. Older systems than theirs do not load them.

use crate::{copy_all, package, root, watch::tool, write, Result, ID};
use std::path::{Path, PathBuf};

const OLDEST: &str = "16.2";
/// The texts in other languages that the system shows.
pub const WORDS: &str = "apple/phone/words";
/// The app and its widgets share one file through it.
pub const GROUP: &str = "<key>com.apple.security.application-groups</key><array><string>group.io.github.ericcurtin.paceborne</string></array>";

pub fn parts(app: &Path, simulator: bool) -> Result {
    let library = app.join("Frameworks/PaceborneLive.framework");
    compile(
        simulator,
        "PaceborneLive",
        "Live.swift",
        &library.join("PaceborneLive"),
        &["-emit-library", "-Xlinker", "-install_name", "-Xlinker", "@rpath/PaceborneLive.framework/PaceborneLive"],
    )?;
    let info = package::plist_of(&format!("{ID}.live"), "PaceborneLive", "FMWK", &system(simulator));
    write(&library.join("Info.plist"), info.as_bytes())?;
    package::sign(&library, None)?;

    let widgets = app.join("PlugIns/PaceborneWidgets.appex");
    compile(
        simulator,
        "PaceborneWidgets",
        "Widgets.swift",
        &widgets.join("PaceborneWidgets"),
        &["-application-extension", "-Xlinker", "-e", "-Xlinker", "_NSExtensionMain"],
    )?;
    let extension = "<key>NSExtension</key><dict><key>NSExtensionPointIdentifier</key><string>com.apple.widgetkit-extension</string></dict>\n<key>NSSupportsLiveActivities</key><true/>\n";
    let entries = system(simulator) + extension;
    let info = package::plist_of(&format!("{ID}.widgets"), "PaceborneWidgets", "XPC!", &entries);
    write(&widgets.join("Info.plist"), info.as_bytes())?;
    copy_all(&root().join(WORDS), &widgets)?;
    package::sign(&widgets, (!simulator).then(|| package::rights("widgets", GROUP)).transpose()?)
}

fn system(simulator: bool) -> String {
    let platform = if simulator { "iPhoneSimulator" } else { "iPhoneOS" };
    format!(
        "<key>MinimumOSVersion</key><string>{OLDEST}</string>\n<key>CFBundleSupportedPlatforms</key><array><string>{platform}</string></array>\n<key>UIDeviceFamily</key><array><integer>1</integer><integer>2</integer></array>\n"
    )
}

fn compile(simulator: bool, module: &str, file: &str, out: &PathBuf, more: &[&str]) -> Result {
    let (sdk, end) = if simulator { ("iphonesimulator", "-simulator") } else { ("iphoneos", "") };
    let source = |name: &str| root().join("apple/phone").join(name);
    let folder = out.parent().ok_or("no folder for the library")?;
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut swift = tool(sdk);
    swift.args(["swiftc", "-parse-as-library", "-O", "-whole-module-optimization", "-swift-version", "5"]);
    swift.args(["-module-name", module, "-target", &format!("arm64-apple-ios{OLDEST}{end}")]).args(more);
    crate::run(swift.arg(source("Shared.swift")).arg(source(file)).arg("-o").arg(out))?;
    crate::run(tool(sdk).args(["strip", "-x"]).arg(out))
}
