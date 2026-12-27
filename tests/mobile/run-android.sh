#!/usr/bin/env bash
set -euo pipefail
# Called only inside the emulator runner, which owns this disposable device.
device="emulator-${EMULATOR_PORT:-5554}"
mkdir -p test-results/mobile
trap 'adb -s "$device" logcat -d -t 3000 > test-results/mobile/native.log 2>&1 || true' EXIT
{
  command -v adb
  adb version
  adb server-status
  "$ANDROID_HOME/emulator/emulator" -version
} > test-results/mobile/host-adb-start.log 2>&1
# "Pixel Launcher isn't responding" covered the app in run 52099902972. Nothing here looks at the dialogs of the system;
# an app that crashes still fails its flow, and native.log keeps the reason.
adb -s "$device" shell settings put global hide_error_dialogs 1
adb -s "$device" install apps/client/android/app/build/outputs/apk/release/app-release.apk
python3 tools/create-watch-fixture.py .mlearn/m01-ci-fixtures
adb -s "$device" shell mkdir -p /sdcard/Download
adb -s "$device" push .mlearn/m01-ci-fixtures/watch-fixture.mp4 /sdcard/Download/m01-watch.mp4
adb -s "$device" push .mlearn/m01-ci-fixtures/watch-fixture.srt /sdcard/Download/m01-watch.srt
adb -s "$device" push .mlearn/m01-ci-fixtures/watch-japanese.mp4 /sdcard/Download/m01-japanese.mp4
adb -s "$device" push .mlearn/m01-ci-fixtures/watch-japanese.srt /sdcard/Download/m01-japanese.srt
# Runs 50629846052, 50642041841, 51275241029 and 51288174856 lost the ADB transport (adbd
# "write failed", host "read failed") 10-17 s into the flow while first-boot work starved the
# guest: launcher ANR, lowmemorykiller "low watermark" kills, a 7-10 s `input keyevent`.
# Broadcast idle alone passed in all of them. Each attempt starts once the boot broadcasts
# have drained and the guest answers a no-op key event in under a second three times in a
# row (0.2 s in runs that kept the transport, 7-10 s in those that lost it). /proc/pressure
# is unreadable to the shell user here (run 51297326227 sampled only empty values). Each
# wait is bounded and its samples are kept as evidence.
settle() {
  local log="test-results/mobile/settle$1.log" calm=0 deadline=$((SECONDS + 180)) out started ms
  timeout 120 adb -s "$device" wait-for-device
  timeout 300 adb -s "$device" shell am wait-for-broadcast-idle > "test-results/mobile/broadcast-idle$1.log" 2>&1 \
    || echo "broadcast idle wait failed: $?" >> "test-results/mobile/broadcast-idle$1.log"
  : > "$log"
  while (( SECONDS < deadline )); do
    started=$EPOCHREALTIME
    if out=$(timeout 20 adb -s "$device" shell input keyevent 0 2>&1); then
      ms=$(awk -v a="$started" -v b="$EPOCHREALTIME" 'BEGIN { printf "%d", (b - a) * 1000 }')
      echo "$(date +%T) input=${ms}ms" >> "$log"
      if (( ms < 1000 )); then
        (( ++calm >= 3 )) && { echo "SETTLED" >> "$log"; return 0; }
      else
        calm=0
      fi
    else
      echo "$(date +%T) sample failed: $out" >> "$log"
      calm=0
    fi
    sleep 2
  done
  echo "NOT SETTLED after 180 s; starting anyway" | tee -a "$log"
}
run_flow() {
  settle "$1"
  set +e
  maestro --device "$device" test --format junit --output "test-results/mobile/junit$1.xml" \
    --test-output-dir "test-results/mobile/attempt$1" --debug-output "test-results/mobile/attempt$1" \
    tests/mobile/watch.yaml 2>&1 | tee "test-results/mobile/run$1.log"
  local status=${PIPESTATUS[0]}
  set -e
  return "$status"
}
# The letter shapes come first and do not stop the flow after them. An Android app cannot name the fonts of its system,
# so the known ones are drawn by the browser of this machine: Android has the same design.
shapes() {
  mkdir -p test-results/letter-shapes
  node tests/shapes/browser.mjs references:noto test-results/letter-shapes/references.png &&
    maestro --device "$device" test -e FONTS=none \
      --test-output-dir test-results/letter-shapes --debug-output test-results/letter-shapes tests/mobile/letter-shapes.yaml &&
    mv test-results/letter-shapes/*/*/takeScreenshot/letter-shapes.png test-results/letter-shapes/android.png &&
    node tests/shapes/compare.mjs test-results/letter-shapes/android.png noto test-results/letter-shapes/references.png
}
settle 0
letters=0
(set +e; shapes; exit $?) 2>&1 | tee test-results/mobile/letter-shapes.log || letters=1
run_flow 1 && exit "$letters"
# Only a lost device transport earns one rerun, from cleared app data; any product or
# assertion failure stands. Both attempts' evidence stays in test-results/mobile.
grep -q 'DeviceServerDiedException' test-results/mobile/junit1.xml || exit 1
{ adb devices -l; adb -s "$device" wait-for-device; adb -s "$device" shell dumpsys window | grep -E 'mCurrentFocus|mFocusedApp'; } \
  > test-results/mobile/transport-loss.log 2>&1 || true
echo "RERUN: attempt 1 lost the device transport; see transport-loss.log" | tee -a test-results/mobile/run1.log
adb -s "$device" shell pm clear net.kikan.mlearn.v3dev
# Runs 51275241029 and 51288174856 restarted 15 s after the loss into the same starved guest
# and lost the transport again; run_flow settles the device before attempt 2 as well.
run_flow 2
exit "$letters"
