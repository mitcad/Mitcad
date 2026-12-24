#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/MainWindowDrawings.cpp
# check-all sources: core/model-drawing/src/grid.rs core/model-api/src/drawing_spacing.rs tools/cli
# The drawing bar's Snap to Grid button (mitcad#4137, mitcad#4276), as a
# window without the ribbon shows it: the drawing keeps its own bar's tools
# and buttons (MITCAD_TEST_DRAWING_BAR=1), on a 40 x 30 x 20 block
# mitcad-cli makes:
#   - the bar shows Snap to Grid, unchecked: the drawing's switch is off;
#     Finish Sketch and Cancel Sketch 12 px apart on it (mitcad#6154);
#   - a click on it: Snap to Grid on, the button checked, the sheet's 5 mm
#     grid shown;
#   - the front view placed with the bar's Base View: on the grid; dragged
#     by about 13, -7 mm: its place lands on a 5 mm point;
#   - another click: Snap to Grid off, the button unchecked, the grid
#     hidden, a drag where it is dropped.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-bar-snap-grid-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-drawing-bar-snap-grid.XXXXXX")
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

# sheet_drag_by "logged place" dx dy: a left drag from a logged place (a
# view's middle) by that many sheet millimetres.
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

# view_moved_to: the place the last "Drawing view 1 moved to x,y" logged.
view_moved_to() {
  grep -o "Drawing view 1 moved to [-0-9.]*,[-0-9.]*" "$UI_LOG" | tail -1 | awk '{ split($NF, p, ","); print p[1], p[2] }'
}

# on_grid x y what: both multiples of 5 mm (to the log's 0.01), or fail.
on_grid() {
  awk -v x="$1" -v y="$2" 'BEGIN {
    dx = x / 5 - int(x / 5 + (x < 0 ? -0.5 : 0.5)); dy = y / 5 - int(y / 5 + (y < 0 ? -0.5 : 0.5))
    exit !(dx * dx < 1e-5 && dy * dy < 1e-5) }' || ui_fail "$3: $1,$2 is not on the 5 mm grid"
  echo "ok   $3: $1,$2"
}

ui_start_display
MITCAD_TEST_DRAWING_BAR=1 ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "block.mitcad" "the design opened"

echo "--- A drawing: its own bar with Snap to Grid, off"
ui_mark
ui_step "Create Drawing (search)"          ui_command "Create Drawing"
ui_expect_new "Create Drawing dialog opened" "its dialog asks for the sheet"
ui_focus_dialog '^Create Drawing$'
ui_step "Template: ISO (Alt+T, Home)"     ui_key alt+t Home
ui_step "OK: A3, landscape, first angle"   ui_key Return
ui_focus_main
ui_expect_new "Drawing opened: D1 Drawing1, sheet 1 of 1" "its sheet"
ui_expect_new "Drawing sheet view " "the sheet placed"
ui_expect_new "Drawing tool: Base View" "Base View is on"
ui_expect_new "Drawing Snap to Grid at " "Snap to Grid on the drawing's bar"
ui_expect_new "Drawing tool Base View at " "the tools on the drawing's bar"
ui_expect_new "Drawing button gap drawing.sketch_finish drawing.sketch_cancel 12" \
  "12 px between Finish Sketch and Cancel Sketch on the bar (mitcad#6154)"
grep -q "Drawing Snap to Grid is on" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "a new drawing's Snap to Grid is on"
no_refusal

echo "--- Snap to Grid on, from the bar's button"
ui_mark
ui_step "the bar's Snap to Grid"           ui_click_logged "Drawing Snap to Grid"
ui_expect_new "Drawing Snap to Grid: on" "switched on"
ui_expect_new "Drawing Snap to Grid is on" "the drawing keeps it"
ui_expect_new "Drawing bar Snap to Grid: checked" "the button shows it checked"
ui_expect_new "Drawing grid shown: 5 mm" "the sheet shows its 5 mm grid"
no_refusal

echo "--- The front view placed and dragged: on the sheet's grid"
ui_mark
ui_step "click the sheet at 121.3, 118.7"  sheet_click 121.3 118.7
ui_expect_new "Drawing view placed on the" "placed on the grid"
ui_expect_new "Drawing view 1 at" "the front view drawn"
no_refusal
ui_mark
ui_step "end the tool (Esc)"               ui_key Escape
ui_expect_new "Drawing tool: selection" "back to the selection"
ui_mark
ui_step "drag it by 13.1, -7.4"            sheet_drag_by "Drawing view 1" 13.1 -7.4
ui_expect_new "Drawing view 1 dragged by" "the view dragged"
ui_expect_new "Drawing view 1 moved to" "its new place logged"
ui_expect_new "on the 5.00 mm grid" "snapped to the grid"
ui_expect_new "Drawing view 1 at" "drawn there"
no_refusal
read -r PX PY <<< "$(view_moved_to)"
on_grid "$PX" "$PY" "the view's place"

echo "--- Snap to Grid off, from the bar's button: a drag where it is dropped"
ui_mark
ui_step "the bar's Snap to Grid"           ui_click_logged "Drawing Snap to Grid"
ui_expect_new "Drawing Snap to Grid: off" "switched off"
ui_expect_new "Drawing bar Snap to Grid: unchecked" "the button shows it unchecked"
ui_expect_new "Drawing grid hidden" "the grid hidden"
no_refusal
ui_mark
ui_step "drag it by 13.1, -7.4"            sheet_drag_by "Drawing view 1" 13.1 -7.4
ui_expect_new "Drawing view 1 dragged by" "the view dragged"
ui_expect_new "Drawing view 1 at" "drawn there"
grep -q "Drawing view 1 moved to" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "the drag snapped while the grid is off"
no_refusal

ui_finish 'UI drawing bar snap to grid'
