#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-offset-sides.mitcad-ui
# Sketch Offset's Direction (mitcad#3215) and Edit Offset's (mitcad#3374) on
# macOS, with the driver script shared with Linux
# (tools/ui-scripts/sketch-offset-sides.mitcad-ui): a line offset Two Sides
# previews both sides and Symmetric one distance on each, OK keeps the pair,
# Edit Offset picked by the other side opens the pair from that side, makes
# it One Side, and makes the offset left Symmetric again.
# Usage: tools/ui-macos-sketch-offset-sides-test.sh <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-sketch-offset-sides-test.sh <app> <mitcad-cli> <output directory>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-offset-sides.json" --save "$MITCAD_TEST_WORK/offset.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/sketch-offset-sides.mitcad-ui" > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app sketch-offset-sides --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/offset.mitcad"
ui_expect_log '^TestDriver: done' \
  'Offset previews and keeps both sides, Edit Offset opens the pair from either side and switches its Direction'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI sketch Offset to both sides'
