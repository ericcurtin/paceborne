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
# start FILE ARGUMENTS: opens the app and keeps what it says. simctl wants its own options before the phone.
start() {
    said=$PWD/$out/$1.txt
    shift
    xcrun simctl launch --stderr="$said" "$phone" "$id" "$@"
}
shot() { sim io screenshot "$out/$1.png"; }
press() { osascript .github/press.applescript "$@" | tee -a "$out/pressed.txt"; }

xcrun --sdk iphonesimulator swiftc -parse-as-library -swift-version 5 -target arm64-apple-ios16.2-simulator \
    apple/seed/Seed.swift -o "$seed/Seed" \
    -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __entitlements -Xlinker dist/rights-simulator.plist \
    -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __ents_der -Xlinker dist/rights-simulator.der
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

defaults write com.apple.iphonesimulator ShowChrome -bool false
sim boot
sim bootstatus -b
open -a Simulator
sleep 20
sim install "$seed"
sim install "$app"
xcrun simctl launch --console-pty "$phone" "$id.seed" > "$out/seed.txt" 2>&1 &
sleep 20
shot seed1
press > /dev/null
allow() {
    press "Turn On All" "Turn All Categories On" "Turn All On" || true
    sleep 3
    press "Allow" || true
    sleep 8
}
allow
shot seed2
sleep 10
cat "$out/seed.txt"
start said-health
sleep 30
shot app1
press "Skip" || true
sleep 4
press > /dev/null
shot app2
sim terminate "$id"
start said-health --screen connect
sleep 15
shot connect1
press "Choose what Paceborne may read" || true
sleep 10
shot connect2
press > /dev/null
allow
sleep 15
shot connect3
press "Write my recordings to Health" || true
sleep 10
shot write1
press > /dev/null
allow
shot write2
for page in health today daily:steps activity:newest; do
    sim terminate "$id"
    sim launch "$id" --screen "$page"
    sleep 15
    shot "page-$(echo $page | tr : -)"
    press > /dev/null
done
data=$(sim get_app_container "$id" data)
find "$data" -name paceborne.db | while read -r file; do
    sqlite3 "$file" "select kind, count(*), sum(value) from reading group by kind; select count(*) from sleep; select sport, count(*) from activity group by sport;" || true
done | tee "$out/stored.txt"
