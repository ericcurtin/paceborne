#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Shows the watch app, its tile and its value on the watch face in an emulator, next to a made-up phone.
set -eu
out=dist/wear
id=io.github.ericcurtin.paceborne.watch
here=$(dirname "$0")
mkdir -p "$out"
sh() { adb shell "$@"; }
shot() { adb exec-out screencap -p > "$out/$1.png"; }
names() {
    sh uiautomator dump /sdcard/names.xml > /dev/null 2>&1 || true
    sh cat /sdcard/names.xml | tr '>' '\n' | sed -nE 's/.* text="([^"]*)".* content-desc="([^"]*)".* bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1|\2|\3|\4|\5|\6/p'
}
# press NAME...: touches the first thing that is called like this.
press() {
    local all name text label a b c d
    all=$(names)
    for name in "$@"; do
        while IFS='|' read -r text label a b c d; do
            if [ "$text" = "$name" ] || [ "$label" = "$name" ]; then
                sh input tap $(((a + c) / 2)) $(((b + d) / 2))
                echo "touched $name"
                return 0
            fi
        done <<< "$all"
    done
    echo "not found: $*"
    echo "$all" | grep -v '^||' || true
}
surface() { sh am broadcast -a com.google.android.wearable.app.DEBUG_SURFACE --es operation "$@" | grep result; }
tile() { sh am broadcast -a com.google.android.wearable.app.DEBUG_SYSUI --es operation show-tile --ei index 0 | grep result || true; }

pip install grpcio protobuf > /dev/null
sh svc power stayon true
sh settings put global stay_on_while_plugged_in 15
adb install -r -g "$1"
sleep 20
shot face0
surface add-tile --ecn component "$id/.RunTile" || true
sleep 5
tile
sleep 8
shot tile-empty
sh am start -n "$id/.MainActivity"
sleep 10
shot ready0
python3 "$here/wear-phone.py" 260 > "$out/phone.txt" 2>&1 &
for _ in $(seq 40); do
    if sh dumpsys activity activities | grep -qi 'topResumed.*pair'; then
        sleep 2
        shot pair
        press Pair OK Accept Confirm
        grep -q paired "$out/phone.txt" || sh input tap 301 364
        break
    fi
    sleep 1
done
sleep 5
cat "$out/phone.txt"
sh am start -n "$id/.MainActivity"
sleep 5
shot ready
press Start
sleep 12
shot running
tile
sleep 8
shot tile-running
sh input keyevent KEYCODE_HOME
sleep 3
sh dumpsys wallpaper > "$out/wallpaper.txt" 2>&1 || true
# Not every watch face has a free place for a value, so this tries one after the other.
faces=$(sh cmd package query-services --components -a android.service.wallpaper.WallpaperService | tr -d '\r' | grep / || true)
echo "$faces"
for face in $faces; do
    surface set-watchface --ecn component "$face" || continue
    sleep 4
    for slot in 0 1 2 3 4 5; do
        if surface set-complication --ecn component "$id/.FaceValue" --ecn watchface "$face" --ei slot "$slot" --ei type 3 | tee -a "$out/faces.txt" | grep -q 'result=1,'; then
            echo "$face takes it at $slot"
            break 2
        fi
    done
done
sleep 8
shot face
names
sh input swipe 227 227 227 227 1500
sleep 5
shot face-edit
names
sh input keyevent KEYCODE_HOME
sleep 2
sh am start -n "$id/.MainActivity"
sleep 5
press Pause
sleep 4
shot paused
press Finish
sleep 4
press Finish Yes
sleep 5
shot finished
tile
sleep 8
shot tile-last
cat "$out/phone.txt"
