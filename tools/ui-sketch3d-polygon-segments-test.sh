#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/Sketch3dController.cpp app/sketch/Sketch3dController.hpp app/sketch/Sketch3dEditing.cpp
# check-all sources: app/sketch/Sketch3dEdit.cpp app/sketch/Sketch3dModel.cpp app/sketch/Sketch3dPalette.cpp
# check-all sources: app/MainWindowSketch3d.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: tools/ui-scripts/sketch3d-polygon-segments.mitcad-ui tools/ui-scripts/sketch3d-polygon-segments.json
# check-all sources: tools/cli core/sketch core/solver core/model-api
# Control polygon segments picked in a 3D sketch's view (mitcad#4836, the
# 3D part of mitcad#4706) through the real UI: the input script
# tools/ui-scripts/sketch3d-polygon-segments.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch3d-polygon-segments.json). A
# click on a cubic Control Point Spline's segment picks it; the palette's
# Length makes its length, and a driving value typed in the list reshapes
# the spline. A segment and a line in space take Parallel. On a Degree 1
# spline, which lies on its segments, the first click selects the spline,
# the second picks the segment, the third selects the spline again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-polygon-segments-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch3d-polygon-segments.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work} MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-polygon-segments.mitcad-ui
"$cli" run "$here/ui-scripts/sketch3d-polygon-segments.json" --save "$work/sketch3d-polygon-segments.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sketch3d-polygon-segments.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail '3D sketch polygon segments driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '3D sketch segment picked: c5:p2-p3' 'a click picks a segment of a cubic spline in the view'
ui_expect_log '3D sketch edit length: done' 'Length in the palette takes the picked segment'
ui_expect_log '3D sketch edit parallel: done' 'a segment and a line in space take Parallel'
ui_expect_log '3D sketch segment picked: c9:p6-p7' 'a second click on a Degree 1 spline picks its segment'
ui_expect_log '3D sketch segment picked: none, c9 selected instead' 'a third click selects the Degree 1 spline again'
ui_expect_log 'TestDriver: done' 'the segment picks, the palette edits and the model checks ran'
ui_finish 'UI 3D sketch control polygon segment picks'
