#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drawing-sheet-drawn-dimensions.mitcad-ui tools/ui-scripts/drawing-sheet-drawn-dimensions.json
# Snaps and picks on geometry drawn on the sheet (mitcad#5553): the shared
# input script tools/ui-scripts/drawing-sheet-drawn-dimensions.mitcad-ui of
# tools/ui-drawing-sheet-drawn-dimensions-test.sh in the Qt frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drawing-sheet-drawn-dimensions-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drawing-sheet-drawn-dimensions.json" --save "$MITCAD_TEST_WORK/sheet.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sheet-drawn-dimensions.mitcad-ui \
  ui_run_app drawing-sheet-drawn-dimensions --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/sheet.mitcad"
ui_expect_log '^Drawing pick on the sheet: circle' 'the circle picked by its rim'
ui_expect_log '^Drawing rectangle 1 corner 2 dragged to 100[.]0,90[.]0' 'the corner dragged'
ui_expect_log '^Drawing balloon [0-9]+: number 1 at ' 'a balloon on the corner (mitcad#5682)'
ui_expect_log '^Drawing place snapped to end on the sheet at 40[.]00,40[.]00' 'the text on the corner'
ui_expect_log '^TestDriver: done' 'the drawn geometry dimensioned and followed'
ui_expect_no_log 'TestDriver: FAIL' 'no failed sheet drawn dimensions assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drawing sheet drawn dimensions'
