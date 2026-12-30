#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-drawing/src
# check-all sources: tools/ui-scripts/drawing-sheet-move.mitcad-ui tools/ui-scripts/drawing-sheet-move.json
# A drawing sheet moved by dragging its tab (mitcad#3187, GitHub #1112)
# through the real UI, the input script
# tools/ui-scripts/drawing-sheet-move.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/drawing-sheet-move.json: a drawing of three
# sheets, each with a view of its own), run in the Floating layout (Docked
# in this test's twin). The last tab dragged first moves its sheet with its
# view, the tab, the canvas and the Drawings card agreeing; a click on a
# tab still shows its sheet; a tab dragged later moves its sheet later;
# Undo puts each move back in one step and Redo moves it again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sheet-move-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-sheet-move.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sheet-move.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-sheet-move.json" --save "$work/move.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/move.mitcad" "$work/move-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/move-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sheet move driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing sheet 3 moved to 1, sheet 1 shown' "$layout: the last tab dragged first moved its sheet"
  ui_expect_log 'Drawing sheet 2 moved to 3, sheet 3 shown' "$layout: a tab dragged later moved its sheet"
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
ui_finish 'UI drawing sheet move'
