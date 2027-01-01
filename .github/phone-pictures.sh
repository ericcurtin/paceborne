#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Shows what the iPhone app puts outside of itself, in a simulator, and takes a picture of each:
# the recording on the lock screen and the widgets.
set -eu
out=dist/phone
app=dist/aarch64-apple-ios-sim/Paceborne.app
id=io.github.ericcurtin.paceborne
mkdir -p "$out"
for part in "$app" "$app"/Frameworks/* "$app"/PlugIns/*; do
    codesign --verify --strict "$part"
    du -sh "$part"
done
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
sim boot
sim bootstatus -b
open -a Simulator
sim status_bar override --time 9:41 --batteryState charged --batteryLevel 100
# In a simulator the widgets read this file.
cat > /tmp/paceborne-glance.json <<JSON
{"day":"$(date +%F)","steps":"6,420","steps_part":80,"sleep":"7:25 h","readiness":"78","water":"1.2 l",
"week":"96 of 150 min","week_part":64,"session":{"title":"Easy run","text":"Today, 40 min","open":"start"},
"sport":"Run","locked":false}
JSON
sim install "$app"
sim privacy grant location "$id"
sim privacy grant motion "$id" || true
sim launch "$id" --sample
sleep 30
sim terminate "$id"
start said-tour --sample --tour
sleep 45
shot run
# Another app in front: the clock goes on around the camera.
sim launch com.apple.Preferences
for time in 1 2 3; do
    sleep 12
    shot "island$time"
done
# Links start and steer a recording. The simulator would ask about each link first.
xcrun simctl spawn "$phone" defaults write com.apple.launchservices.schemeapproval \
    "com.apple.CoreSimulator.CoreSimulatorBridge-->paceborne" -string "$id" || true
sim terminate "$id" || true
start said --sample
sleep 15
sim openurl paceborne://open/daily:water || true
sleep 8
shot link1
sleep 8
shot link1-later
sim openurl 'paceborne://start?sport=running' || true
sleep 20
shot link2
sim openurl paceborne://pause || true
sleep 6
shot link3
sim openurl paceborne://resume || true
sleep 4
# The key is slow to arrive. A second press lights the locked screen up again.
osascript -e 'tell application "Simulator" to activate' \
    -e 'tell application "System Events" to keystroke "l" using command down' || true
sleep 15
shot lock1
osascript -e 'tell application "System Events" to keystroke "l" using command down' || true
for time in 2 3 4 5; do
    sleep 8
    shot "lock$time"
done
xcrun simctl spawn "$phone" log show --last 4m --style compact \
    --predicate 'process == "PaceborneWidgets" or process == "liveactivitiesd" or eventMessage contains "paceborne"' > "$out/log.txt" || true
state=$HOME/Library/Developer/CoreSimulator/Devices/$phone/data/Library/SpringBoard/IconState.plist
sim shutdown
plutil -convert xml1 -o "$out/state-before.xml" "$state" || true
python3 .github/phone-widgets.py "$state" "$id"
plutil -convert xml1 -o "$out/state-after.xml" "$state" || true
sim boot
sim bootstatus -b
for time in 1 2 3 4; do
    sleep 45
    shot "widgets$time"
done
xcrun simctl spawn "$phone" log show --last 4m --style compact \
    --predicate 'process == "PaceborneWidgets" or process == "liveactivitiesd" or eventMessage contains "paceborne"' > "$out/log-widgets.txt" || true
