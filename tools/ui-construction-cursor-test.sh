#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/Cursors.cpp app/framework/Cursors.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchTool.hpp app/sketch/DrawTools.cpp
# check-all sources: app/sketch/Sketch3dTools.cpp app/sketch/Sketch3dController.hpp app/sketch/SketchPalette.cpp
# check-all sources: app/sketch/Sketch3dPalette.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/construction-cursor.mitcad-ui tools/ui-scripts/construction-cursor.json
# Construction (X) at the sketch cursor (mitcad#3652, GitHub
# mitcad/Mitcad#1252): the construction badge while the running tool's
# next pick makes construction geometry (beside the arrow with Sketch
# precision cross off, its default since mitcad#4442), at tool entry and
# toggled mid-tool by X, the Construction (X) command and the Sketch
# Palette's box, none for a tool that ignores Construction or after the
# tool; the 3D sketch's Line, arc and spline through the 3D Sketch
# Palette's box. Through the real UI, the input script
# tools/ui-scripts/construction-cursor.mitcad-ui (also run by the Windows
# and macOS tests) on tools/ui-scripts/construction-cursor.json, in the
# Docked and the Floating layout. What it reads does not depend on the
# device pixel ratio; app.unit proves the pictures at ratio 1 and 2
# (construction_cursor.cpp, sketch_pen_cursor.cpp).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-construction-cursor-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-construction-cursor.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The standard pointer size: the pictures at their standard sizes.
export XCURSOR_SIZE=24
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/construction-cursor.mitcad-ui
"$cli" run "$here/ui-scripts/construction-cursor.json" --save "$work/cursor.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$work/cursor.mitcad" "$work/cursor-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/cursor-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "construction cursor driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -30 >&2; exit 1; }
  UI_RUNNER=""
  # Sketch precision cross off by default (mitcad#4442): the arrow, the
  # badges beside it.
  ui_expect_log "Sketch cursor: arrow, icon line, construction" \
    "$layout: Line's arrow with the construction badge"
  ui_expect_log "Sketch cursor: arrow, icon point" "$layout: Point's arrow without the badge"
  ui_expect_log "Sketch cursor: arrow, icon arc-3pt, construction" "$layout: the 3D sketch's arc with the badge"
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
ui_finish "UI construction cursor"
