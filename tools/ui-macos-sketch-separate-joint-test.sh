#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-separate-joint.mitcad-ui tools/ui-scripts/sketch-separate-joint.json
# A joint separated again (mitcad#5551) in the Qt frontend on macOS: the
# shared steps tools/ui-scripts/sketch-separate-joint.mitcad-ui on the
# design mitcad-cli makes (tools/ui-scripts/sketch-separate-joint.json):
# deleting the joint's Coincident symbol and Split at Point at the joint
# each give the second line an end of its own, and it drags away alone. As
# tools/ui-sketch-separate-joint-test.sh (Linux) and
# tools/ui-windows-sketch-separate-joint-test.ps1 (Windows).
# Usage: bash tools/ui-macos-sketch-separate-joint-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-separate-joint}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-separate-joint.json" --save "$MITCAD_TEST_WORK/joint.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-separate-joint.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
UI_TIMEOUT=240
MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui \
  ui_run_app sketch-separate-joint --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/joint.mitcad"
ui_expect_log 'TestDriver: done' 'a joint separated by Delete and by Split at Point, one line dragged away alone'
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' 'all assertions passed'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch separate a joint; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch separate a joint; evidence in $UI_OUT"
