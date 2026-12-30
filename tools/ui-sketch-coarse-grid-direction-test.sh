#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/DrawTools.cpp app/sketch/PointerDirection.cpp app/sketch/SketchSnap.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-coarse-grid-direction.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-coarse-grid-direction.json
# Horizontal and vertical inferred zoomed out with Grid on (mitcad#5638,
# GitHub mitcad/Mitcad#1774) through the real UI, the input script
# tools/ui-scripts/sketch-coarse-grid-direction.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-coarse-grid-direction.json): at
# a 50 mm grid step, a Line, a Midpoint Line and a Center to Center Slot
# started on a point off the grid, the pointer 3 px off level or plumb,
# show the Horizontal or Vertical symbol, end level or plumb with the
# start and keep the grid's coordinate along the direction.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-coarse-grid-direction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-sketch-coarse-grid-direction
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-coarse-grid-direction.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-coarse-grid-direction.json" --save "$work/directions.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/directions.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'coarse grid direction driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch tool glyph: horizontal' 'the Horizontal symbol shown near level on a coarse grid'
ui_expect_log 'Sketch tool glyph: vertical' 'the Vertical symbol shown near plumb on a coarse grid'
ui_expect_log 'to (100, 25) (horizontal)' 'a line near level ends level, its x on the grid'
ui_expect_log 'to (-75, 100) (vertical)' 'a line near plumb ends plumb, its y on the grid'
ui_expect_log 'about (140, -75) (horizontal)' 'a midpoint line near level is horizontal'
ui_expect_log 'Constraint added automatically: vertical' 'a slot drawn near plumb is vertical'
ui_expect_log 'TestDriver: done' 'directions inferred at the pointer on a coarse grid'
ui_finish 'UI sketch coarse grid direction'
