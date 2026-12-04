#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/model/src/document/plane_geometry.rs core/model-base/src/developed.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-curved-face-edges.mitcad-ui tools/ui-scripts/sketch-curved-face-edges.json
# check-all sources: tools/ui-scripts/sketch-curved-face-edges-check.json
# The face's own edges in sketches on curved faces (mitcad#3324) on macOS,
# through the test driver (tools/ui-scripts/sketch-curved-face-edges.mitcad-ui,
# the same script as the Linux test's) on the design mitcad-cli makes
# (tools/ui-scripts/sketch-curved-face-edges.json: three quarters of a
# cylinder and of a cone, a sketch with free points on each side):
# Coincident of a point with an end arc by preselection and with a
# straight edge along the face by picks in the tool, on both, the edges
# projected (linked) in the constraint's undo step, a projection used
# again; the saved design checked by mitcad-cli with the cylinder's radius
# and length changed (tools/ui-scripts/sketch-curved-face-edges-check.json):
# the points stay on the edges.
# Usage: tools/ui-macos-sketch-curved-face-edges-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-sketch-curved-face-edges}"
UI_TIMEOUT=240
cli=$2
files=$UI_OUT/files
rm -rf "$files"
mkdir -p "$files"
"$cli" run "$here/ui-scripts/sketch-curved-face-edges.json" --save "$files/faces.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/sketch-curved-face-edges.mitcad-ui \
  ui_run_app sketch-curved-face-edges --ui=qt --no-recovery --no-mcp --open "$files/faces.mitcad"
ui_expect_log 'Projected the body edge E[{]F2:side[(]c2' "the cylinder's top arc projected by the preselected Coincident"
ui_expect_log 'Coincident picked the body edge E[{]F4:side[(]c4' "the cone's straight edge picked in Coincident"
ui_expect_log '^TestDriver: done' 'coincident points on the edges of a cylinder and a cone, saved'
ui_expect_no_log 'TestDriver: FAIL' 'no failed driver assertion'
if "$cli" run "$here/ui-scripts/sketch-curved-face-edges-check.json" --open "$files/faces.mitcad" \
  > "$UI_OUT/check.log" 2>&1; then
  ui_pass 'the saved points stay on the edges with a new radius and length'
else
  cat "$UI_OUT/check.log" >&2
  ui_fail 'the saved points do not follow the edges'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: the face edges in sketches on curved faces'
