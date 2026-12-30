#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-spline-handles.mitcad-ui tools/ui-scripts/sketch-spline-handles.json
# A Fit Point Spline's tangent handles picked in Sketch Dimension and the
# constraint tools (mitcad#3619, cloud report #1259): the input script
# tools/ui-scripts/sketch-spline-handles.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-spline-handles.json), a spline
# through fixed points with two own tangents and a level line. Sketch
# Dimension takes a handle's length and an inner handle's angle to the
# line, Horizontal/Vertical one handle, Equal two handles; the sketch is
# fully constrained without construction lines; Undo and Redo take the
# last one back and bring it again. And a handle with other geometry
# (mitcad#6707): Coincident of its tip and a point, Equal with a line and the
# tip's distance from a line by Sketch Dimension's right-click menu. In the
# Docked and the Floating layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-spline-handles-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sketch-spline-handles.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$WORK}
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-spline-handles.mitcad-ui
"$CLI" run "$here/ui-scripts/sketch-spline-handles.json" --save "$WORK/spline-handles.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$WORK/spline-handles.mitcad" "$WORK/spline-handles-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$WORK/spline-handles-$layout.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch spline handles driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log ' handle_length d' "$layout: Sketch Dimension takes a handle's length"
  ui_expect_log ' on c4:p1:after' "$layout: Horizontal/Vertical takes one handle"
  ui_expect_log ' handle_angle d' "$layout: Sketch Dimension takes a handle's angle to a line"
  ui_expect_log ' on c4:p2:after, c4:p1:after' "$layout: Equal takes two handles"
  ui_expect_log ' on c4:p3:before, p10$' "$layout: Coincident takes a handle's tip and a point"
  ui_expect_log ' on c4:p3:before, c13$' "$layout: Equal takes a handle and a line"
  ui_expect_log ' point_line_distance d' "$layout: Sketch Dimension takes a tip's distance from a line"
  ui_expect_log 'TestDriver: done' "$layout: the handle picks, the model checks and the undo ran"
}

# Docked (ui_start_app's default there) in the Docked twin alone, Floating in
# the test's own run alone: neither uses anything of the other's (mitcad#7777).
if ui_layout_part docked; then
  run_layout docked
fi
if ui_layout_pass floating; then
  run_layout floating --chrome=floating
fi
ui_finish 'UI sketch spline handle dimensions and constraints'
