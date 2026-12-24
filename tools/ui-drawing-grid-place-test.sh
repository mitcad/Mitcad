#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings core/model-drawing/src/grid.rs core/model-api/src/drawing_spacing.rs
# check-all sources: core/model-api/src/drawings.rs tools/cli
# Snap to Grid while a new view is placed, for a viewing arrow's drag and
# Auxiliary View's edge hover (mitcad#5970, GitHub #1848) through the real
# UI, on a 40 x 30 x 20 block mitcad-cli makes:
#   - the front view placed with Snap to Grid off, then Snap to Grid
#     switched on from the ribbon;
#   - Base View: the pointer on the blank sheet shows where the click puts
#     the view (the view's preview, mitcad#5931, and its landing, its
#     place on the sheet's 5 mm grid);
#     the click draws the view with its box where the preview showed it;
#   - Projected View from the front view: the landing's place along its
#     parent on the grid, the view drawn where the preview showed it;
#   - Auxiliary View: the pointer on the front view's left side marks the
#     straight edge before the click, and off the view marks nothing, with
#     no status asking for a straight edge;
#   - Section View: its section's arrow dragged 6 mm along its leg moves
#     one 5 mm step (6 mm, not nearer 7.5: the drag's ends are whole
#     pixels, about 0.6 mm each at the sheet's fitted zoom).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-grid-place-test.sh

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-drawing-grid-place.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
FILE="$WORK/block.mitcad"
cat > "$WORK/block.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/block.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

sheet_at() { ui_sheet_at "$@"; }
sheet_move() { ui_sync; xdotool mousemove $(sheet_at "$1" "$2"); ui_sync; }
sheet_click() { ui_sync; xdotool mousemove $(sheet_at "$1" "$2") click 1; ui_sync; }
# sheet_drag_by "logged place" dx dy: a left drag from a logged place by
# that many sheet millimetres.
sheet_drag_by() {
  local fx fy tx ty i
  read -r fx fy <<< "$(ui_logged_at "$1")"
  read -r tx ty <<< "$(ui_sheet_from "$fx" "$fy" "$2" "$3")"
  ui_apart "$fx" "$fy"
  xdotool mousemove "$fx" "$fy" mousedown 1
  for i in 1 2 3 4 5 6 7 8; do
    xdotool mousemove $((fx + (tx - fx) * i / 8)) $((fy + (ty - fy) * i / 8))
    sleep 0.08
  done
  ui_sync
  xdotool mouseup 1
  ui_sync
}
no_refusal() {
  grep -q "Drawing command refused" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "a drawing command was refused"
  return 0
}
# since_mark: the log since the last ui_mark.
since_mark() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }
# landing: "px py cx cy" of the last "Drawing preview: view landing at
# px,py, box w x h about cx,cy" since the mark (the view's place and its
# box's middle, sheet mm).
landing() {
  since_mark | grep -o "view landing at [-0-9.]*,[-0-9.]*, box [0-9.]* x [0-9.]* about [-0-9.]*,[-0-9.]*" |
    tail -1 | awk '{ split($4, p, ","); split($NF, c, ","); print p[1], p[2], c[1], c[2] }'
}
# on_step v what: v on the 5 mm grid through 0, to the log's rounding, or fail.
on_step() {
  awk -v v="$1" 'BEGIN { k = v / 5; d = k - int(k + (k < 0 ? -0.5 : 0.5)); exit !(d * d < 4e-4) }' ||
    ui_fail "$2: $1 is not on the 5 mm grid"
  echo "ok   $2: $1"
}
# drawn_where_shown id cx cy: view id drawn with its box's middle at the
# sheet point cx, cy (within 3 pixels), or fail.
drawn_where_shown() {
  local at sx sy
  at=$(since_mark | grep -o "Drawing view $1 at [0-9]*,[0-9]*" | tail -1 | awk '{ split($NF, p, ","); print p[1], p[2] }')
  [ -n "$at" ] || ui_fail "view $1 was not drawn"
  read -r px py <<< "$at"
  px=$((X + px * UI_SCALE))
  py=$((Y + py * UI_SCALE))
  read -r sx sy <<< "$(sheet_at "$2" "$3")"
  [ $(((px - sx) * (px - sx) + (py - sy) * (py - sy))) -le 9 ] ||
    ui_fail "view $1 drawn about $px,$py, the preview showed $sx,$sy"
  echo "ok   view $1 drawn where the preview showed it"
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "block.mitcad" "the design opened"

echo "--- A drawing with the front view; Snap to Grid on"
ui_mark
ui_step "Create Drawing (search)"          ui_command "Create Drawing"
ui_expect_new "Create Drawing dialog opened" "its dialog asks for the sheet"
ui_focus_dialog '^Create Drawing$'
ui_step "Template: ISO (Alt+T, Home)"     ui_key alt+t Home
ui_step "OK: A3, landscape, first angle"   ui_key Return
ui_focus_main
ui_expect_new "Drawing opened: D1 Drawing1, sheet 1 of 1" "its sheet over the view"
ui_expect_new "Drawing sheet view " "the sheet placed"
ui_expect_new "Drawing tool: Base View" "Base View is on"
ui_mark
ui_step "click the sheet at 121.3, 118.7"  sheet_click 121.3 118.7
ui_expect_new "Drawing view 1 at" "the front view drawn"
ui_mark
ui_step "end the tool (Esc)"               ui_key Escape
ui_expect_new "Drawing tool: selection" "back to the selection"
ui_mark
ui_step "Sheet › Snap to Grid"             ui_ribbon_menu_choose "Snap to Grid" DRAWING/SHEET
ui_expect_new "Drawing Snap to Grid: on" "switched on"
no_refusal

echo "--- Base View: the preview lands where the click puts the view"
ui_mark
ui_step "Base View"                        ui_drawing_tool "Base View"
ui_expect_new "Drawing tool: Base View" "Base View is on"
ui_mark
ui_step "the pointer at 300.3, 190.6"      sheet_move 300.3 190.6
ui_expect_new "Drawing preview: view landing at" "the preview's landing shown"
read -r LX LY CX CY <<< "$(landing)"
[ -n "${CY:-}" ] || ui_fail "no landing logged"
on_step "$LX" "the landing's x"
on_step "$LY" "the landing's y"
ui_step "click there"                      sheet_click 300.3 190.6
ui_expect_new "Drawing view placed on the 5.00 mm grid" "placed on the grid"
ui_expect_new "Drawing view 2 at" "the view drawn"
no_refusal
drawn_where_shown 2 "$CX" "$CY"
ui_step "end the tool (Esc)"               ui_key Escape

echo "--- Projected View: along its parent on the grid"
ui_mark
ui_step "Projected View"                   ui_drawing_tool "Projected View"
ui_expect_new "Drawing tool: Projected View" "Projected View is on"
ui_step "click the front view"             sheet_click 121.3 118.7
ui_expect_new "Drawing projected views from view 1" "projected from the front view"
ui_mark
ui_step "the pointer at 221.7, 121.3"      sheet_move 221.7 121.3
ui_expect_new "Drawing preview: view landing at" "the preview's landing shown"
read -r LX LY CX CY <<< "$(landing)"
[ -n "${CY:-}" ] || ui_fail "no landing logged"
on_step "$LX" "the landing's x, along its parent"
ui_step "click there"                      sheet_click 221.7 121.3
ui_expect_new "Drawing view placed on the 5.00 mm grid" "placed on the grid"
ui_expect_new "Drawing view 3 at" "the view drawn"
no_refusal
drawn_where_shown 3 "$CX" "$CY"
ui_step "end the tool (Esc)"               ui_key Escape

echo "--- Auxiliary View: the straight edge under the pointer marked before the click"
ui_mark
ui_step "Auxiliary View"                   ui_drawing_tool "Auxiliary View"
ui_expect_new "Drawing tool: Auxiliary View" "Auxiliary View is on"
# The log from here on: the hover's status check below reads it (the
# tool's own hint, "Click a straight edge on a view, then ...", is not a
# status and comes before this).
HOVER_FROM=$(wc -l < "$UI_LOG")
# The front view spans 80 x 40 mm about where it was clicked: its left
# side at x 81.3.
ui_step "the pointer on its left side"     sheet_move 81.3 118.7
ui_expect_new "Drawing hover: line at" "the edge marked"
ui_mark
ui_step "the pointer off the views"        sheet_move 60.3 60.7
ui_expect_new "Drawing hover: nothing at" "nothing marked off the views"
# The status line the first click's miss shows: logged as
# "Status <level>: Click a straight edge" (and its warning line).
grep -qE "(^|: )Click a straight edge$" <(tail -n +$((HOVER_FROM + 1)) "$UI_LOG") &&
  ui_fail "the hover asked for a straight edge in the status bar"
echo "ok   no status while the pointer passes"
ui_step "end the tool (Esc)"               ui_key Escape

echo "--- Section View: its arrow dragged in whole steps of the grid"
ui_mark
ui_step "Section View"                     ui_drawing_tool "Section View"
ui_expect_new "Drawing tool: Section View" "Section View is on"
ui_step "its line's first end on the view" sheet_click 121.3 110.3
ui_expect_new "Drawing point 1 at" "its first end"
ui_step "its second end below it"          sheet_click 121.3 160.7
ui_expect_new "Drawing point 2 at" "its second end"
ui_expect_new "Drawing placing view" "its view placed next"
ui_mark
ui_step "the pointer at 45.3, 118.7"       sheet_move 45.3 118.7
ui_expect_new "Drawing preview: view landing at" "the section's landing shown"
ui_step "click there"                      sheet_click 45.3 118.7
ui_expect_new "Drawing view placed on the 5.00 mm grid" "placed on the grid"
ui_expect_new "Drawing view 4 at" "the section drawn"
no_refusal
ui_step "end the tool (Esc)"               ui_key Escape
ui_mark
ui_step "select the section view"          ui_click_logged "Drawing view 4"
ui_expect_new "Drawing view 4 selected" "the section selected"
ui_mark
ui_step "drag its first arrow by 0, -6"    sheet_drag_by "Drawing view 4 arrow 0" 0 -6
ui_expect_new "Drawing view 4 arrow 0 dragged by" "the arrow dragged"
since_mark | grep -qE "Drawing view 4 arrow 0 moved by -?5\.00 mm: on the 5\.00 mm grid" ||
  ui_fail "the arrow did not move one 5 mm step"
echo "ok   one 5 mm step"
ui_expect_new '"arrow_move":' "the arrow moved"
no_refusal

ui_finish 'UI drawing grid place'
