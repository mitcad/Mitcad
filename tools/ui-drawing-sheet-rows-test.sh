#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/MainWindowDocks.cpp app/browser/BrowserController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-drawing/src
# check-all sources: tools/ui-scripts/drawing-sheet-rows.mitcad-ui tools/ui-scripts/drawing-sheet-rows.json
# A sheet's row in the Drawings card (mitcad#3129, GitHub #1097) through
# the real UI, the input script tools/ui-scripts/drawing-sheet-rows.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/drawing-sheet-rows.json:
# a drawing of two sheets, then a drawing of three, a view on the third),
# run in the Floating layout (the Drawings card; in this test's twin Docked,
# the Drawings dock under the Browser). A sheet row's Rename… renames
# that sheet; its Delete Sheet deletes that sheet alone (another sheet of
# the drawing open, the sheet shown, another drawing's sheet), the sheet
# shown staying shown or the next one showing, disabled for the only
# sheet; Undo brings a sheet back with its view; Add Sheet adds one after
# it; Delete on the drawing's row deletes the drawing; a title block
# edited from a sheet row stays on its sheet when another sheet goes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sheet-rows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sheet-rows.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sheet-rows.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-sheet-rows.json" --save "$work/rows.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/rows.mitcad" "$work/rows-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/rows-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sheet rows driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawings card sheet menu: Drawing2/Sheet2' "$layout: a sheet row has the sheet's menu"
  ui_expect_log 'Delete Sheet (disabled)' "$layout: Delete Sheet is disabled for the only sheet"
  ui_expect_log 'Deleted drawing Drawing1' "$layout: Delete on the drawing's row deleted the drawing"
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
ui_finish 'UI drawing sheet rows'
