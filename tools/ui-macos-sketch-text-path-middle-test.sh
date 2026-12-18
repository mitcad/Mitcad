#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchModel.cpp app/commands/SketchCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs tools/cli
# A sketch text centered on a path (mitcad#5231) on macOS in Qt, as
# tools/ui-sketch-text-path-middle-test.sh on Linux: the shared input
# script tools/ui-scripts/sketch-text-path-middle.mitcad-ui, a line picked
# in Edit Text's Path, Vertical Alignment Middle, OK; Edit Text opened
# again shows Middle. The saved text has the path's valign middle, lies
# where a text without a path anchored at the line's start with Vertical
# Alignment Middle lies, and moves with the line.
# Usage: tools/ui-macos-sketch-text-path-middle-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sketch-text-path-middle-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-text-path-middle.json" --save "$MITCAD_TEST_WORK/text.mitcad" || exit 1
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" "$here/ui-scripts/sketch-text-path-middle.mitcad-ui" \
  > "$MITCAD_TEST_WORK/workflow.mitcad-ui"
MITCAD_TEST_INPUT=$MITCAD_TEST_WORK/workflow.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app sketch-text-path-middle --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/text.mitcad"
ui_expect_log '^TestDriver: done' 'Edit Text centered the text on its path and showed Middle again'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
"$cli" run "$here/ui-scripts/sketch-text-path-middle-check.json" --open "$MITCAD_TEST_WORK/text.mitcad" || exit 1
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt sketch text centered on its path'
