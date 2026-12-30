#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/MainWindowDocks.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_sheet_rows.rs core/model-api/src/drawing_annotations.rs core/model-drawing/src core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drawing-sheet-items.mitcad-ui tools/ui-scripts/drawing-sheet-items.json
# A sheet's contents in the Drawings card (mitcad#2620, GitHub #679)
# through the real UI, the input script
# tools/ui-scripts/drawing-sheet-items.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/drawing-sheet-items.json: a drawing of two sheets,
# a view with a section and a dimension on the first, a view and the
# sheet's own texts, line and rectangle on the second), run in the
# Floating layout (the Drawings card; in this test's twin Docked, the Drawings
# dock under the Browser). The rows under a
# sheet select their view or annotation on the sheet, the sheet's
# selection selects its row, the eye and the row's menu hide and show
# (Undo too), a hidden annotation's panel shows it again, another sheet's
# view is selected after its sheet is shown, and the title block's row is
# Edit Title Block. The rows of a sheet's own items (mitcad#7451, GitHub
# #2043): a click, a Ctrl+click and one edit of both, a Shift+click, Delete
# with the key and from the menu.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sheet-items-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sheet-items.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sheet-items.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-sheet-items.json" --save "$work/items.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/items.mitcad" "$work/items-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/items-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sheet items driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawings card selected Section View 2 (A-A)' "$layout: a view's row selected it on the sheet"
  ui_expect_log 'Drawings card selected Dimension 1' "$layout: the dimension selected on the sheet selected its row"
  ui_expect_log 'Base View 1 (hidden) [Dimension 1]' "$layout: the view's eye hid it with its dimension"
  ui_expect_log '[Dimension 1 (hidden)]' "$layout: the dimension's row hid it"
  ui_expect_log 'Drawings card selected Base View 3' "$layout: another sheet's view selected after its sheet was shown"
  ui_expect_log 'Drawings card selected Text 2, Text 3' "$layout: two rows chosen with Ctrl selected both on the sheet"
  ui_expect_log 'Drawings card delete Text 2, Text 3, Line 4, Rectangle' "$layout: Delete took the selected rows' items"
  ui_expect_log 'Drawings card menu: Delete' "$layout: a sheet's own item's menu deletes it"
  ui_expect_log 'Title block editor: on, sheet 1' "$layout: the title block's row edits it"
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
ui_finish 'UI drawing sheet items'
