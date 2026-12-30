#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/projects/ProjectRowDrag.hpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_move_views.rs
# check-all sources: core/model/src/drawing core/model-drawing/src
# check-all sources: tools/ui-scripts/drawing-view-to-sheet.mitcad-ui tools/ui-scripts/drawing-view-to-sheet.json
# Drawing views moved to another sheet (mitcad#6961) through the real UI,
# the input script tools/ui-scripts/drawing-view-to-sheet.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/drawing-view-to-sheet.json:
# a front view with a dimension, a note and a sketch, its section and its
# detail on Sheet1, and an empty Sheet2), run twice: in the Docked layout
# and in the Floating one. A view's row dragged onto the other sheet's row,
# and Move to Sheet2 of its menu, move the view with everything on it in one
# undo step; the section and the detail moved together leave their letters
# and their circle on the front view's sheet, and the PDF of both sheets
# names each other's sheet; Move to Sheet1 of the sheet's own menu brings
# the section back. With a third sheet the menu has the submenu Move to
# Sheet, which moves the detail (mitcad#7262).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-view-to-sheet-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-view-to-sheet.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-view-to-sheet.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-view-to-sheet.json" --save "$work/views.mitcad" || exit 1
ui_start_display

# The PDF writes this text (its brackets escaped, as PDF writes them).
expect_pdf() {
  grep -aqF -- "$2" "$1" || ui_fail "$3: no $2 in the PDF"
}

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  mkdir -p "$work/$layout"
  export MITCAD_TEST_WORK=$work/$layout
  cp "$work/views.mitcad" "$work/$layout/views.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/$layout/views.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "view to sheet driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawings card drop: Base View 1 to Drawing1/Sheet2' "$layout: the view's row dragged onto the other sheet"
  ui_expect_log 'Drawings card sheet 2: Frame | Title Block | Base View 1 [Dimension 1, Note 2] {Sketch1}' "$layout: it went with everything on it"
  ui_expect_log 'Drawing views 2, 3 moved to sheet 2' "$layout: the section and the detail moved together"
  ui_expect_log 'Drawing views 2 moved to sheet 1' "$layout: the section moved back from the sheet's menu"
  ui_expect_log 'Drawing views 3 moved to sheet 3' "$layout: the detail moved with the submenu of three sheets"
  expect_pdf "$work/$layout/sheets.pdf" '\(SHEET 2\)' "$layout: the marks on Sheet1 name Sheet2"
  expect_pdf "$work/$layout/sheets.pdf" 'SECTION A-A \(SHEET 1\)' "$layout: the section's label names Sheet1"
  expect_pdf "$work/$layout/sheets.pdf" 'DETAIL B' "$layout: the detail is on its sheet"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# Docked (ui_start_app's default for tests), then Floating.
if ui_layout_part docked; then
  run_layout docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  run_layout floating --chrome=floating
fi
ui_finish 'UI drawing view to sheet'
