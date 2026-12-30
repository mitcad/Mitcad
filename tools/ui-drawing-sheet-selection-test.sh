#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model/src/drawing/sheet_copy.rs core/model-drawing/src
# check-all sources: tools/ui-scripts/drawing-sheet-selection.mitcad-ui tools/ui-scripts/drawing-sheet-selection.json
# Several drawing sheet items selected, deleted, copied and pasted
# (mitcad#3893, GitHub mitcad/Mitcad#1251) through the real UI, the input
# script tools/ui-scripts/drawing-sheet-selection.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/drawing-sheet-selection.json: a
# drawing with a front view, a view projected from it, a note and a line
# on its first sheet and an empty second sheet, and a second drawing of
# one view, a text and a Bill of Materials), run in the Floating
# layout (Docked in this test's twin). A window takes the views and annotations
# inside it, Shift+click adds and takes out, Delete deletes the selection
# in one step and one Undo brings it back; Ctrl+C copies, and Ctrl+V pastes
# the copies on the second sheet and into the second drawing, where a text
# and a table are dragged from beside a short line and from an empty cell
# (mitcad#7454).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sheet-selection-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sheet-selection.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sheet-selection.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-sheet-selection.json" --save "$work/selection.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/selection.mitcad" "$work/selection-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/selection-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sheet selection driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing box selection: window, 3 items' "$layout: a window selected the view, the note and the line"
  ui_expect_log 'Drawing selection: view 1, view 2, annotation' "$layout: Shift+click added a view"
  ui_expect_log 'Drawing box selection: crossing, 4 items' "$layout: the deleted items came back in one undo step"
  ui_expect_log 'Drawing items copied: 2 views, 2 annotations' "$layout: the selection was copied"
  ui_expect_log '"cmd":"paste_drawing_items","drawing":"D2"' "$layout: the copies were pasted into the other drawing"
  ui_expect_log 'Drawing annotation 1 dragged by ' "$layout: the text was dragged from beside its short line"
  ui_expect_log 'Drawing annotation 2 dragged by ' "$layout: the table was dragged from an empty cell"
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
ui_finish 'UI drawing sheet selection'
