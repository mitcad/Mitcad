#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp core/sketch core/solver core/model-api/src/sketch.rs tools/cli
# check-all sources: core/model-api/src/sketch_simplify_spline.rs
# check-all sources: tools/ui-scripts/sketch-simplify-spline.mitcad-ui tools/ui-scripts/sketch-simplify-spline.json
# Simplify Spline (mitcad#5550) in the Qt frontend on macOS: the shared
# steps tools/ui-scripts/sketch-simplify-spline.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/sketch-simplify-spline.json): the
# Sketch tab's Modify menu offers it; from a spline's context menu the
# preview takes its five inner points out with the original drawn behind
# it, Show Curvature combs it, a tolerance of 0 is not built, Cancel
# changes nothing; OK is one undo step; Undo and Redo.
# As tools/ui-sketch-simplify-spline-test.sh (Linux) and
# tools/ui-windows-sketch-simplify-spline-test.ps1 (Windows).
# Usage: bash tools/ui-macos-sketch-simplify-spline-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-simplify-spline}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-simplify-spline.json" --save "$MITCAD_TEST_WORK/simplify-spline.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-simplify-spline.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
UI_TIMEOUT=240
MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui \
  ui_run_app sketch-simplify-spline --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/simplify-spline.mitcad"
ui_expect_log 'TestDriver: done' 'a spline previewed, cancelled, refused at a tolerance of 0, simplified, undone and redone'
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' 'all assertions passed'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch Simplify Spline; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch Simplify Spline; evidence in $UI_OUT"
