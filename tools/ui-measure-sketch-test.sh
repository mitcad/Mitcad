#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasureHistory.cpp app/MainWindowMeasureHistory.cpp
# check-all sources: app/framework/MeasureCurves.cpp app/framework/MeasureReadout.cpp app/framework/ResultRows.cpp
# check-all sources: app/framework/CommandSession.cpp core/model-api/src/curvature_comb.rs core/model-leaves/src/curvature_comb.rs
# check-all sources: tools/ui-scripts/measure-sketch.mitcad-ui tools/ui-scripts/measure-sketch.json tools/cli
# Measure's sketch curves, chains and coordinates (mitcad#3702, GitHub
# mitcad/Mitcad#1227) through the real UI: the input script
# tools/ui-scripts/measure-sketch.mitcad-ui on the tilted 2D sketch and the
# 3D sketch mitcad-cli makes of tools/ui-scripts/measure-sketch.json. A
# line's Start, End, Direction and Angle, an arc's Sweep angle, an
# ellipse's radii, the splines' ends, end directions and Smallest radius
# of curvature, Center distance of circles and arcs in both orders, an
# open chain and a loop with the chain's curves painted from its header,
# the 3D sketch's spline and chain, Design and Sketch coordinates with the
# components along the sketch's axes, a History row restoring Sketch, and
# a pick while the sketch is edited.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-sketch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-measure-sketch
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-sketch.mitcad-ui
"$cli" run "$here/ui-scripts/measure-sketch.json" --save "$work/sketches.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sketches.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Measure sketch driver timed out'
wait "$UI_RUNNER" ||
  ui_fail "the Measure sketch driver failed: $(grep -E 'TestDriver|^Panel Measure result' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'sketch curves, chains, Center distance and Design or Sketch coordinates'
ui_finish 'UI Measure of sketch curves'
