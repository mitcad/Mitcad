#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/PointCloudView.cpp app/view/PointCloudDisplay.hpp app/OcctViewer.hpp
# check-all sources: app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/point-cloud-point-sizes.mitcad-ui tools/ui-scripts/point-cloud-display.json tools/cli
# A point cloud's point sizes in the framebuffer (mitcad#3761, the 1 and
# 0.5 pixel comparison of mitcad#3533), at device pixel ratio 1 and 2
# (UI_SCALE, QT_SCALE_FACTOR): the shared steps
# tools/ui-scripts/point-cloud-point-sizes.mitcad-ui (also run by
# tools/ui-windows-point-cloud-point-sizes-test.ps1 and
# tools/ui-macos-point-cloud-point-sizes-test.sh) on the design mitcad-cli
# makes of tools/ui-scripts/point-cloud-display.json. At one camera the
# renderer is given 1, 0.5 and 2 framebuffer pixels; each run logs the
# value given with the GL context's point size range, the device and
# logical pixels three lone points light, and how the 0.5 and the 2
# frames differ from the 1 frame. A 1-pixel point must light at least one
# device pixel at both ratios (Point Cloud Display's floor); the 0.5
# results are a record, printed at the end. The view's frames stay in
# <dir>/ratio-1 and <dir>/ratio-2 (point-sizes-*.png, see the input
# script) with each run's log as sizes.log.
#
# Runs headless on Xvfb (see ui-test-lib.sh); tools/ui-point-cloud-display-look.sh
# runs it too, for the pictures.
# Usage: tools/ui-point-cloud-point-sizes-test.sh [dir]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
if [ -z "${UI_SCALE:-}" ]; then
  UI_SCALE=1 bash "$0" "$@" || exit 1
  UI_SCALE=2 bash "$0" "$@"
  exit
fi
. "$here/ui-test-lib.sh"
out=${1:-$root/build/ui-point-cloud-point-sizes}
work=$out/ratio-$UI_SCALE
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
work=$(cd "$work" && pwd)
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
file=$work/point-cloud-display.mitcad
"$cli" run "$here/ui-scripts/point-cloud-display.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the block, the component and the scan"; exit 1; }
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/point-cloud-point-sizes.mitcad-ui
echo "=== Device pixel ratio $UI_SCALE"
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "point sizes driver timed out (ratio $UI_SCALE)"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
cp -f "$UI_LOG" "$work/sizes.log"
ui_expect_log 'Point cloud marker size: Scan 1 (framebuffer pixels, set by the test)' \
  'the renderer given 1 framebuffer pixel'
ui_expect_log 'Point cloud marker size: Scan 0.5 (framebuffer pixels, set by the test)' \
  'the renderer given 0.5 framebuffer pixel'
# The first footprint is the 1-pixel point's (the input script's order).
first=$(grep -m1 -E '^TestDriver: view point footprint at 0,-20,0: ' "$work/sizes.log")
if [[ $first =~ :\ ([0-9]+)\ device\ pixels\ lit\ \(([0-9.e+-]+)\ logical\ pixels\ at\ ratio\ ([0-9.]+)\) ]] &&
  [ "${BASH_REMATCH[1]}" -gt 0 ] && [ "${BASH_REMATCH[3]}" = "$UI_SCALE" ]; then
  echo "ok   a 1-pixel point lights ${BASH_REMATCH[1]} device pixel(s) (${BASH_REMATCH[2]} logical) at ratio $UI_SCALE"
else
  ui_fail "a 1-pixel point lights no device pixel at ratio $UI_SCALE: '$first'"
fi
ui_expect_log 'TestDriver: done' "the point sizes recorded (ratio $UI_SCALE)"
for size in none 1 0.5 2; do
  [ -s "$work/point-sizes-$size.png" ] || ui_fail "no frame of the view at $size"
done
# The record: the renderer's value, the GL context, the footprints and the
# frames' differences, in the steps' order (1, 0.5, 2).
echo "--- Ratio $UI_SCALE, in $work"
grep -E '^(TestDriver: (viewport logical|view point footprint|view image difference)|Point cloud marker size: Scan [0-9.]+ )' \
  "$work/sizes.log" | sed 's/^TestDriver: /     /'
ui_finish "point sizes recorded at device pixel ratio $UI_SCALE"
