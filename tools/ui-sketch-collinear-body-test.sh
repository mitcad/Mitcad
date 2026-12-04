#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/commands/SketchCommands.cpp tools/cli
# check-all sources: core/model/src/document/plane_geometry.rs
# Collinear with a straight body edge out of the sketch plane (mitcad#3237,
# GitHub #1015), through the real UI: a 20 cube stands on the top face of a
# 50 cube, and Sketch3 on the small cube's top face has a rectangle whose
# bottom side is fixed (its top side free to move up or down) and a free
# slanted line. The large cube's top back edge, 20 below the sketch, is
# seen past the small cube.
#   - Collinear (Shift+L): a corner of the large cube, which projects to a
#     point, is refused as a line.
#   - The rectangle's top side, then Esc: nothing projected.
#   - The top side and the back edge: the edge projected (linked) and the
#     side put on it, in one step; the free line and the same edge: the
#     projection reused. Undo takes them back, the projection with the
#     first.
#   - The top side and the edge selected, then Shift+L: the same, from the
#     selection.
#   - The saved design has one linked projection and one Collinear; the
#     large cube made 60 deep, the rectangle's top side follows its edge.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-collinear-body-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-sketch-collinear-body.XXXXXX)
FILE=$WORK/cubes.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

REGION='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# Sketch1 (F1) 50 x 50 at the origin (its width k5, its height k6),
# Extrude1 (F2) 50 up: Body1 (F2.b0). Sketch2 (F3) on its top face (the
# sketch's x and y are the design's), 20 x 20 at (15, 15), Extrude2 (F4) 20
# up: Body2 (F4.b0), the small cube. Sketch3 (F5) on the small cube's top
# face, 70 up: a rectangle from (18, 18) to (32, 32) (c1 its bottom side,
# fixed; c3 its top side) and a free line from (20, 40) to (30, 41).
cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 50, "height": 50},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$REGION"}],
    "extent": {"type": "distance", "distance": 50}, "operation": "new_body"}},
  {"cmd": "sketch.create", "plane": {"face": "F2:end($REGION)", "body": "F2.b0"}},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [15, 15], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$REGION"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "sketch.create", "plane": {"face": "F4:end($REGION)", "body": "F4.b0"}},
  {"cmd": "sketch.rectangle", "sketch": "F5", "mode": "two_point", "a": [18, 18], "b": [32, 32]},
  {"cmd": "sketch.set_fixed", "sketch": "F5", "entities": ["c1"], "fixed": true},
  {"cmd": "sketch.add_line", "sketch": "F5", "start": [20, 40], "end": [30, 41]}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# double_click_at x y: a double click at a screen position.
double_click_at() { xdotool mousemove "$1" "$2" click --repeat 2 --delay 90 1; }

# since_mark "text": whether a line logged after the mark has the text.
since_mark() { tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | grep -qF -- "$1"; }

# ctrl_sketch_click x y: a click at a sketch point (mm) with Ctrl held,
# adding to the selection.
ctrl_sketch_click() {
  xdotool keydown ctrl
  ui_sketch_click "$1" "$2"
  xdotool keyup ctrl
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Timeline Sketch3 at" "Sketch3 in the timeline"

echo "--- Sketch3 on the small cube's top face"
read -r tx ty <<< "$(ui_logged_at "Timeline Sketch3")"
ui_mark
ui_step "double-click Sketch3"           double_click_at "$tx" "$ty"
ui_expect_new "Editing sketch F5 (Sketch3)" "Sketch3 edited"
ui_step "fit (F6)"                       ui_key F6
ui_sync
ui_expect_log "Sketch Sketch3: 5 DOF" "the rectangle's top side and the line free"
ui_expect_log "Sketch Sketch3: 0 linked projection(s)" "nothing projected yet"

echo "--- Collinear: the edges out of the plane are read"
ui_mark
ui_step "collinear (Shift+L)"            ui_key shift+l
ui_expect_new "Sketch tool Collinear" "Collinear active"
# Over the large cube's top back edge, 20 below the sketch: the tool reads
# the edges out of the plane off the UI thread and looks again.
ui_step "point at the back edge"         xdotool mousemove $(ui_sketch_at 8 50)
ui_expect_new "Sketch body geometry out of the plane:" "the edges out of the plane read"

echo "--- A corner of the large cube projects to a point: refused"
ui_mark
ui_step "click the corner (50, 0)"       ui_sketch_click 50 0
ui_expect_new "Collinear pick body:" "the corner refused as a line"
ui_sync
since_mark "Projected the body" && ui_fail "the corner was projected"
echo "ok   nothing projected"

echo "--- Esc after the first pick changes nothing"
ui_mark
ui_step "pick the top side"              ui_sketch_click 25 32
ui_step "Esc"                            ui_key Escape
ui_sync
since_mark "Projected the body" && ui_fail "a pick projected something"
since_mark "Added constraint" && ui_fail "a constraint added"
echo "ok   nothing projected"

echo "--- The top side onto the back edge: one undo step"
ui_mark
# The top side was clicked at the same place a moment ago: a press within
# Qt's double-click interval would be the second press of a double-click,
# which Collinear does not take as a pick (the edge would then be the first
# pick). The press waits that long.
read -r sx sy <<< "$(ui_sketch_at 25 32)"
ui_apart "$sx" "$sy"
ui_step "pick the top side"              ui_sketch_click 25 32
ui_step "pick the back edge"             ui_sketch_click 8 50
ui_expect_new "Collinear picked the body edge E{" "the edge out of the plane picked"
ui_expect_new "out of the plane: projected as a line" "taken as the line it projects to"
ui_expect_new "Projected the body edge E{" "the edge projected when the constraint is added"
ui_expect_new "Added constraint collinear k" "the side on the projected edge"
ui_expect_new "Sketch Sketch3: 4 DOF" "the top side held"
ui_expect_new "Sketch Sketch3: 1 linked projection(s)" "one linked projection"
since_mark "not added" && ui_fail "the constraint was refused"
[ -n "$SHOT" ] && ui_capture "$SHOT"

echo "--- The free line onto the same edge: the projection reused"
ui_mark
ui_step "pick the free line"             ui_sketch_click 25 40.5
ui_step "pick the back edge"             ui_sketch_click 12 50
ui_expect_new "Added constraint collinear k" "the line on the projected edge"
ui_expect_new "Sketch Sketch3: 2 DOF" "the line held"
since_mark "Projected the body" && ui_fail "the edge was projected a second time"
since_mark "Sketch Sketch3: 2 linked projection(s)" && ui_fail "a second projection"
echo "ok   still one projection"
ui_step "end the tool (Esc)"             ui_key Escape

echo "--- Undo: the constraints, the projection with the first"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Add Constraint to Sketch3" "the line's Collinear undone"
ui_expect_new "Sketch Sketch3: 4 DOF" "the line free again"
ui_mark
ui_step "undo (Ctrl+Z)"                  ui_key ctrl+z
ui_expect_new "Undo: Add Constraint to Sketch3" "the side's Collinear undone"
ui_expect_new "Sketch Sketch3: 5 DOF" "the side free again"
ui_expect_new "Sketch Sketch3: 0 linked projection(s)" "the projection gone with it"

echo "--- The top side and the edge selected, then Shift+L"
ui_mark
ui_step "select the top side"            ui_sketch_click 25 32
ui_expect_new "Selected: 1 sketch curve" "the side selected"
ui_mark
ui_step "and the back edge (Ctrl)"       ctrl_sketch_click 8 50
ui_expect_new "1 edge" "the edge 20 below the sketch added to the selection"
ui_mark
ui_step "collinear (Shift+L)"            ui_key shift+l
ui_expect_new "Projected the body edge E{" "the selected edge projected"
ui_expect_new "Added constraint collinear k" "the side on it"
ui_expect_new "Sketch Sketch3: 4 DOF" "the top side held"
ui_expect_new "Sketch Sketch3: 1 linked projection(s)" "one linked projection"
since_mark "does not take the selection" && ui_fail "the selection was refused"
ui_mark
ui_step "finish sketch (Ctrl+Enter)"     ui_key ctrl+Return
ui_expect_new "Sketch finished" "Sketch3 finished"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"

echo "--- The saved design"
# expect_file python-expression description: a Python expression on
# Sketch3 (s) of the saved design is true.
expect_file() {
  python3 - "$FILE" "$1" << 'PY' || ui_fail "$2: $1"
import json, sys
doc = json.load(open(sys.argv[1]))
s = next(f for f in doc["features"] if f["uid"] == "F5")
projections = s.get("projections", [])
constraints = s.get("constraints", [])
sys.exit(0 if eval(sys.argv[2]) else 1)
PY
  echo "ok   $2"
}
expect_file 'len(projections) == 1 and projections[0].get("by_geometry") and projections[0].get("body") == "F2.b0"' \
  "one linked projection of the large cube"
expect_file 'projections[0]["source"].startswith("E{")' "of an edge"
expect_file 'sum(c.get("type") == "collinear" for c in constraints) == 1' "one Collinear"

# The design as the model evaluates it: the rectangle's right side (c2)
# from its fixed bottom (y = 18) to the top side on the back edge, 32; the
# large cube made 60 deep (Sketch1's height), the side follows: 42.
cat > "$WORK/check.json" << 'EOF2'
[
  {"cmd": "sketch.add_dimension", "sketch": "F5", "dimension": {"type": "length", "line": "c2"}, "driven": true},
  {"expect": {"query": {"query": "sketch", "uid": "F5"}, "result": {"dimensions": [{"measured": 32}]}}},
  {"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": "k6", "value": 60},
  {"expect": {"query": {"query": "sketch", "uid": "F5"}, "result": {"dimensions": [{"measured": 42}],
    "projections": [{"body": "F2.b0", "by_geometry": true}]}}}
]
EOF2
"$CLI" run "$WORK/check.json" --open "$FILE" > "$WORK/check.log" 2>&1 ||
  { cat "$WORK/check.log"; ui_fail "the top side does not follow the back edge"; }
echo "ok   the top side follows the back edge: 32, then 42 above the bottom"

ui_finish "UI sketch collinear body test"
