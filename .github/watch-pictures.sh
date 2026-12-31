#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Shows made-up states of the app for an Apple Watch in a simulator and takes a picture of each.
set -eu
out=dist/watch
app=$out/watchsimulator/PaceborneWatch.app
id=io.github.ericcurtin.paceborne.watchkitapp
codesign -d --entitlements - "$out/watchos/PaceborneWatch.app"
lipo -info "$out/watchos/PaceborneWatch.app/paceborne"
du -sh "$out/watchos/PaceborneWatch.app"
watch=$(xcrun simctl list devices available | grep -E 'Apple Watch' | tail -1 | grep -oE '[0-9A-F-]{36}')
xcrun simctl boot "$watch"
xcrun simctl bootstatus "$watch" -b
xcrun simctl install "$watch" "$app"
shot() {
    SIMCTL_CHILD_PACEBORNE_SAMPLE=$2 xcrun simctl launch --terminate-running-process "$watch" "$id"
    sleep "${3:-8}"
    xcrun simctl io "$watch" screenshot "$out/$1.png"
}
# The first start takes longer.
shot ready 'ready|0|Outdoor run' 40
shot ready 'ready|0|Outdoor run'
shot running 'running|1712|Intervals · 3 of 8|@off|>1:20 left|5.21 km|5:28 /km'
shot long 'running|7512|Long run|@on|>Slower|21.36 km|5:52 /km'
shot paused 'paused|903|Outdoor run|2.75 km|5:28 /km'
shot finished 'finished|1802|Outdoor run|5.21 km|5:46 /km'
shot closed ''
