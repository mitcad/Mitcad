#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-spline-handles.mitcad-ui tools/ui-scripts/sketch-spline-handles.json
# A Fit Point Spline's tangent handles picked in Sketch Dimension and the
# constraint tools (mitcad#3619, cloud report #1259) in the Qt frontend on
# macOS, as tools/ui-sketch-spline-handles-test.sh (Linux): the shared
# steps tools/ui-scripts/sketch-spline-handles.mitcad-ui on the design
# mitcad-cli makes from its .json. A handle's length and angle, one handle
# level, two handles equal: fully constrained without construction lines; a
# handle's tip on a point, a handle as long as a line and the tip's distance
# from a line (mitcad#6707). In the Floating and the Docked layout.
# Usage: bash tools/ui-macos-sketch-spline-handles-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-spline-handles}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=300
"$cli" run "$here/ui-scripts/sketch-spline-handles.json" --save "$MITCAD_TEST_WORK/spline-handles.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for layout in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/sketch-spline-handles.mitcad-ui \
    ui_run_app "sketch-spline-handles-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/spline-handles.mitcad"
  ui_expect_log 'Added dimension k[0-9]+ handle_length d[0-9]+ = 12 mm' "Sketch Dimension takes a handle's length ($layout)"
  ui_expect_log 'Added constraint handle_horizontal k[0-9]+ on c4:p1:after' "Horizontal/Vertical takes one handle ($layout)"
  ui_expect_log 'Added dimension k[0-9]+ handle_angle d[0-9]+ = 45' "Sketch Dimension takes a handle's angle to a line ($layout)"
  ui_expect_log 'Added constraint handle_equal k[0-9]+ on c4:p2:after, c4:p1:after' "Equal takes two handles ($layout)"
  ui_expect_log 'Added constraint coincident k[0-9]+ on c4:p3:before, p10' "Coincident takes a handle's tip and a point ($layout)"
  ui_expect_log 'Added constraint handle_equal k[0-9]+ on c4:p3:before, c13' "Equal takes a handle and a line ($layout)"
  ui_expect_log 'Added dimension k[0-9]+ point_line_distance d[0-9]+ = 23' "Sketch Dimension takes a tip's distance from a line ($layout)"
  ui_expect_log 'TestDriver: done' "the handle picks, the model checks and the undo ran ($layout)"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "all assertions passed ($layout)"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch spline handles; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch spline handles; evidence in $UI_OUT"
