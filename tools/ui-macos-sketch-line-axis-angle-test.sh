#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/sketch core/model-api/src/sketch.rs
# A typed Angle of a Line chain's first line stays its angle dimension from
# the sketch's x axis (mitcad#3598) on macOS, with the driver script shared
# with Linux (tools/ui-scripts/sketch-line-axis-angle.mitcad-ui); mitcad-cli
# then checks the saved design (tools/ui-scripts/sketch-line-axis-angle-check.json).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-sketch-line-axis-angle-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-line-axis-angle.json" --save "$MITCAD_TEST_WORK/lines.mitcad" || exit 1
sed -e "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-line-axis-angle.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app sketch-line-axis-angle --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/lines.mitcad"
ui_expect_log '^TestDriver: done' "the first line's typed angle is its dimension from the x axis, in one undo step"
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
if "$cli" run "$here/ui-scripts/sketch-line-axis-angle-check.json" --open "$MITCAD_TEST_WORK/lines.mitcad" \
  > "$UI_OUT/check.log" 2>&1; then
  ui_pass 'the saved design (sketch-line-axis-angle-check.json)'
else
  cat "$UI_OUT/check.log" >&2
  ui_fail 'the saved design (sketch-line-axis-angle-check.json)'
  exit 1
fi
echo 'PASS: Line typed angle of the first line'
