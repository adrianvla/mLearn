#!/usr/bin/env bash
set -euo pipefail
device="$1"
export PATH="$PWD/tests/mobile/ios-driver:$PATH"
export MAESTRO_DRIVER_STARTUP_TIMEOUT=300000
mkdir -p test-results/letter-shapes
{
  maestro --device "$device" test --config tests/mobile/config.yaml -e FONTS=ios \
    --test-output-dir test-results/letter-shapes --debug-output test-results/letter-shapes tests/mobile/letter-shapes.yaml
  # Maestro keeps a picture in a folder of the run and the flow.
  mv test-results/letter-shapes/*/*/takeScreenshot/letter-shapes.png test-results/letter-shapes/ios.png
  node tests/shapes/compare.mjs test-results/letter-shapes/ios.png ios
} 2>&1 | tee test-results/letter-shapes/ios.log
