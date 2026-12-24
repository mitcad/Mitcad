#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/MainWindowMeasureHistory.cpp app/commands/MeasureHistory.cpp tools/cli
# check-all sources: tools/ui-scripts/measure-edge-total.mitcad-ui tools/ui-scripts/measure-edge-total.json
# Measure's several edges or sketch curves in Selection 1 (mitcad#4419,
# GitHub mitcad/Mitcad#1528) through the real UI: the input script
# tools/ui-scripts/measure-edge-total.mitcad-ui on the design mitcad-cli
# makes of tools/ui-scripts/measure-edge-total.json. Ctrl + click adds
# three top edges of a box (Total length 100 mm in the panel, the view's
# label and the history, the row lighting all three), a fourth on a picked
# edge takes it out, a plain click is a single pick and the next one
# Selection 2 as before; an arc, a spline and a straight edge added up by
# their own lengths (checked here from the logged values); three sketch
# lines with Sketch Curves and Points.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measure-edge-total-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-measure-edge-total
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measure-edge-total.mitcad-ui
"$cli" run "$here/ui-scripts/measure-edge-total.json" --save "$work/edges.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/edges.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Measure edge total driver timed out'
wait "$UI_RUNNER" ||
  ui_fail "the Measure edge total driver failed: $(grep -E 'TestDriver|^Panel Measure result|^Measure Selection' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'Ctrl + click adds and takes out edges and sketch curves, their Total length'
# The arc (a half circle of radius 10) and the spline by their own lengths:
# the two edges' Total length is the arc's plus the spline's Length, the
# three edges' 20 mm more (each value shown to 0.001 mm).
spline=$(grep -E '^Panel Measure result Selection 1: spline edge: Length = ' "$UI_LOG" | tail -1 |
  sed -E 's/.*Length = ([0-9.]+) mm.*/\1/')
two=$(grep -E '^Panel Measure result Selection 1: 2 edges: Total length = ' "$UI_LOG" | tail -1 |
  sed -E 's/.*Total length = ([0-9.]+) mm.*/\1/')
three=$(grep -E '^Panel Measure result Selection 1: 3 edges: Total length = ' "$UI_LOG" | tail -1 |
  sed -E 's/.*Total length = ([0-9.]+) mm.*/\1/')
[ -n "$spline" ] && [ -n "$two" ] && [ -n "$three" ] ||
  ui_fail "the spline's Length or the Total lengths are not logged (spline '$spline', two '$two', three '$three')"
awk -v s="$spline" -v t2="$two" -v t3="$three" 'BEGIN {
  a = 3.14159265358979 * 10
  d2 = t2 - (a + s); if (d2 < 0) d2 = -d2
  d3 = t3 - (t2 + 20); if (d3 < 0) d3 = -d3
  exit !(d2 <= 0.0015 && d3 <= 0.0015)
}' || ui_fail "the Total lengths do not add up: arc 31.416 + spline $spline = $two? $two + 20 = $three?"
echo "Arc 31.416 mm + spline $spline mm = $two mm; + 20 mm = $three mm"
ui_finish 'UI Measure Total length of several edges'
