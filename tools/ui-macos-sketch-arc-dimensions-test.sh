#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/sketch core/model-api/src/sketch.rs
# A Center Point Arc's typed Radius and Angle become its dimensions
# (mitcad#3320) on macOS, with the driver script shared with Linux
# (tools/ui-scripts/sketch-arc-dimensions.mitcad-ui); mitcad-cli then
# checks the saved design (tools/ui-scripts/sketch-arc-dimensions-check.json).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-sketch-arc-dimensions-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-arc-dimensions.json" --save "$MITCAD_TEST_WORK/arcs.mitcad" || exit 1
sed -e "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  -e "s/^ENTER_SKETCH2$/dblclick-logged '^Timeline Sketch2 at '/" \
  "$here/ui-scripts/sketch-arc-dimensions.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app sketch-arc-dimensions --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/arcs.mitcad"
ui_expect_log '^TestDriver: done' "the arc's typed radius and angle are its dimensions, in one undo step"
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
if "$cli" run "$here/ui-scripts/sketch-arc-dimensions-check.json" --open "$MITCAD_TEST_WORK/arcs.mitcad" \
  > "$UI_OUT/check.log" 2>&1; then
  ui_pass 'the saved design (sketch-arc-dimensions-check.json)'
else
  cat "$UI_OUT/check.log" >&2
  ui_fail 'the saved design (sketch-arc-dimensions-check.json)'
  exit 1
fi
echo 'PASS: Center Point Arc typed dimensions'
