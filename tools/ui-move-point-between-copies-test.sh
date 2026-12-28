#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands app/browser app/framework
# check-all sources: app/OcctViewer.cpp core/model/src/features/moves.rs
# check-all sources: core/model/src/features/point_pattern.rs tools/cli
# Move/Copy Point to Point between copies of a component (mitcad#699),
# through the real UI: Part:1 10 mm and Part:2 50 mm along X, nothing in the
# root. Part:2 moved from a vertex of its block to the same vertex where
# Part:1 shows it: the preview puts Part:2 on Part:1, the file keeps each
# point's occurrence, an edit loads them back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-point-between-copies-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-move-point-between-copies.XXXXXX)
FILE=$WORK/copies.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# expect_file expression expected description: a Python expression on the
# saved project file (doc).
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$FILE" "$1") || ui_fail "$3: cannot read $FILE"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

save() {
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $FILE" "saved"
}

# Part:1 (O1, C1) 10 along X: Sketch1 (F1) 30 x 20, Extrude1 (F2) 10 up:
# F2.b0. Part:2 (O2) 50 along X. Nothing in the root.
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
cat > "$WORK/copies.json" << EOF
[
  {"cmd": "create_component", "name": "Part", "transform": {"translation": [10, 0, 0]}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "copy_occurrence", "occurrence": "Part:1", "transform": {"translation": [50, 0, 0]}}
]
EOF
"$CLI" run "$WORK/copies.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "top view (search)"              ui_command "Top View"
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Body F2.b0 in O2 at " "Part:2's block shown"
ui_mark
ui_step "select Part:2 in the browser"   ui_click_logged "Browser Root/Part:2"
ui_expect_new "Browser selected: Root/Part:2" "Part:2 selected"
ui_step "move (M)"                       ui_key m
ui_expect_new "Command Move/Copy started" "Move/Copy started"
ui_expect_new "Panel Move/Copy choices: move_type=components" "Part:2 moves as a component"
ui_step "Point to Point"                 ui_choose "Panel Move/Copy input type" 3
ui_expect_new "Move/Copy: Move Type = Point to Point" "Point to Point"
ui_step "Origin Point"                   ui_click_logged "Panel Move/Copy input from"
ui_expect_new "Pick places:" "the places of the picks logged"
ui_sync
# Where a click picks the vertices of Part's block ("<vertex> <x> <y>"),
# both copies: in the top view X points right, so of the two places of a
# vertex Part:2's is the one on the right.
start=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
places=$(tail -n +"$start" "$UI_LOG" |
  sed -n 's/^Pick vertex F2\.b0\/\(V{[^ ]*}\) at \([0-9]*\),\([0-9]*\)$/\1 \2 \3/p')
vertex=$(awk '{print $1}' <<< "$places" | LC_ALL=C sort | LC_ALL=C uniq -d | head -1)
[ -n "$vertex" ] || ui_fail "no vertex of Part's block can be picked in both copies: $places"
read -r left_x left_y <<< "$(awk -v v="$vertex" '$1 == v {print $2, $3}' <<< "$places" | sort -n | head -1)"
read -r right_x right_y <<< "$(awk -v v="$vertex" '$1 == v {print $2, $3}' <<< "$places" | sort -n | tail -1)"
[ "$right_x" -gt "$left_x" ] || ui_fail "the two places of $vertex are not side by side"
echo "ok   $vertex at $left_x,$left_y (Part:1) and $right_x,$right_y (Part:2)"
ui_mark
ui_step "pick it where Part:2 shows it"  xdotool mousemove $((X + right_x * UI_SCALE)) $((Y + right_y * UI_SCALE)) click 1
ui_expect_new "Move/Copy Origin Point: 1 vertex [vertex $vertex of F2.b0 in O2]" "the origin picked in Part:2"
ui_step "Target Point"                   ui_click_logged "Panel Move/Copy input to"
ui_step "pick it where Part:1 shows it"  xdotool mousemove $((X + left_x * UI_SCALE)) $((Y + left_y * UI_SCALE)) click 1
ui_expect_new "Move/Copy Target Point: 1 vertex [vertex $vertex of F2.b0 in O1]" "the target picked in Part:1"
ui_expect_new "Preview Move/Copy: ok" "previewed"
ui_expect_new "Preview Move/Copy moves O2" "the preview moves Part:2"
# From 50 mm to 10 mm along X: onto Part:1.
ui_expect_new "F2.b0 in O2 at 10,0,0" "Part:2 previewed on Part:1"
ui_mark
ui_step "OK (Enter)"                     ui_key Return
ui_expect_new "Moved 1 components (Point to Point)" "Part:2 moved"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
save
expect_file '[(f["transform"].get("from_occurrence"), f["transform"].get("to_occurrence")) for f in doc["features"] if f["type"] == "move_occurrence"]' \
  "[('O2', 'O1')]" "each point kept with its occurrence"
ui_mark
ui_step "double-click Move1"             ui_double_click_logged "Timeline Move1"
ui_expect_new "Editing F3 with Move/Copy" "editing the move"
ui_expect_new "Move/Copy Origin Point: 1 vertex [vertex $vertex of F2.b0 in O2]" "the origin back in Part:2"
ui_expect_new "Move/Copy Target Point: 1 vertex [vertex $vertex of F2.b0 in O1]" "the target back in Part:1"
ui_expect_new "Preview Move/Copy: ok" "previewed again"
ui_step "cancel (Esc)"                   ui_key Escape
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"

ui_finish "UI move point to point between copies test"
