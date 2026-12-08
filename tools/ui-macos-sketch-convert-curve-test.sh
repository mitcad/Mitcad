#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: core/model-api/src/sketch_convert_curve.rs
# check-all sources: tools/ui-scripts/sketch-convert-curve.mitcad-ui tools/ui-scripts/sketch-convert-curve.json
# Convert to Curve (mitcad#3633) in the Qt frontend on macOS: the shared
# steps tools/ui-scripts/sketch-convert-curve.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/sketch-convert-curve.json): the Sketch
# tab's Modify menu offers it; a double-clicked path of seven lines
# previewed as one spline and cancelled with nothing changed; a tolerance
# the fit cannot meet refused; OK makes one spline on the path's end points
# as one undo step; Undo and Redo.
# As tools/ui-sketch-convert-curve-test.sh (Linux) and
# tools/ui-windows-sketch-convert-curve-test.ps1 (Windows).
# Usage: bash tools/ui-macos-sketch-convert-curve-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-convert-curve}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-convert-curve.json" --save "$MITCAD_TEST_WORK/convert-curve.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-convert-curve.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
UI_TIMEOUT=240
MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui \
  ui_run_app sketch-convert-curve --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/convert-curve.mitcad"
ui_expect_log 'TestDriver: done' 'a path previewed, cancelled, refused at a tight tolerance, converted, undone and redone'
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' 'all assertions passed'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch Convert to Curve; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch Convert to Curve; evidence in $UI_OUT"
