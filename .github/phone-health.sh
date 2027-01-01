#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Reads from and writes to Health in a simulator: a small app writes made-up samples first.
set -eu
out=dist/phone
app=dist/aarch64-apple-ios-sim/Paceborne.app
id=io.github.ericcurtin.paceborne
seed=dist/Seed.app
mkdir -p "$out" "$seed"
phone=$(xcrun simctl list devices available | grep -E 'iPhone [0-9]+ Pro \(' | tail -1 | grep -oE '[0-9A-F-]{36}')
sim() {
    call=$1
    shift
    xcrun simctl "$call" "$phone" "$@"
}
# In a simulator the program itself says what it may do.
sed "s/$id</$id.seed</" dist/rights-simulator.plist > dist/rights-seed.plist
derq query -f xml -i dist/rights-seed.plist -o dist/rights-seed.der --raw
xcrun --sdk iphonesimulator swiftc -parse-as-library -swift-version 5 -target arm64-apple-ios16.2-simulator \
    apple/seed/Seed.swift -o "$seed/Seed" \
    -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __entitlements -Xlinker dist/rights-seed.plist \
    -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __ents_der -Xlinker dist/rights-seed.der
cat > "$seed/Info.plist" <<XML
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$id.seed</string>
<key>CFBundleExecutable</key><string>Seed</string>
<key>CFBundleName</key><string>Seed</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>1</string>
<key>MinimumOSVersion</key><string>16.2</string>
<key>CFBundleSupportedPlatforms</key><array><string>iPhoneSimulator</string></array>
<key>UIDeviceFamily</key><array><integer>1</integer></array>
<key>UILaunchScreen</key><dict/>
<key>NSHealthUpdateUsageDescription</key><string>To write made-up samples for a test of Paceborne.</string>
<key>NSHealthShareUsageDescription</key><string>To write made-up samples for a test of Paceborne.</string>
</dict></plist>
XML
codesign --force --sign - "$seed"

sim boot
sim bootstatus -b
sim install "$seed"
sim install "$app"
sim privacy grant location "$id"
sim privacy grant motion "$id" || true
sim location start --speed=3 51.5000,-0.1200 51.5200,-0.1200
TEST_RUNNER_OUT=$PWD/$out xcodebuild test -project apple/seed/Press.xcodeproj -scheme Press \
    -destination "id=$phone" -derivedDataPath dist/press > "$out/test.txt" 2>&1 || tail -40 "$out/test.txt"
cat "$(sim get_app_container "$id.seed" data)/Documents/said.txt" | tee "$out/seed.txt" || true
data=$(sim get_app_container "$id" data)
find "$data" -name paceborne.db | while read -r file; do
    sqlite3 "$file" "select kind, count(*), sum(value) from reading group by kind; select count(*) from sleep; select sport, count(*) from activity group by sport;" || true
done | tee "$out/stored.txt"
