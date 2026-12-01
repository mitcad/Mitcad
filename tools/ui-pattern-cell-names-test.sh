#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PatternCommands.cpp app/commands/PatternOptions.cpp
# check-all sources: core/model/src/features/pattern.rs core/model/src/document.rs tools/cli
# A pattern the Rectangular Pattern command adds names the copies of its
# grid by their cells (mitcad#2815), so that a pocket on one copy stays on
# that copy when the counts change in the panel. On a plate of 4 x 3 cells
# of 42 mm, 8 mm thick (Extrude1, F2), with a 32 x 32 socket 5 mm deep cut
# into its top in the first cell (Sketch2, F3; Extrude2, F4):
#   - Rectangular Pattern of Extrude2, picked in the timeline: 3 along X and
#     2 along Y, 42 mm apart (RectangularPattern1, F5); saved: its
#     definition asks for `cell_names`, and copy (2, 1)'s floor is
#     F5:copy2.1(…);
#   - mitcad-cli: a hole of 10 mm 2 mm deep in that floor, at (105, 63)
#     (Sketch3, F6; Extrude3, F7);
#   - opened again, the pattern edited in its panel to 4 x 3; saved: the
#     sketch and the hole are fine, the hole's side and copy (2, 1)'s floor
#     are there, and the plate holds 12 sockets and the hole.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pattern-cell-names-test.sh [screenshot.png]

source "$(dirname "$0")/ui-test-lib.sh"

SHOT=${1:-}
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-pattern-cell-names.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
RECT='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
FLOOR="F5:copy2.1(F4:end($RECT))"

cat > "$WORK/plate.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 168, "height": 126},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 8}, "operation": "new_body"}},
  {"cmd": "sketch.create", "plane": {"face": "F2:end($RECT)", "body": "F2.b0"}},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [5, 5], "width": 32, "height": 32},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "$RECT"}],
    "extent": {"type": "distance", "distance": 5}, "flip": true, "operation": "cut"}}
]
EOF
"$CLI" run "$WORK/plate.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$WORK/plate.mitcad"
ui_step "fit (F6)"                         ui_key F6

echo "--- A 3 x 2 grid of the socket"
ui_mark
ui_step "rectangular pattern (search)"     ui_command "Rectangular Pattern"
ui_step "Features"                         ui_choose "Panel Rectangular Pattern input object_type" 1
ui_expect_new "Rectangular Pattern: Pattern Type = Features" "pattern of features"
ui_step "pick Extrude2 in the timeline"    ui_click_logged "Timeline Extrude2"
ui_expect_new "Rectangular Pattern Objects: 1 feature [feature F4]" "the socket's cut picked"
ui_step "the direction input"              ui_click_logged "Panel Rectangular Pattern input direction1"
# The axes from the browser's Origin rows: the plate's edges lie on the X
# and Y axes, so a click on an axis in the view can take the edge.
ui_pick_origin_row X
ui_expect_new "Rectangular Pattern Direction 1: 1 axis [axis x]" "X picked"
ui_step "quantity 3"                       ui_type_in "Panel Rectangular Pattern input quantity1" "3"
ui_step "spacing 42"                       ui_type_in "Panel Rectangular Pattern input distance1" "42"
ui_mark
ui_step "the second direction input"       ui_click_logged "Panel Rectangular Pattern input direction2"
ui_pick_origin_row Y
ui_expect_new "Rectangular Pattern Direction 2: 1 axis [axis y]" "Y picked"
ui_step "quantity 2"                       ui_type_in "Panel Rectangular Pattern input quantity2" "2"
ui_mark
ui_step "spacing 42"                       ui_type_in "Panel Rectangular Pattern input distance2" "42"
ui_expect_new "Preview Rectangular Pattern elements: 6" "3 x 2 elements in the preview" 30
ui_expect_new "Preview Rectangular Pattern: ok" "previewed" 30
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added Rectangular Pattern as F5" "RectangularPattern1 added" 30
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved " "saved" 30

echo "--- The copies named by their cells; a hole in copy (2, 1)'s floor"
cat > "$WORK/pocket.json" << EOF
[
  {"expect": {"query": {"query": "feature", "uid": "F5"}, "result": {"def": {"cell_names": true}}}},
  {"expect": {"body": "F2.b0", "has_face": "$FLOOR"}},
  {"cmd": "sketch.create", "plane": {"face": "$FLOOR", "body": "F2.b0"}},
  {"cmd": "sketch.add_circle", "sketch": "F6", "center": [105, 63], "diameter": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F6", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 2}, "flip": true, "operation": "cut"}},
  {"expect": {"feature": "F7", "status": "ok"}},
  {"expect": {"body": "F2.b0", "has_face": "F7:side(c1)"}}
]
EOF
"$CLI" run "$WORK/pocket.json" --open "$WORK/plate.mitcad" --save "$WORK/pocket.mitcad" > "$WORK/pocket.log" 2>&1 ||
  { cat "$WORK/pocket.log"; ui_fail "the hole in copy (2, 1)"; }
echo "ok   the pattern asks for cell names; the hole made in copy (2, 1)'s floor"

echo "--- The pattern edited to 4 x 3 in its panel"
ui_stop_app
ui_start_app --open "$WORK/pocket.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_mark
ui_step "double-click the pattern"         ui_double_click_logged "Timeline RectangularPattern1"
ui_expect_new "Editing F5 with Rectangular Pattern" "editing the pattern"
ui_step "quantity 4"                       ui_type_in "Panel Rectangular Pattern input quantity1" "4"
ui_mark
ui_step "quantity 3"                       ui_type_in "Panel Rectangular Pattern input quantity2" "3"
ui_expect_new "Preview Rectangular Pattern elements: 12" "4 x 3 elements in the preview" 30
ui_expect_new "Preview Rectangular Pattern: ok" "previewed" 30
[ -n "$SHOT" ] && ui_capture "$SHOT"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F5" "pattern edited" 30
ui_mark
ui_step "save (Ctrl+S)"                    ui_key ctrl+s
ui_expect_new "Saved " "saved" 30

# The plate less 12 sockets of 32 x 32 x 5 and the hole of 10 mm, 2 deep.
VOLUME=$(awk 'BEGIN { printf "%.6f", 168 * 126 * 8 - 12 * 32 * 32 * 5 - 3.14159265358979 * 25 * 2 }')
cat > "$WORK/check.json" << EOF
[
  {"expect": {"query": {"query": "feature", "uid": "F5"}, "result": {"def": {"cell_names": true}}}},
  {"expect": {"feature": "F6", "status": "ok"}},
  {"expect": {"feature": "F7", "status": "ok"}},
  {"expect": {"body": "F2.b0", "has_face": "$FLOOR"}},
  {"expect": {"body": "F2.b0", "has_face": "F5:copy3.2(F4:end($RECT))"}},
  {"expect": {"body": "F2.b0", "has_face": "F7:side(c1)", "volume": $VOLUME}}
]
EOF
"$CLI" run "$WORK/check.json" --open "$WORK/pocket.mitcad" > "$WORK/check.log" 2>&1 ||
  { cat "$WORK/check.log"; ui_fail "the edited design"; }
echo "ok   4 x 3: the hole stays in copy (2, 1), the new row's copies named by their cells"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI pattern cell names test"
