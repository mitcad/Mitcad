#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/SketchCommands.cpp app/sketch/SketchModel.cpp
# check-all sources: app/framework/ParameterSuggest.cpp core/sketch/src/equation.rs core/model/src/features/equation_curve.rs
# check-all sources: core/model/src/document/copy.rs core/model/src/document/equation_curves.rs tools/cli
# check-all sources: tools/ui-scripts/equation-curve-units.mitcad-ui
# Equation curves copied from a millimetre design into an inch design
# (mitcad#6908), edited there through the real UI
# (tools/ui-scripts/equation-curve-units.mitcad-ui): the panels of the 3D
# Equation Curve and of the sketch's show the range with its own unit, the
# previews keep the size, and the file saved after OK still names the units
# that the formulas are read in.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-equation-curve-units-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The same folder each time, its files written again.
WORK=$ROOT/build/ui-equation-curve-units
mkdir -p "$WORK"
ui_clear_design_locks "$WORK"
trap ui_cleanup EXIT

# The numbers of the ranges and of y = x^2 / 20 have no units. The sketch
# curve's tolerance leaves it on the fewest points, 8.
cat > "$WORK/part.json" << 'JSON'
[
  {"cmd": "sketch.create", "plane": "xy"},
  {"cmd": "sketch.equation_curve", "sketch": "F1", "y": "x^2 / 20", "start": "0", "end": "10",
   "tolerance": 0.05},
  {"cmd": "add_feature", "def": {"type": "equation_curve", "x": "t", "y": "0", "z": "5 * t / (10 mm)",
   "start": "0", "end": "10", "variable_unit": "length"}}
]
JSON
cat > "$WORK/design.json" << JSON
[
  {"cmd": "set_units", "length": "in"},
  {"cmd": "insert_component", "path": "$WORK/part.mitcad", "link": false}
]
JSON
for name in part design; do
  "$CLI" run "$WORK/$name.json" --save "$WORK/$name.mitcad" > "$WORK/cli.log" 2>&1 || {
    cat "$WORK/cli.log" >&2
    ui_fail "mitcad-cli $name"
  }
done

export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/equation-curve-units.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/design.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the driver timed out'
wait "$UI_RUNNER" || {
  tail -n 60 "$UI_LOG" >&2
  ui_fail 'the driver failed'
}
ui_expect_log 'TestDriver: done' 'both copied curves edited in their panels'

# What the file has: each curve's formula, its range and its units.
curves=$(python3 -c '
import json, sys
design = json.load(open(sys.argv[1], encoding="utf-8"))
for feature in design["features"]:
    curves = feature["equations"] if feature["type"] == "sketch" else [feature]
    for curve in curves:
        units = curve["expression_units"]
        formula = curve["z"] if "z" in curve else curve["y"]
        print(formula, curve["start"], curve["end"], units["length"], units["angle"], sep=" | ")
' "$WORK/design.mitcad") || ui_fail 'the saved design has no curves with units'
expected='x^2 / 20 + 1 | 0 mm | 10 mm | mm | deg
6 * t / (10 mm) | 0 mm | 10 mm | mm | deg'
[ "$curves" = "$expected" ] || ui_fail "the saved curves are: $curves"
echo 'ok   the saved curves keep their units'
ui_finish 'UI equation curves copied into an inch design keep their size when edited'
