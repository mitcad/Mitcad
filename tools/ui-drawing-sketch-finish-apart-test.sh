#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/framework/Command.hpp
# check-all sources: app/framework/UiSizes.hpp app/framework/ToolbarPins.cpp app/framework/TestDriver.cpp
# check-all sources: app/drawings/DrawingTools.cpp app/drawings/DrawingTools.hpp app/drawings/MainWindowDrawings.cpp
# check-all sources: app/resources/layout/default.json tools/cli
# check-all sources: tools/ui-scripts/drawing-sketch-finish-apart.mitcad-ui tools/ui-scripts/drawing-ribbon-fit.json
# A drawing sketch's Finish Sketch and Cancel Sketch kept apart
# (mitcad#6154), through the real UI in the Floating and the Docked layout:
# the input script tools/ui-scripts/drawing-sketch-finish-apart.mitcad-ui on
# the box with one drawing that mitcad-cli makes from
# tools/ui-scripts/drawing-ribbon-fit.json. A separator between the two in
# the Geometry group's menu, and 12 px between their buttons once both are
# pinned to the toolbar. In a window too narrow for the two (Floating at
# 1280 px) they fold and leave no gap: the next group stays in its place.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-sketch-finish-apart-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-sketch-finish-apart.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sketch-finish-apart.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-ribbon-fit.json" --save "$work/box.mitcad" || exit 1
ui_start_display

# run_layout <floating|docked>: the script's steps in that layout.
run_layout() {
  echo "=== Finish Sketch and Cancel Sketch of a drawing sketch, $1"
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/box.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the Finish Sketch and Cancel Sketch driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Ribbon button gap drawing.sketch_finish drawing.sketch_cancel 12' \
    "12 px between Finish Sketch and Cancel Sketch on the toolbar ($1)"
  ui_expect_log 'TestDriver: done' "the menu's separator and the buttons' gap ($1)"
}

# dimensions_before <pattern>: where the Dimensions group, right of
# Geometry, was last logged before the log's first line of that pattern.
dimensions_before() {
  awk -v stop="$1" '$0 ~ stop { exit } /^Ribbon DRAWING\/DIMENSIONS at / { place = $4 } END { print place }' "$UI_LOG"
}

run_layout floating
ui_expect_log 'Ribbon pinned folded DRAWING/GEOMETRY: drawing.sketch_finish, drawing.sketch_cancel' \
  "both buttons fold in the 1280 px window"
one=$(dimensions_before '^Ribbon group DRAWING/GEOMETRY pinned: drawing[.]sketch_finish, drawing[.]sketch_cancel$')
both=$(dimensions_before '^TestDriver: line [0-9]+: window-resize 1560 ')
if [ -n "$one" ] && [ "$one" = "$both" ]; then
  echo "ok   the folded Cancel Sketch leaves no gap: Dimensions stays at $both"
else
  ui_fail "the folded Cancel Sketch moved Dimensions from ${one:-nowhere} to ${both:-nowhere}"
fi
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI drawing sketch Finish and Cancel kept apart'
