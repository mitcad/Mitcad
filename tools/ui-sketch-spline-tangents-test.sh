#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch core/sketch/src/spline_tangents.rs core/solver
# check-all sources: core/model-api/src/sketch.rs tools/cli
# Tangent handles of planar fit point splines (mitcad#2627), through the
# real UI, on a design mitcad-cli makes: Sketch1 (F1) on XY with a fitted
# spline c1 through p2 (-30, -20), p3 (0, 10) and p4 (30, -20), and two
# points that widen the fitted view.
#   1. Fit Point Spline: a click places a point with an automatic tangent;
#      a drag from where a point is placed sets that point's tangent (the
#      tool logs it), and the spline is made with it.
#   2. The spline c1 selected shows its handles: a drag of the middle
#      point's tip after it, and of the end's tip before it, sets their
#      tangents; the fit points stay.
#   3. Saved, the file has the spline's own tangents.
#
# The natural cubic through c1's points (chord-length parameters, chord
# h = 30 sqrt 2): halfway along its first stretch at (-15, 0.625); at p3
# its tangent dC/ds is (0.707, 0), so p3's tip after it is at (10, 10).
# Once that tip is at (10, 20), p3's own tangent is 3 (10, 10) / h =
# (0.707, 0.707), and the stretch on to p4's natural end has at p4 the
# tangent m with m3 + 2 m = 3 (p4 - p3) / h: (0.707, -1.414), so p4's tip
# before it is at p4 - m h / 3 = (20, 0).
#
# Runs headless on Xvfb (see ui-test-lib.sh). With a file name, saves a
# screenshot of the selected spline with its handles (step 2).
# Usage: tools/ui-sketch-spline-tangents-test.sh [shot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-sketch-spline-tangents.XXXXXX)
FILE=$WORK/tangents.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.spline", "sketch": "F1", "points": [[-30, -20], [0, 10], [30, -20]]},
  {"cmd": "sketch.add_point", "sketch": "F1", "at": [-60, 60]},
  {"cmd": "sketch.add_point", "sketch": "F1", "at": [60, 60]}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Timeline Sketch1 at" "the timeline is logged"
ui_step "edit Sketch1 (double-click)"    ui_double_click_logged "Timeline Sketch1"
ui_expect_log "Editing sketch F1 (Sketch1)" "Sketch1 is edited"
ui_step "fit (F6)"                       ui_key F6
ui_sync

echo "--- Fit Point Spline: a drag sets the tangent of the point it places"
ui_mark
ui_step "spline (search)"                ui_command "Fit Point Spline"
ui_step "spline: 1 (click)"              ui_sketch_click -40 30
ui_step "spline: 2 (drag its tangent)"   ui_sketch_drag -10 40 0 40
ui_expect_new "Fit Point Spline: dragging the tangent of point 2" "the drag from the second point drags its tangent"
ui_expect_new "Fit Point Spline: tangent of point 2 set along (" "the tangent was set at the release"
ui_step "spline: 3 (click)"              ui_sketch_click 20 30
ui_step "spline: 4 (click)"              ui_sketch_click 40 45
ui_step "finish (Enter)"                 ui_key Return
ui_expect_new "through 4 points" "the spline was made through its four points"
grep -q "Sketch command sketch.spline refused" "$UI_LOG" && ui_fail "the spline was refused"
ui_step "end the tool (Esc)"             ui_key Escape

echo "--- Handles of the selected spline"
ui_mark
ui_step "select c1"                      ui_sketch_click -15 0.625
ui_expect_new "Selected: 1 sketch curve" "the spline selected"
ui_sync
if [ -n "$SHOT" ]; then
  ui_capture "$SHOT"
  echo "note: screenshot $SHOT"
fi
ui_mark
ui_step "drag p3's tip after it"         ui_sketch_drag 10 10 10 20
ui_expect_new "Dragged the tangent handle of c1 at p3 to (" "the middle point's handle was dragged"
grep -q "Dragged c1 to" "$UI_LOG" && ui_fail "the drag moved the spline instead of its handle"
ui_mark
ui_step "drag p4's tip before it"        ui_sketch_drag 20 0 20 -10
ui_expect_new "Dragged the tangent handle of c1 at p4 to (" "the end's handle was dragged"
ui_mark
# Inside the fitted view (y -20 to 60), off the curves, handles and axes.
ui_step "click where nothing is"         ui_sketch_click 50 15
ui_expect_new "Selected: nothing" "the selection cleared"
ui_mark
ui_step "finish sketch (Ctrl+Enter)"     ui_key ctrl+Return
ui_expect_new "Sketch finished" "sketch finished"

ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
grep -qE '"tangents": ?\[' "$FILE" || ui_fail "the saved splines have no tangents of their own"
echo "ok   the saved splines have their own tangents"
[ "$(grep -oE '"tangent": ?\[' "$FILE" | wc -l)" -ge 3 ] ||
  ui_fail "the saved file does not have the three tangents set"
echo "ok   the three tangents set are saved"

ui_finish "UI sketch spline tangents test"
