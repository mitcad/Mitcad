#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-polygon-segments.mitcad-ui tools/ui-scripts/sketch-polygon-segments.json
# Control polygon segments of control-point splines (mitcad#4706, GitHub
# mitcad/Mitcad#1584): the input script
# tools/ui-scripts/sketch-polygon-segments.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-polygon-segments.json), a cubic
# and a Degree 1 spline by control points. Horizontal/Vertical takes one
# span (on the Degree 1 spline too, where it lies on the curve), Equal
# two, each drawn solid when picked; Sketch Dimension a span's length,
# which reshapes the spline, and a driven angle between two spans; Undo
# and Redo take the length back and bring it again. mitcad#4836: on the
# Degree 1 spline Perpendicular, which takes the spline and its span,
# picks the spline first, a second click on the spot the span lying
# there, a third the spline again; each choice completes a Perpendicular
# with a line. After Insert Point and after its Undo, the spans under the
# pointer follow the spline's control order. In the Docked and the
# Floating layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-polygon-segments-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sketch-polygon-segments.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$WORK}
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-polygon-segments.mitcad-ui
"$CLI" run "$here/ui-scripts/sketch-polygon-segments.json" --save "$WORK/polygon-segments.mitcad" || exit 1
ui_start_display

# One run of the input script in a layout (its arguments: the app's, before
# the design), and what it should have logged.
run_layout() {
  local layout=$1
  shift
  cp "$WORK/polygon-segments.mitcad" "$WORK/polygon-segments-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$WORK/polygon-segments-$layout.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch polygon segments driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log ' on c12:p13-p14' "$layout: Horizontal/Vertical takes a Degree 1 spline's span"
  ui_expect_log ' on c5:p1-p2, c5:p3-p4' "$layout: Equal takes two spans"
  ui_expect_log ' segment_length d' "$layout: Sketch Dimension takes a span's length"
  ui_expect_log ' segment_angle' "$layout: Sketch Dimension takes a driven angle of two spans"
  ui_expect_log 'Perpendicular pick c12 swapped for c12:p14-p15 lying on it' \
    "$layout: a second click on a Degree 1 spline takes the span lying there"
  ui_expect_log 'Perpendicular pick c12:p14-p15 swapped for c12 lying on it' \
    "$layout: a third click gives the spline back"
  ui_expect_log 'Added constraint perpendicular ' "$layout: Perpendicular takes the Degree 1 spline itself"
  ui_expect_log 'Added constraint segment_perpendicular ' "$layout: Perpendicular takes the span chosen on it"
  ui_expect_log ': Insert Point' "$layout: a double-click inserts a control point"
  ui_expect_log 'TestDriver: done' "$layout: the span picks, the model checks and the undo ran"
}

# Docked (ui_start_app's default there) in the Docked twin alone, Floating in
# the test's own run alone: neither uses anything of the other's (mitcad#7777).
if ui_layout_part docked; then
  run_layout docked
fi
if ui_layout_pass floating; then
  run_layout floating --chrome=floating
fi
ui_finish 'UI sketch control polygon segment dimensions and constraints'
