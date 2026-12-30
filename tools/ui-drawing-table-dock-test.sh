#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingSheetView.cpp app/drawings/DrawingWorkspace.cpp app/drawings/DrawingWorkspace.hpp
# check-all sources: core/model-api/src/drawing_spacing.rs core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations/table_dock.rs core/model-api/src/drawing_tables.rs
# check-all sources: core/model-drawing/src/table_dock.rs core/model-drawing/src/tables.rs core/model-leaves/src/drawing/tables_def.rs
# check-all sources: tools/ui-scripts/drawing-table-dock.mitcad-ui tools/ui-scripts/drawing-table-dock.json
# Drawing tables docked to the frame and the title block (mitcad#5473, cloud
# report 2106) through the real UI, the input script
# tools/ui-scripts/drawing-table-dock.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/drawing-table-dock.json: two Bills of Materials on
# an ISO A3 sheet), run in the Floating layout (Docked in this test's twin).
# A table dragged near the frame's upper right corner snaps onto it, the
# hint naming it, and the drop leaves it flush there, docked; one dragged
# near the title block's top lands on its revision room's top; a drag with
# Shift held within reach and a drag off every snap place them as dropped,
# free.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-table-dock-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-table-dock.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-table-dock.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-table-dock.json" --save "$work/dock.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/dock.mitcad" "$work/dock-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/dock-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "table dock driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing snap: dock frame upper_right, hint "Frame, upper right corner"' \
    "$layout: the drag snaps onto the frame's corner, the hint naming it"
  ui_expect_log 'to 410.00,287.00 mm, docked to frame upper_right' "$layout: dropped flush on the frame's corner"
  ui_expect_log 'Drawing snap: dock title_block top, hint "Title block, top edge"' \
    "$layout: the drag snaps onto the title block's top"
  # The top edge fixes y only: x is where the pointer let go, to the pixel.
  ui_expect_log ',71.00 to ' "$layout: dropped on the revision room's top"
  ui_expect_log 'mm, docked to title_block top' "$layout: docked to the title block's top"
  ui_expect_log 'Drawing table moved: parts_list free' "$layout: Shift places it as dropped"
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
ui_finish 'UI drawing table dock'
