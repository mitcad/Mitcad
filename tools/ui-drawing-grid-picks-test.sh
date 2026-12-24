#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings core/model-drawing/src/grid.rs core/model-drawing/src/compose.rs
# check-all sources: core/model-api/src/drawing_spacing.rs core/model-api/src/drawings.rs tools/cli
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/drawing-section-grid.mitcad-ui
# check-all sources: tools/ui-scripts/drawing-section-grid.json
# Snap to Grid for the clicks of Line, Arc, Break and Detail View and for a
# detail's letter and label (mitcad#4635, GitHub #1518) through the real
# UI, on a 40 x 30 x 20 block mitcad-cli makes:
#   - the front view placed, Snap to Grid switched on from the ribbon, and
#     the view dragged with Shift: where it is dropped, off the grid;
#   - Line clicked twice on the blank sheet: both ends on the sheet's 5 mm
#     grid; Line clicked twice in the view: on the view's grid (through its
#     place, off the sheet's);
#   - Arc's center, start and end target on the sheet's grid;
#   - a Line click with Shift: where it is clicked;
#   - Break: its first side on the sheet's grid along its Direction, a
#     second click at the same place turned down, then the other side on
#     the grid and the break made;
#   - Detail View: its middle on the grid, an edge on its middle turned
#     down, the edge on the grid (the radius whole steps), the detail
#     placed on the grid;
#   - the detail's letter and its label dragged: their anchors on the
#     sheet's grid;
#   - Snap to Grid switched off: a Line click where it is clicked.
# Then a section's line (mitcad#6124, GitHub #1848) in a second start, by
# the input script tools/ui-scripts/drawing-section-grid.mitcad-ui on a
# plate mitcad-cli makes: Section View's clicks, a straight section's ends
# and an offset section's end and leg dragged onto the grid, a hole's
# center before the grid, Shift and Snap to Grid off free.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-grid-picks-test.sh

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-drawing-grid-picks.XXXXXX")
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

sheet_click() { ui_sync; xdotool mousemove $(ui_sheet_at "$1" "$2") click 1; ui_sync; }
sheet_shift_click() { ui_sync; xdotool mousemove $(ui_sheet_at "$1" "$2") keydown shift click 1 keyup shift; ui_sync; }
# sheet_drag_by "logged place" dx dy [shift]: a left drag from a logged
# place by that many sheet millimetres, with Shift held when asked.
sheet_drag_by() {
  local fx fy tx ty i
  read -r fx fy <<< "$(ui_logged_at "$1")"
  read -r tx ty <<< "$(ui_sheet_from "$fx" "$fy" "$2" "$3")"
  ui_apart "$fx" "$fy"
  [ "${4:-}" = shift ] && xdotool keydown shift
  xdotool mousemove "$fx" "$fy" mousedown 1
  for i in 1 2 3 4 5 6 7 8; do
    xdotool mousemove $((fx + (tx - fx) * i / 8)) $((fy + (ty - fy) * i / 8))
    sleep 0.08
  done
  ui_sync
  xdotool mouseup 1
  [ "${4:-}" = shift ] && xdotool keyup shift
  ui_sync
}
no_refusal() {
  grep -q "Drawing command refused" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "a drawing command was refused"
  return 0
}
# since_mark: the log since the last ui_mark.
since_mark() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }
# point_logged n: x y of the last "Drawing point n at x,y" since the mark.
point_logged() {
  since_mark | grep -o "Drawing point $1 at [-0-9.]*,[-0-9.]*" | tail -1 |
    awk '{ split($NF, p, ","); print p[1], p[2] }'
}
# on_grid x y what [ox oy]: both on the 5 mm grid through ox, oy (the
# sheet's origin when not given), to the log's rounding, or fail.
on_grid() {
  awk -v x="$1" -v y="$2" -v ox="${4:-0}" -v oy="${5:-0}" 'BEGIN {
    kx = (x - ox) / 5; ky = (y - oy) / 5
    dx = kx - int(kx + (kx < 0 ? -0.5 : 0.5)); dy = ky - int(ky + (ky < 0 ? -0.5 : 0.5))
    exit !(dx * dx < 4e-4 && dy * dy < 4e-4) }' || ui_fail "$3: $1,$2 is not on the 5 mm grid through ${4:-0},${5:-0}"
  echo "ok   $3: $1,$2"
}
off_grid() {
  awk -v x="$1" -v y="$2" 'BEGIN {
    kx = x / 5; ky = y / 5
    dx = kx - int(kx + (kx < 0 ? -0.5 : 0.5)); dy = ky - int(ky + (ky < 0 ? -0.5 : 0.5))
    exit (dx * dx < 4e-4 && dy * dy < 4e-4) }' || ui_fail "$3: $1,$2 is on the sheet's grid"
  echo "ok   $3: $1,$2 off the sheet's grid"
}
plus() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%.2f\n", a + b }'; }
plus1() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%.1f\n", a + b }'; }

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
ui_expect_new "Drawing grid shown: 5 mm" "the sheet shows its 5 mm grid"
no_refusal

echo "--- The view dragged with Shift: off the grid, where it is dropped"
ui_mark
ui_step "Shift+drag it by 13.1, -7.4"      sheet_drag_by "Drawing view 1" 13.1 -7.4 shift
ui_expect_new "Drawing view 1 moved to" "its new place logged"
ui_expect_new ": free" "placed freely"
ui_expect_new "Drawing view 1 at" "drawn there"
no_refusal
read -r PX PY <<< "$(grep -o "Drawing view 1 moved to [-0-9.]*,[-0-9.]*" "$UI_LOG" | tail -1 |
  awk '{ split($NF, p, ","); print p[1], p[2] }')"
[ -n "$PX" ] || ui_fail "no place logged for the view"
off_grid "$PX" "$PY" "the view's place"
# Its place is the block's corner at the origin, the lower left of its
# front (40 wide, 20 high) seen at 2:1: the view spans 80 x 40 mm from it.

echo "--- Line on the sheet and in the view"
ui_mark
ui_step "Line"                             ui_drawing_tool "Line"
ui_expect_new "Drawing tool: Line" "the line tool is on"
ui_step "the blank sheet at 30.7, 40.2"    sheet_click 30.7 40.2
ui_expect_new "Drawing point 1 at 30.0,40.0 (on the grid)" "its first end on the sheet's grid"
ui_step "the blank sheet at 61.3, 41.2"    sheet_click 61.3 41.2
ui_expect_new "Drawing point 2 at 60.0,40.0 (on the grid)" "its second end on the sheet's grid"
ui_expect_new '"type":"line"' "the line drawn"
no_refusal
ui_mark
ui_step "in the view, 20.9, 10.3 from its place" sheet_click "$(plus "$PX" 20.9)" "$(plus "$PY" 10.3)"
ui_expect_new "Drawing point 1 at" "its first end clicked"
ui_expect_new "(on the grid)" "on a grid"
read -r LX LY <<< "$(point_logged 1)"
on_grid "$LX" "$LY" "the first end, on the view's grid" "$PX" "$PY"
ui_step "in the view, 41.7, 28.6 from its place" sheet_click "$(plus "$PX" 41.7)" "$(plus "$PY" 28.6)"
ui_expect_new "Drawing point 2 at" "its second end clicked"
read -r LX LY <<< "$(point_logged 2)"
on_grid "$LX" "$LY" "the second end, on the view's grid" "$PX" "$PY"
ui_expect_new '"type":"line"' "the line drawn in the view"
no_refusal
ui_mark
ui_step "Shift+click the blank sheet at 30.7, 60.2" sheet_shift_click 30.7 60.2
ui_expect_new "Drawing point 1 at" "a first end clicked"
since_mark | grep "Drawing point 1 at" | tail -1 | grep -q "(on the grid)" &&
  ui_fail "a click with Shift went to the grid"
echo "ok   with Shift: where it is clicked"
ui_step "drop the line (Esc)"              ui_key Escape

echo "--- Arc on the sheet"
ui_mark
ui_step "Arc"                              ui_drawing_tool "Arc"
ui_expect_new "Drawing tool: Arc" "the arc tool is on"
ui_step "its center at 40.8, 80.3"         sheet_click 40.8 80.3
ui_expect_new "Drawing point 1 at 40.0,80.0 (on the grid)" "its center on the grid"
ui_step "its start at 51.2, 79.6"          sheet_click 51.2 79.6
ui_expect_new "Drawing point 2 at 50.0,80.0 (on the grid)" "its start on the grid"
ui_step "its end at 39.1, 91.3"            sheet_click 39.1 91.3
ui_expect_new "Drawing point 3 at 40.0,90.0 (on the grid)" "its end target on the grid"
ui_expect_new '"type":"arc"' "the arc drawn"
no_refusal

echo "--- Break: each side on the grid along its Direction"
ui_mark
ui_step "Break"                            ui_drawing_tool "Break"
ui_expect_new "Drawing tool: Break" "the break tool is on"
ui_step "its first side in the view"       sheet_click "$(plus "$PX" 20.9)" "$(plus "$PY" 10.3)"
ui_expect_new "Drawing point 1 at" "its first side clicked"
ui_expect_new "(on the grid)" "on the grid"
read -r BX BY <<< "$(point_logged 1)"
on_grid "$BX" 0 "its first side across"
ui_step "the second at the same place"     sheet_click "$(plus "$BX" 0.7)" "$BY"
ui_expect_new "turned down: the same place" "the same place turned down"
# The refusal's own line also starts "Drawing point 2 at"; a taken point is
# one without "turned down".
grep -qv "turned down" < <(since_mark | grep "Drawing point 2 at") &&
  ui_fail "a second side at the first's place was taken"
ui_step "the second 10.8 mm right"         sheet_click "$(plus "$BX" 10.8)" "$BY"
ui_expect_new "Drawing point 2 at $(plus1 "$BX" 10)," "its other side on the grid"
ui_expect_new '"add_break":' "the break made"
no_refusal

echo "--- Detail View: its middle and edge on the grid"
ui_mark
ui_step "Detail View"                      ui_drawing_tool "Detail View"
ui_expect_new "Drawing tool: Detail View" "the detail tool is on"
# The middle near the view's lower left corner: on the grid it is at most
# 2.5 mm further in each direction, so the corner stays inside the 10 mm
# radius and the detail has something to show (a circle on the block's
# blank face draws an empty view).
ui_step "its middle in the view"           sheet_click "$(plus "$PX" 2.3)" "$(plus "$PY" 2.6)"
ui_expect_new "Drawing circle middle at" "its middle on the grid"
read -r CX CY <<< "$(since_mark | grep -o "Drawing circle middle at [-0-9.]*,[-0-9.]*" | tail -1 |
  awk '{ split($NF, p, ","); print p[1], p[2] }')"
on_grid "$CX" "$CY" "the detail's middle"
ui_step "an edge on its middle"            sheet_click "$(plus "$CX" 0.8)" "$(plus "$CY" 0.6)"
ui_expect_new "turned down: on its middle" "an edge on its middle turned down"
ui_step "its edge 8.9 mm right"            sheet_click "$(plus "$CX" 8.9)" "$(plus "$CY" 0.4)"
ui_expect_new "Drawing circle radius 10.00 (on the grid)" "its radius whole steps"
ui_expect_new "Drawing placing view" "its view is placed next"
ui_step "where the detail goes"            sheet_click 300.3 200.6
ui_expect_new '"type":"detail"' "the detail asked for"
ui_expect_new "Drawing view placed on the 5.00 mm grid" "placed on the grid"
ui_expect_new "Drawing view 2 at" "the detail drawn"
no_refusal
ui_step "end the tool (Esc)"               ui_key Escape

echo "--- The detail's letter and its label dragged: their anchors on the grid"
ui_mark
ui_step "drag its letter by 6.3, 3.7"      sheet_drag_by "Drawing view 2 letter 0" 6.3 3.7
ui_expect_new "Drawing view 2 letter 0 dragged by" "the letter dragged"
ui_expect_new "Drawing view 2 letter 0 moved to" "its anchor's place logged"
ui_expect_new '"letter_move":' "moved on its own"
no_refusal
read -r AX AY <<< "$(since_mark | grep -o "Drawing view 2 letter 0 moved to [-0-9.]*,[-0-9.]*" | tail -1 |
  awk '{ split($NF, p, ","); print p[1], p[2] }')"
on_grid "$AX" "$AY" "the detail's letter"
ui_mark
ui_step "drag its label by 7.4, -3.3"      sheet_drag_by "Drawing view 2 label" 7.4 -3.3
ui_expect_new "Drawing view 2 label dragged by" "the label dragged"
ui_expect_new "Drawing view 2 label moved to" "its anchor's place logged"
ui_expect_new '"label_move":' "the label moved"
no_refusal
read -r AX AY <<< "$(since_mark | grep -o "Drawing view 2 label moved to [-0-9.]*,[-0-9.]*" | tail -1 |
  awk '{ split($NF, p, ","); print p[1], p[2] }')"
on_grid "$AX" "$AY" "the detail's label"

echo "--- Snap to Grid off: a Line click where it is clicked"
ui_mark
ui_step "Sheet › Snap to Grid"             ui_ribbon_menu_choose "Snap to Grid" DRAWING/SHEET
ui_expect_new "Drawing Snap to Grid: off" "switched off"
ui_expect_new "Drawing grid hidden" "the grid hidden"
ui_step "Line"                             ui_drawing_tool "Line"
ui_step "the blank sheet at 30.7, 100.3"   sheet_click 30.7 100.3
ui_expect_new "Drawing point 1 at" "a first end clicked"
since_mark | grep "Drawing point 1 at" | tail -1 | grep -q "(on the grid)" &&
  ui_fail "a click went to the grid while Snap to Grid is off"
echo "ok   off: where it is clicked"
ui_step "drop the line (Esc)"              ui_key Escape
no_refusal

echo "--- A section's line: its clicks, its ends and a leg dragged on the grid"
ui_stop_app
"$CLI" run "$here/ui-scripts/drawing-section-grid.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; }
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-section-grid.mitcad-ui
ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --open "$WORK/plate.mitcad"
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the section line driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Drawing point 2 at 185.0,170.0 (on the grid)' "a section made on the grid"
ui_expect_log 'Drawing view 2 section line corner 1 dragged to 232.4,175.0: on the 5.00 mm grid' \
  "its end dragged onto the grid"
ui_expect_log 'Drawing view 3 section line leg 2 dragged to 238.2,170.0: on the 5.00 mm grid' \
  "an offset section's leg dragged onto the grid"
ui_expect_log 'TestDriver: quit' "the section's clicks and drags ran"

ui_finish 'UI drawing grid picks'
