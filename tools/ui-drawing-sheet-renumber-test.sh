#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-drawing/src
# check-all sources: tools/ui-scripts/drawing-sheet-renumber.mitcad-ui tools/ui-scripts/drawing-sheet-renumber.json
# Renumber Sheets (mitcad#3650, GitHub mitcad/Mitcad#1246) through the
# real UI, the input script tools/ui-scripts/drawing-sheet-renumber.mitcad-ui
# on a design that mitcad-cli makes
# (tools/ui-scripts/drawing-sheet-renumber.json: a drawing of two sheets out
# of order, then a drawing of three numbered sheets and one named Parts),
# run twice: in the Docked layout and in the Floating one. After the third
# tab is dragged first, Renumber Sheets on a tab's menu names the sheets
# Sheet1, Sheet2, Sheet3 in their order, Parts kept; Undo and Redo are one
# step; a drawing already numbered gets no edit; a sheet row of the drawing
# not open renumbers that drawing's sheets.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sheet-renumber-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-sheet-renumber.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sheet-renumber.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-sheet-renumber.json" --save "$work/renumber.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/renumber.mitcad" "$work/renumber-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/renumber-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sheet renumber driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing sheets renumbered: 3 renamed' "$layout: the open drawing's sheets were renumbered"
  ui_expect_log 'Drawing sheets renumbered: 0 renamed' "$layout: a numbered drawing got no edit"
  ui_expect_log 'Drawing sheets renumbered: 2 renamed' "$layout: a sheet row renumbered its drawing"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# Docked (ui_start_app's default for tests), then Floating.
if ui_layout_part docked; then
  run_layout docked
fi
run_layout floating --chrome=floating
ui_finish 'UI drawing sheet renumber'
