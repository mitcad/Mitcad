#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/PointCloudView.cpp app/view/PointCloudDisplay.hpp app/OcctViewer.hpp
# check-all sources: app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/point-cloud-point-sizes.mitcad-ui tools/ui-scripts/point-cloud-display.json tools/cli
# A point cloud's point sizes in the framebuffer on macOS (mitcad#3761, the
# 1 and 0.5 pixel comparison of mitcad#3533), through the test driver: the
# shared steps tools/ui-scripts/point-cloud-point-sizes.mitcad-ui (also run
# by tools/ui-point-cloud-point-sizes-test.sh and
# tools/ui-windows-point-cloud-point-sizes-test.ps1) on the design mitcad-cli
# makes of tools/ui-scripts/point-cloud-display.json, at the screen's own
# device pixel ratio and again with QT_SCALE_FACTOR=2 (ratio 2 on a screen
# of ratio 1, 4 on a Retina one). At one camera the renderer is given 1,
# 0.5 and 2 framebuffer pixels; the log has the value given with the GL
# context's point size range, the device and logical pixels three lone
# points light, and how the 0.5 and the 2 frames differ from the 1 frame.
# A 1-pixel point must light at least one device pixel in both runs (Point
# Cloud Display's floor); the 0.5 results are a record, printed at the
# end. The view's frames stay in <output>/files-own and <output>/files-2
# (point-sizes-*.png).
# Usage: tools/ui-macos-point-cloud-point-sizes-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-point-cloud-point-sizes}"
UI_TIMEOUT=300
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
for run in own 2; do
  files=$UI_OUT/files-$run
  mkdir -p "$files"
  "$cli" run "$here/ui-scripts/point-cloud-display.json" --save "$files/point-cloud-display.mitcad" > "$UI_OUT/setup-$run.log" 2>&1 || {
    cat "$UI_OUT/setup-$run.log" >&2
    exit 1
  }
  echo "=== The screen's ratio$([ "$run" = own ] || echo ' times 2')"
  if [ "$run" = own ]; then
    MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
      MITCAD_TEST_INPUT=$here/ui-scripts/point-cloud-point-sizes.mitcad-ui \
      ui_run_app "point-cloud-point-sizes-$run" --ui=qt --no-recovery --no-mcp --no-native-dialogs \
      --open "$files/point-cloud-display.mitcad"
  else
    QT_SCALE_FACTOR=2 MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
      MITCAD_TEST_INPUT=$here/ui-scripts/point-cloud-point-sizes.mitcad-ui \
      ui_run_app "point-cloud-point-sizes-$run" --ui=qt --no-recovery --no-mcp --no-native-dialogs \
      --open "$files/point-cloud-display.mitcad"
  fi
  ui_expect_log '^Point cloud marker size: Scan 1 \(framebuffer pixels, set by the test\)' \
    'the renderer given 1 framebuffer pixel'
  ui_expect_log '^Point cloud marker size: Scan 0\.5 \(framebuffer pixels, set by the test\)' \
    'the renderer given 0.5 framebuffer pixel'
  ui_expect_log '^TestDriver: done' "the point sizes recorded ($run)"
  ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
  # The first footprint is the 1-pixel point's (the input script's order).
  first=$(grep -m1 -E '^TestDriver: view point footprint at 0,-20,0: ' "$UI_LOG_FILE")
  if [[ $first =~ :\ ([0-9]+)\ device\ pixels\ lit\ \(([0-9.e+-]+)\ logical\ pixels\ at\ ratio\ ([0-9.]+)\) ]] &&
    [ "${BASH_REMATCH[1]}" -gt 0 ]; then
    ui_pass "a 1-pixel point lights ${BASH_REMATCH[1]} device pixel(s) (${BASH_REMATCH[2]} logical) at ratio ${BASH_REMATCH[3]}"
  else
    ui_fail "a 1-pixel point lights no device pixel ($run): '$first'"
  fi
  for size in none 1 0.5 2; do
    [ -s "$files/point-sizes-$size.png" ] || ui_fail "no frame of the view at $size ($run)"
  done
  # The record: the renderer's value, the GL context, the footprints and
  # the frames' differences, in the steps' order (1, 0.5, 2).
  echo "--- $run, in $files"
  grep -E '^(TestDriver: (viewport logical|view point footprint|view image difference)|Point cloud marker size: Scan [0-9.]+ )' \
    "$UI_LOG_FILE" | sed 's/^TestDriver: /     /'
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: point sizes recorded on macOS; a 1-pixel point lights a device pixel'
