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
sim launch "$id" --sample
sleep 30
sim terminate "$id"
sim launch "$id" --sample --tour
sleep 45
shot run
# Another app in front: the clock goes on around the camera.
sim launch com.apple.Preferences
sleep 6
shot island
osascript -e 'tell application "Simulator" to activate' \
    -e 'tell application "System Events" to keystroke "l" using command down' || true
sleep 6
shot lock
sim io screenshot --mask=black "$out/lock-mask.png"
sim openurl paceborne://open/daily:water || true
sleep 8
shot link
xcrun simctl spawn "$phone" log show --last 4m --style compact \
    --predicate 'process == "PaceborneWidgets" or eventMessage contains "paceborne"' > "$out/log.txt" || true
state=$HOME/Library/Developer/CoreSimulator/Devices/$phone/data/Library/SpringBoard/IconState.plist
sim shutdown
plutil -convert xml1 -o "$out/state-before.xml" "$state" || true
python3 .github/phone-widgets.py "$state" "$id"
plutil -convert xml1 -o "$out/state-after.xml" "$state" || true
sim boot
sim bootstatus -b
sleep 40
shot widgets
