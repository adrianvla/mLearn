#!/usr/bin/env bash
set -euo pipefail
device="$1"
export PATH="$PWD/tests/mobile/ios-driver:$PATH"
mkdir -p test-results/letter-shapes
{
  maestro --device "$device" test --config tests/mobile/config.yaml -e FONTS=apple -e PICTURE=test-results/letter-shapes/ios \
    --debug-output test-results/letter-shapes tests/mobile/letter-shapes.yaml
  node tests/shapes/compare.mjs test-results/letter-shapes/ios.png apple
} 2>&1 | tee test-results/letter-shapes/ios.log
