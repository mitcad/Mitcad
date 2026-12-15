#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-midpoint-picks.mitcad-ui tools/ui-scripts/sketch-midpoint-picks.json
# A line's and an arc's midpoint picked in the constraint tools
# (mitcad#3356, GitHub mitcad/Mitcad#1049) in the Qt frontend on macOS, as
# tools/ui-sketch-midpoint-picks-test.sh (Linux): the shared steps
# tools/ui-scripts/sketch-midpoint-picks.mitcad-ui on the design mitcad-cli
# makes from its .json. Coincident takes a line's and an arc's midpoint,
# Horizontal/Vertical a line's; the model has the midpoint ids and no new
# point; the line and its end point are picked as before. Coincident's
# second pick at a line's middle is its midpoint and Midpoint joins two
# lines' or a line's and an arc's midpoints (mitcad#4629).
# Usage: bash tools/ui-macos-sketch-midpoint-picks-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-midpoint-picks}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=300
"$cli" run "$here/ui-scripts/sketch-midpoint-picks.json" --save "$MITCAD_TEST_WORK/midpoint-picks.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-midpoint-picks.mitcad-ui \
  ui_run_app sketch-midpoint-picks --ui=qt --no-recovery --no-mcp --chrome=floating \
  --open "$MITCAD_TEST_WORK/midpoint-picks.mitcad"
ui_expect_log 'Added constraint coincident k[0-9]+ on c3:mid, p8' "Coincident takes the line's midpoint"
ui_expect_log 'Added constraint coincident k[0-9]+ on c7:mid, p9' "Coincident takes the arc's midpoint"
ui_expect_log 'Coincident pick c3 refused: it is picked already' 'away from its middle the line is picked'
ui_expect_log 'Coincident pick p1 refused: it is picked already' 'at its end the end point is picked'
ui_expect_log 'Added constraint horizontal k[0-9]+ on c18' "Horizontal/Vertical takes a line picked at its middle as the line (mitcad#3403)"
ui_expect_log 'Added constraint horizontal_points k[0-9]+ on p13, c12:mid' "Horizontal/Vertical takes a line's midpoint after a point"
ui_expect_log 'Added constraint coincident k[0-9]+ on p19, c24:mid' "Coincident takes a line's midpoint after an end point (mitcad#4629)"
ui_expect_log 'Added constraint coincident k[0-9]+ on c27:mid, c30:mid' "Coincident joins two lines' midpoints (mitcad#4629)"
ui_expect_log 'Added constraint coincident k[0-9]+ on c34, c37' "Midpoint joins two lines' midpoints (mitcad#4629)"
ui_expect_log 'Added constraint coincident k[0-9]+ on c40, c7' "Midpoint joins a line's and an arc's midpoints (mitcad#4629)"
ui_expect_log 'TestDriver: done' 'the midpoint picks, the model checks and the undo ran'
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' 'all assertions passed'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch midpoint picks; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch midpoint picks; evidence in $UI_OUT"
