#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_tables.rs core/model-drawing/src/tables.rs
# check-all sources: tools/ui-scripts/drawing-table-columns.mitcad-ui tools/ui-scripts/drawing-table-columns.json
# A drawing table's columns (mitcad#4758; the panel and the drag of
# mitcad#4704, GitHub #1563) through the real UI, the input script
# tools/ui-scripts/drawing-table-columns.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-table-columns.json: a Bill of
# Materials in its own columns), run in the Floating layout (Docked in
# this test's twin), with the drawing panel at its least width (the narrow
# panel of a fresh configuration). The table's Column Order selects a
# column and moves it up and down; the column's Column Header (with
# accents), Column Width (mm) and Alignment and the table's Row Height (mm)
# are set; the last column's right border is dragged on the sheet; the
# Title field is cleared and the table's own title typed again (mitcad#5427:
# no title drawn, the grid where it was); the table's Header Row is put at
# the Bottom, its grid's lower left corner kept, and its Header Style made
# Bold, Italic and Underline (mitcad#5247, GitHub #1704); each is one undo
# step, undone and redone, and the sheet draws each.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-table-columns-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-table-columns.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-table-columns.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-table-columns.json" --save "$work/table.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/table.mitcad" "$work/table-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/table-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "table columns driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing panel width 230' "$layout: the narrow panel"
  ui_expect_log 'Drawing table 1 column quantity selected' "$layout: a column selected in Column Order"
  ui_expect_log 'Drawing table 1 column quantity moved to 1' "$layout: Move Up"
  ui_expect_log 'Drawing table 1 column quantity moved to 2' "$layout: Move Down"
  ui_expect_log 'quantity "Quantité" right 25.0' "$layout: the column's header, width and alignment drawn"
  ui_expect_log 'Drawing table 1 column material dragged to ' "$layout: the border dragged on the sheet"
  ui_expect_log 'Drawing table 1 title none, its grid from ' "$layout: the title cleared, none drawn"
  ui_expect_log 'Drawing table 1 title its own' "$layout: the table's own title typed again"
  ui_expect_log 'Drawing table 1 header row bottom' "$layout: Header Row Bottom"
  ui_expect_log 'Drawing table 1 header drawn: row bottom, bold+italic+underline; grid from ' \
    "$layout: the header at the bottom, bold, italic and underlined"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# Docked (ui_start_app's default there) in the Docked twin alone, Floating in
# the test's own run alone: neither uses anything of the other's (mitcad#7777).
if ui_layout_part docked; then
  run_layout docked
fi
if ui_layout_pass floating; then
  run_layout floating --chrome=floating
fi
ui_finish 'UI drawing table columns'
