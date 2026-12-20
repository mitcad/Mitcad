#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-table-split.mitcad-ui tools/ui-scripts/drawing-table-columns.json
# A drawing table split into blocks side by side (mitcad#5596): the shared
# input script tools/ui-scripts/drawing-table-split.mitcad-ui of
# tools/ui-drawing-table-split-test.sh in the Qt frontend, in the Floating
# and the Docked layout, the drawing panel at its least width: Split After
# Rows, Repeat Header, Split Direction and Split Gap (mm), the
# column-border drag in the second block and Split After Rows cleared,
# each one undo step, the panel's other rows as wide throughout.
# Usage: tools/ui-macos-drawing-table-split-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drawing-table-split-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drawing-table-columns.json" --save "$MITCAD_TEST_WORK/table.mitcad" || exit 1
for layout in floating docked; do
  cp "$MITCAD_TEST_WORK/table.mitcad" "$MITCAD_TEST_WORK/table-$layout.mitcad"
  MITCAD_TEST_INPUT=$here/ui-scripts/drawing-table-split.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "drawing-table-split-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/table-$layout.mitcad"
  ui_expect_log '^Drawing panel width 230$' "the narrow panel ($layout)"
  ui_expect_log '^Drawing table 1 split_rows 1$' "Split After Rows set ($layout)"
  ui_expect_log '^Drawing table 1 split into 2 blocks: ' "the sheet draws two blocks ($layout)"
  ui_expect_log '^Drawing table 1 repeat_header off$' "Repeat Header off ($layout)"
  ui_expect_log '^Drawing table 1 split_side right$' "Split Direction Right ($layout)"
  ui_expect_log '^Drawing table 1 split_gap 5$' "Split Gap (mm) set ($layout)"
  ui_expect_log '^Drawing table 1 column quantity dragged to [0-9.]+ mm$' "the border dragged in the second block ($layout)"
  ui_expect_log '^Drawing table 1 split_rows none$' "Split After Rows cleared ($layout)"
  ui_expect_log '^TestDriver: done' "the script ran to its end ($layout)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed table split assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drawing table split: panel rows, blocks, border drag and undo'
