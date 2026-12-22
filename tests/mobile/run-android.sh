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
adb -s "$device" install apps/client/android/app/build/outputs/apk/release/app-release.apk
python3 tools/create-watch-fixture.py .mlearn/m01-ci-fixtures
adb -s "$device" shell mkdir -p /sdcard/Download
adb -s "$device" push .mlearn/m01-ci-fixtures/watch-fixture.mp4 /sdcard/Download/m01-watch.mp4
adb -s "$device" push .mlearn/m01-ci-fixtures/watch-fixture.srt /sdcard/Download/m01-watch.srt
adb -s "$device" push .mlearn/m01-ci-fixtures/watch-japanese.mp4 /sdcard/Download/m01-japanese.mp4
adb -s "$device" push .mlearn/m01-ci-fixtures/watch-japanese.srt /sdcard/Download/m01-japanese.srt
# Runs 50629846052 and 50642041841 lost the ADB transport (adbd "connection terminated",
# host "device offline") seconds after launch while first-boot work (artd, lmkd reinit,
# launcher ANR) was still running. Start once the boot broadcasts have drained.
timeout 300 adb -s "$device" shell am wait-for-broadcast-idle \
  > test-results/mobile/broadcast-idle.log 2>&1 || echo "broadcast idle wait failed: $?" >> test-results/mobile/broadcast-idle.log
run_flow() {
  set +e
  maestro --device "$device" test --format junit --output "test-results/mobile/junit$1.xml" \
    --test-output-dir "test-results/mobile/attempt$1" --debug-output "test-results/mobile/attempt$1" \
    tests/mobile/watch.yaml 2>&1 | tee "test-results/mobile/run$1.log"
  local status=${PIPESTATUS[0]}
  set -e
  return "$status"
}
run_flow 1 && exit 0
# Only a lost device transport earns one rerun, from cleared app data; any product or
# assertion failure stands. Both attempts' evidence stays in test-results/mobile.
grep -q 'DeviceServerDiedException' test-results/mobile/junit1.xml || exit 1
{ adb devices -l; adb -s "$device" wait-for-device; adb -s "$device" shell dumpsys window | grep -E 'mCurrentFocus|mFocusedApp'; } \
  > test-results/mobile/transport-loss.log 2>&1 || true
echo "RERUN: attempt 1 lost the device transport; see transport-loss.log" | tee -a test-results/mobile/run1.log
adb -s "$device" shell pm clear net.kikan.mlearn.v3dev
run_flow 2
