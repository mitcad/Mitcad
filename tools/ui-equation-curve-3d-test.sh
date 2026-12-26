#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/browser app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/equation_curve.rs core/model/src/document/equation_curves.rs
# check-all sources: core/model/src/features/intersection_curve.rs tools/cli core/model core/model-commands core/model-leaves core/model-cam
# 3D Equation Curve (mitcad#3222) through the real UI, in a design with the
# parameters r = 10 mm, p = 5 mm, n = 6 and w = 2*PI (a turn in radians):
#   - its panel: x(t) = r*cos(w*t), y(t) = r*sin(w*t),
#     z(t) = p*(t - 1), t from 1 to n + 1: previewed from (10, 0, 0) up to
#     (10, 0, 30); z(t) typed again as 2*p*(t - 1), the preview follows it
#     up to (10, 0, 60). A formula field lists the names that match while
#     a name is typed: no typed text ends in a name (the list, still open,
#     would take the click meant for the next field). Typing while the
#     model computes is what the test checks too: an edit queued then ran
#     after a later one and put the older text back (PI kept as P, a
#     closing bracket lost) until text fields' edits waited one per field
#     (mitcad#3222);
#   - added, drawn and listed under Construction;
#   - a 2 mm Pipe along it, picked on the timeline: pi 1^2 times the helix's
#     length 6 sqrt((20 pi)^2 + 10^2); the design has no sketch and no body,
#     the curve alone enables Pipe;
#   - the design file keeps its formulas and range as typed;
#   - it opens again in its panel.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-equation-curve-3d-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-equation-curve-3d.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
# The pipe's volume: pi 1^2 * 6 sqrt((20 pi)^2 + 10^2).
PIPE=1199.258723851345
# expect_file file 'python expression of doc' expected what
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$1" "$2") || ui_fail "$4: cannot read $1"
  [ "$actual" = "$3" ] || ui_fail "$4: $2 is '$actual', expected '$3'"
  echo "ok   $4"
}
# expect_curve what from to: the last preview curve logged since the mark
# runs from `from` to `to` (each "x.xxx, y.yyy, z.zzz").
expect_curve() {
  ui_expect_new "Preview curve: " "$1: a preview curve logged"
  local curve
  curve=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Preview curve: " | tail -1 | sed 's/.*Preview curve: //')
  echo "$curve" | grep -qF "from ($2) to ($3)" || ui_fail "$1: the preview curve is '$curve'"
  echo "ok   $1: $curve"
}
# start_command name: runs the command through the search and waits until
# it has started. A command that is disabled is not run: the search runs
# the best enabled match instead (Pipe, disabled in a design of a curve
# alone before mitcad#3222, gave Perspective with Orthographic Faces), so
# a failure names what ran.
start_command() {
  local from
  from=$(wc -l < "$UI_LOG")
  ui_command "$1"
  for _ in $(seq 1 30); do
    if grep -qF -- "Command $1 started" < <(tail -n +$((from + 1)) "$UI_LOG"); then
      echo "ok   $1 started"
      return 0
    fi
    sleep 0.2
  done
  ui_fail "the command search did not start $1: $(tail -n +$((from + 1)) "$UI_LOG" | grep -F "Command search chose" | tail -1)"
}

cat > "$WORK/design.json" << EOF
[
  {"cmd": "add_parameter", "name": "r", "expression": "10 mm"},
  {"cmd": "add_parameter", "name": "p", "expression": "5 mm"},
  {"cmd": "add_parameter", "name": "n", "expression": "6"},
  {"cmd": "add_parameter", "name": "w", "expression": "2*PI"}
]
EOF
"$CLI" run "$WORK/design.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$WORK/design.mitcad"

echo "--- 3D Equation Curve: a helix of the parameters"
ui_mark
ui_step "3d equation curve (search)"       start_command "3D Equation Curve"
ui_step "x(t)"                             ui_type_in "Panel 3D Equation Curve input x" "r*cos(w*t)"
ui_step "y(t)"                             ui_type_in "Panel 3D Equation Curve input y" "r*sin(w*t)"
ui_step "z(t)"                             ui_type_in "Panel 3D Equation Curve input z" "p*(t - 1)"
ui_step "t from 1"                         ui_type_in "Panel 3D Equation Curve input start_t" "1"
ui_step "to n + 1"                         ui_type_in "Panel 3D Equation Curve input end_t" "n + 1"
ui_expect_new "Preview 3D Equation Curve: ok" "previewed"
expect_curve "six turns of pitch 5" "10.000, 0.000, 0.000" "10.000, 0.000, 30.000"

echo "--- The preview follows the formula as it is typed"
ui_mark
ui_step "z(t) = 2*p*(t - 1)"               ui_type_in "Panel 3D Equation Curve input z" "2*p*(t - 1)"
ui_expect_new "Preview 3D Equation Curve: ok" "previewed again"
expect_curve "six turns of pitch 10" "10.000, 0.000, 0.000" "10.000, 0.000, 60.000"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added 3D equation curve, x(t) = r*cos(w*t), y(t) = r*sin(w*t), z(t) = 2*p*(t - 1), t from 1 to " \
  "the curve added"
ui_expect_new "Construction shown: EquationCurve1" "the curve drawn in the view"
ui_step "the curve in the Browser"         ui_browser_reveal "Browser Root/Construction/EquationCurve1"
ui_place_valid "Browser Root/Construction/EquationCurve1" || ui_fail "EquationCurve1 is not under Construction"
echo "ok   listed under Construction"

echo "--- Pipe along it, picked on the timeline"
ui_mark
ui_step "pipe (search)"                    start_command "Pipe"
ui_step "section size 2"                   ui_type_in "Panel Pipe input size" "2"
ui_step "the path input"                   ui_click_logged "Panel Pipe input path"
ui_step "pick EquationCurve1"              ui_click_logged "Timeline EquationCurve1"
ui_expect_new "Pipe Path: 1 feature [feature F1]" "the equation curve picked as the path"
ui_expect_new "Preview Pipe: ok" "previewed"
ui_step "OK (Enter)"                       ui_key Return
ui_expect_volume "New body .* (F2.b0): volume \([0-9.]*\) mm3" "$PIPE" "a 2 mm pipe along the curve" 2e-3

echo "--- The design file keeps its formulas and range"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $WORK/design.mitcad" "saved"
expect_file "$WORK/design.mitcad" \
  '[(f["x"], f["y"], f["z"], f["start"], f["end"].replace(" ", ""), "frame" in f) for f in doc["features"] if f["type"] == "equation_curve"]' \
  "[('r*cos(w*t)', 'r*sin(w*t)', '2*p*(t - 1)', '1', 'n+1', False)]" "the curve's formulas and range"

echo "--- It opens again in its panel"
ui_mark
ui_step "double-click EquationCurve1"      ui_double_click_logged "Timeline EquationCurve1"
ui_expect_new "Editing F1 with 3D Equation Curve" "editing EquationCurve1"
ui_expect_new "Preview 3D Equation Curve: ok" "previewed as it is"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command 3D Equation Curve cancelled" "nothing changed"

echo "PASS: 3D equation curve"
