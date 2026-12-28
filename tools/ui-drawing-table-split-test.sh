#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_tables.rs core/model-drawing/src/tables.rs
# check-all sources: tools/ui-scripts/drawing-table-split.mitcad-ui tools/ui-scripts/drawing-table-columns.json
# A drawing table split into blocks side by side through its panel
# (mitcad#5596; the panel rows of mitcad#5522), the input script
# tools/ui-scripts/drawing-table-split.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-table-columns.json: a Bill of
# Materials of two rows), run twice: in the Docked layout and in the
# Floating one, each with the drawing panel at its least width. With Split
# After Rows blank, Repeat Header, Split Direction and Split Gap (mm) are
# not shown; Split After Rows 1 shows them and the sheet draws two blocks;
# Repeat Header off, Split Direction Right and Split Gap (mm) 5 each move
# the second block; the column-border drag in the second block widens the
# column in both; Split After Rows cleared draws one block again. Each
# change is one undo step (Ctrl+Z brings back the setting before), and the
# panel's other rows keep their widths.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-table-split-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-table-split.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-table-split.mitcad-ui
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
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "table split driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing panel width 230' "$layout: the narrow panel"
  ui_expect_log 'Drawing table 1 split_rows 1' "$layout: Split After Rows set"
  ui_expect_log 'Drawing table 1 split into 2 blocks: ' "$layout: the sheet draws two blocks"
  ui_expect_log 'Drawing table 1 repeat_header off' "$layout: Repeat Header off"
  ui_expect_log 'Drawing table 1 split_side right' "$layout: Split Direction Right"
  ui_expect_log 'Drawing table 1 split_gap 5' "$layout: Split Gap (mm) set"
  ui_expect_log 'Drawing table 1 column quantity dragged to ' "$layout: the border dragged in the second block"
  ui_expect_log 'Drawing table 1 split_rows none' "$layout: Split After Rows cleared"
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
}

# Docked (ui_start_app's default for tests), then Floating.
if ui_layout_part docked; then
  run_layout docked
fi
run_layout floating --chrome=floating
ui_finish 'UI drawing table split'
