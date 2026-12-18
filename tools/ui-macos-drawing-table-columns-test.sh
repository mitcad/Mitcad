#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-table-columns.mitcad-ui tools/ui-scripts/drawing-table-columns.json
# A drawing table's columns (mitcad#4758): the shared input script
# tools/ui-scripts/drawing-table-columns.mitcad-ui of
# tools/ui-drawing-table-columns-test.sh in the Qt frontend, in the
# Floating and the Docked layout, the drawing panel at its least width:
# Column Order's Move Up and Move Down, a column's Column Header (with
# accents), Column Width (mm) and Alignment, the table's Row Height (mm)
# and the drag of the last column's border on the sheet, each one undo
# step, undone and redone.
# Usage: tools/ui-macos-drawing-table-columns-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drawing-table-columns-test.sh <app> <cli> <output>' >&2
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
  MITCAD_TEST_INPUT=$here/ui-scripts/drawing-table-columns.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "drawing-table-columns-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/table-$layout.mitcad"
  ui_expect_log '^Drawing panel width 230$' "the narrow panel ($layout)"
  ui_expect_log '^Drawing table 1 column quantity selected$' "a column selected in Column Order ($layout)"
  ui_expect_log '^Drawing table 1 column quantity moved to 1$' "Move Up ($layout)"
  ui_expect_log '^Drawing table 1 column quantity moved to 2$' "Move Down ($layout)"
  ui_expect_log ' right 25[.]0 [|] name "NAME" ' "the column's header, width and alignment drawn ($layout)"
  ui_expect_log '^Drawing table 1 column material dragged to [0-9.]+ mm$' "the border dragged on the sheet ($layout)"
  ui_expect_log '^Drawing table 1 title none, its grid from [0-9.]+ mm$' "the title cleared, none drawn ($layout)"
  ui_expect_log '^Drawing table 1 title its own$' "the table's own title typed again ($layout)"
  ui_expect_log '^Drawing table 1 header row bottom$' "Header Row Bottom ($layout)"
  ui_expect_log '^Drawing table 1 header drawn: row bottom, bold[+]italic[+]underline; grid from ' "the header at the bottom, bold, italic and underlined ($layout)"
  ui_expect_log '^TestDriver: done' "the script ran to its end ($layout)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed table columns assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drawing table columns: order, fields and border drag'
