#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/DrawTools.cpp app/sketch/SketchController.cpp app/sketch/DrawingConstraints.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-shapes-share-points.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-shapes-share-points.json
# check-all sources: tools/ui-scripts/sketch-shapes-share-points-verify.py
# Shapes drawn on existing points with Add constraints while drawing off
# (mitcad#4465) through the real UI, the input script
# tools/ui-scripts/sketch-shapes-share-points.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-shapes-share-points.json):
# turned off in Preferences › Sketch, a rectangle's corner, a polygon's
# corner and a slot's end centre snapped onto lines' ends take those points
# as their own, without a constraint, and a Point on the origin gives a free
# point beside the sketch's fixed origin point. The captured sketches are
# checked by tools/ui-scripts/sketch-shapes-share-points-verify.py.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-shapes-share-points-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-shapes-share-points.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-shapes-share-points.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-shapes-share-points.json" --save "$work/drawing.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drawing.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'shapes sharing points driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Preferences: add constraints while drawing off' 'turned off in Preferences'
ui_expect_log 'TestDriver: done' 'rectangle, polygon, slot and origin point drawn without constraints'
python3 -I "$here/ui-scripts/sketch-shapes-share-points-verify.py" "$work" ||
  ui_fail 'the captured sketch does not show the shapes sharing the points they were drawn on'
ui_finish 'UI sketch shapes share points with Add constraints while drawing off'
