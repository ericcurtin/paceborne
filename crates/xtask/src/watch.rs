// SPDX-License-Identifier: Apache-2.0
//! The app for an Apple Watch. It lies inside the one for the iPhone.

use crate::{copy, dist, fresh, icon::Shape, images, output, package, root, write, Result, ID};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

const OLDEST: &str = "9.0";

fn tool(name: &str) -> Command {
    let mut tool = Command::new("xcrun");
    // It is not for a phone.
    tool.env_remove("IPHONEOS_DEPLOYMENT_TARGET").args(["--sdk", name]);
    tool
}

/// Builds and signs the app. The rights in the signature are what a developer has to ask for.
pub fn app(simulator: bool) -> Result<PathBuf> {
    let (sdk, platform, triple) = if simulator {
        ("watchsimulator", "WatchSimulator", format!("arm64-apple-watchos{OLDEST}-simulator"))
    } else {
        ("watchos", "WatchOS", format!("arm64_32-apple-watchos{OLDEST}"))
    };
    let dir = dist().join("watch").join(sdk);
    let app = dir.join("PaceborneWatch.app");
    fresh(&app)?;
    let source = |name: &str| root().join("apple/watch").join(name);
    let mut swift = tool(sdk);
    swift.args(["swiftc", "-parse-as-library", "-O", "-whole-module-optimization", "-swift-version", "5"]);
    swift.args(["-module-name", "PaceborneWatch", "-target", &triple]);
    swift.args(["Heart.swift", "Now.swift", "Phone.swift", "Watch.swift"].map(source));
    crate::run(swift.arg("-o").arg(app.join("paceborne")))?;
    crate::run(tool(sdk).args(["strip", "-x"]).arg(app.join("paceborne")))?;
    icon(&app, &dir, sdk)?;
    copy(&root().join("LICENSE"), &app.join("LICENSE"))?;
    copy(&root().join("NOTICE"), &app.join("NOTICE"))?;
    let info = package::plist(
        &format!("{ID}.watchkitapp"),
        &format!(
            "<key>WKApplication</key><true/>\n<key>WKCompanionAppBundleIdentifier</key><string>{ID}</string>\n<key>WKBackgroundModes</key><array><string>workout-processing</string></array>\n<key>NSHealthShareUsageDescription</key><string>To send your heart rate to Paceborne on your iPhone while you record.</string>\n<key>NSHealthUpdateUsageDescription</key><string>The watch measures all the time only during a workout. It is thrown away at the end, because your iPhone keeps the recording.</string>\n<key>MinimumOSVersion</key><string>{OLDEST}</string>\n<key>CFBundleSupportedPlatforms</key><array><string>{platform}</string></array>\n<key>UIDeviceFamily</key><array><integer>4</integer></array>\n<key>CFBundleIcons</key><dict><key>CFBundlePrimaryIcon</key><dict><key>CFBundleIconName</key><string>AppIcon</string></dict></dict>\n<key>CFBundleIconName</key><string>AppIcon</string>\n"
        ),
    );
    write(&app.join("Info.plist"), info.as_bytes())?;
    let mut sign = Command::new("codesign");
    sign.args(["--force", "--sign", "-"]);
    if !simulator {
        sign.arg("--entitlements").arg(package::rights()?);
    }
    crate::run(sign.arg(&app))?;
    Ok(app)
}

/// Watches take their icon from a compiled catalogue only.
fn icon(app: &Path, dir: &Path, sdk: &str) -> Result {
    let catalogue = dir.join("Assets.xcassets");
    let set = catalogue.join("AppIcon.appiconset");
    fresh(&catalogue)?;
    write(&set.join("icon.png"), &images::png(1024, Shape::Full))?;
    write(
        &set.join("Contents.json"),
        br#"{"images":[{"filename":"icon.png","idiom":"universal","platform":"watchos","size":"1024x1024"}],"info":{"author":"xcode","version":1}}"#,
    )?;
    write(&catalogue.join("Contents.json"), br#"{"info":{"author":"xcode","version":1}}"#)?;
    let mut compile = tool(sdk);
    compile.args(["actool", "--platform", sdk, "--minimum-deployment-target", OLDEST, "--app-icon", "AppIcon"]);
    compile.arg("--output-partial-info-plist").arg(dir.join("icon.plist")).arg("--compile").arg(app).arg(&catalogue);
    // It ends well even when it has made nothing, and tells why in its answer.
    let told = output(&mut compile)?;
    if app.join("Assets.car").exists() {
        Ok(())
    } else {
        Err(format!("no icon for the watch: {told}"))
    }
}
