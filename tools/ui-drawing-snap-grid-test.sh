#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings core/model-drawing/src/grid.rs core/model-drawing/src/annotate.rs
# check-all sources: core/model-api/src/drawing_spacing.rs core/model-api/src/drawings.rs tools/cli
# Snap to Grid on a drawing's sheet (mitcad#4137) through the real UI, on a
# 40 x 30 x 20 block mitcad-cli makes:
#   - the front view placed before Snap to Grid is on: where it is clicked;
#   - Snap to Grid switched on from the ribbon's Sheet group: the drawing
#     says so and the sheet shows its 5 mm grid;
#   - the view dragged by about 13, -7 mm: its place lands on a 5 mm point;
#   - a dimension between two corners: its preview and its place snap to
#     the view's grid ("on the 5.00 mm grid"), not to a spacing;
#   - a note on an edge: its text placed on the view's grid;
#   - the view dragged again: still on the grid, its dimension and note
#     with it;
#   - the view and an annotation selected and dragged together: moved by
#     the view's snap, whole steps of the grid;
#   - the Drawing settings' Grid (mitcad#4703): 0.5, 2.5 and 0.25 mm typed
#     with Enter set the drawing's grid to each and the field shows them;
#     the view dragged with the 0.25 mm step lands on a 0.25 mm point;
#     10 mm picked from the list; 0.05, 200 and abc refused with the error
#     border, no grid edit sent, the step kept at 10 mm;
#   - Snap to Grid switched off from the ribbon again: the grid hidden, a
#     drag where it is dropped.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-snap-grid-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-drawing-snap-grid.XXXXXX")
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

# sheet_at x y: the screen position of a sheet point (mm), from the last
# "Drawing sheet view x0,y0 x1,y1 x2,y2" (sheet points (0, 0), (100, 0),
# (0, 100) in the window).
sheet_at() {
  local view
  view=$(grep -o "Drawing sheet view [-0-9,]* [-0-9,]* [-0-9,]*" "$UI_LOG" | tail -1)
  [ -n "$view" ] || ui_fail "the app did not log the drawing's sheet"
  awk -v view="$view" -v x="$1" -v y="$2" -v wx="$X" -v wy="$Y" -v s="$UI_SCALE" 'BEGIN {
    split(view, part, " "); split(part[4], o, ","); split(part[5], a, ","); split(part[6], b, ",")
    px = o[1] + (a[1] - o[1]) * x / 100 + (b[1] - o[1]) * y / 100
    py = o[2] + (a[2] - o[2]) * x / 100 + (b[2] - o[2]) * y / 100
    printf "%d %d\n", wx + px * s + 0.5, wy + py * s + 0.5 }'
}
sheet_click() { ui_sync; xdotool mousemove $(sheet_at "$1" "$2") click 1; ui_sync; }
sheet_hover() { ui_sync; xdotool mousemove $(sheet_at "$1" "$2"); ui_sync; }

# sheet_drag_by "logged place" dx dy: a left drag from a logged place (a
# view's middle, an annotation's) by that many sheet millimetres.
sheet_drag_by() {
  local fx fy tx ty ox oy i
  read -r fx fy <<< "$(ui_logged_at "$1")"
  read -r ox oy <<< "$(sheet_at 0 0)"
  read -r tx ty <<< "$(sheet_at "$2" "$3")"
  tx=$((fx + tx - ox))
  ty=$((fy + ty - oy))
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

# settled_place "logged place": waits until its logged position stops
# changing (a panel laid out again).
settled_place() {
  local before after
  for _ in $(seq 1 20); do
    before=$(grep -F "$1 at " "$UI_LOG" | tail -1)
    ui_sync
    sleep 0.3
    after=$(grep -F "$1 at " "$UI_LOG" | tail -1)
    [ -n "$after" ] && [ "$before" = "$after" ] && return 0
  done
  ui_fail "'$1' did not settle"
}

no_refusal() {
  grep -q "Drawing command refused" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "a drawing command was refused"
  return 0
}

# view_moved_to: the place the last "Drawing view 1 moved to x,y" logged.
view_moved_to() {
  grep -o "Drawing view 1 moved to [-0-9.]*,[-0-9.]*" "$UI_LOG" | tail -1 | awk '{ split($NF, p, ","); print p[1], p[2] }'
}

# on_grid x y what [step]: both multiples of the step (5 mm unless given;
# to the log's 0.01), or fail.
on_grid() {
  local step=${4:-5}
  awk -v x="$1" -v y="$2" -v s="$step" 'BEGIN {
    dx = x / s - int(x / s + (x < 0 ? -0.5 : 0.5)); dy = y / s - int(y / s + (y < 0 ? -0.5 : 0.5))
    exit !(dx * dx < 1e-5 && dy * dy < 1e-5) }' || ui_fail "$3: $1,$2 is not on the $step mm grid"
  echo "ok   $3: $1,$2"
}

# panel_settled: no new drawing line for a while (the panel laid out and
# its places logged).
panel_settled() {
  local before after
  for _ in $(seq 1 20); do
    before=$(grep -c "^Drawing " "$UI_LOG")
    ui_sync
    sleep 0.3
    after=$(grep -c "^Drawing " "$UI_LOG")
    [ "$before" = "$after" ] && return 0
  done
  ui_fail "the panel's places did not settle"
}

# reveal name: the panel's field in sight on its page: the wheel over the
# page's scroll bar scrolls it down, or up once the page is at its end.
reveal() {
  local last page bar button=5 height inSight scrolled
  for _ in $(seq 1 40); do
    panel_settled
    last=$(grep -E "^Drawing panel $1 (at -?[0-9]+,-?[0-9]+|out of sight)$" "$UI_LOG" | tail -1)
    [ -n "$last" ] || ui_fail "the panel logged no place of $1"
    [[ $last == *" out of sight" ]] || return 0
    page=$(grep -E "^Drawing panel page height " "$UI_LOG" | tail -1)
    [[ $page =~ height\ ([0-9]+),\ in\ sight\ ([0-9]+),\ scrolled\ ([0-9]+)$ ]] ||
      ui_fail "the panel's page was not logged"
    height=${BASH_REMATCH[1]} inSight=${BASH_REMATCH[2]} scrolled=${BASH_REMATCH[3]}
    [ "$scrolled" -ge $((height - inSight)) ] && button=4
    bar=$(grep -E "^Drawing panel page bar at [0-9]+,[0-9]+$" "$UI_LOG" | tail -1)
    [[ $bar =~ \ at\ ([0-9]+),([0-9]+)$ ]] || ui_fail "$1 is out of sight and the panel's page has no scroll bar"
    xdotool mousemove $((X + BASH_REMATCH[1] * UI_SCALE)) $((Y + BASH_REMATCH[2] * UI_SCALE)) sleep 0.08 \
      click "$button"
  done
  ui_fail "$1 did not come into sight on the panel's page"
}

# grid_text_click: a click on the Drawing settings' Grid field's text box
# (mitcad#4703), brought into sight first; not the combo's middle, which in
# the narrow panel is its arrow and opens the list.
grid_text_click() {
  reveal drawingDefaultGrid
  panel_settled
  ui_click_logged "Drawing panel drawingDefaultGrid text"
}

# grid_typed text: the Grid field's text clicked, all of it replaced by the
# text and sent with Enter.
grid_typed() {
  grid_text_click
  ui_sync
  ui_key ctrl+a
  xdotool type --delay 40 -- "$1"
  ui_key Return
  ui_sync
}

# no_grid_edit why: no edit of the drawing's grid sent since the mark.
no_grid_edit() {
  grep -q '"grid":' <(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Drawing command: ") &&
    ui_fail "$1: the drawing's grid was edited"
  echo "ok   $1"
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "block.mitcad" "the design opened"

echo "--- A drawing with the front view, placed before Snap to Grid is on"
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
grep -q "Drawing view placed on the" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") &&
  ui_fail "the view went to the grid while Snap to Grid is off"
ui_mark
ui_step "end the tool (Esc)"               ui_key Escape
ui_expect_new "Drawing tool: selection" "back to the selection"

echo "--- Snap to Grid on, from the ribbon"
ui_mark
ui_step "Sheet › Snap to Grid"             ui_ribbon_menu_choose "Snap to Grid" DRAWING/SHEET
ui_expect_new "Drawing Snap to Grid: on" "switched on"
ui_expect_new "Drawing Snap to Grid is on" "the drawing keeps it"
ui_expect_new "Drawing grid shown: 5 mm" "the sheet shows its 5 mm grid"
no_refusal

echo "--- The view dragged: its place on a 5 mm point"
ui_mark
ui_step "drag it by 13.1, -7.4"            sheet_drag_by "Drawing view 1" 13.1 -7.4
ui_expect_new "Drawing view 1 dragged by" "the view dragged"
ui_expect_new "Drawing view 1 moved to" "its new place logged"
ui_expect_new "on the 5.00 mm grid" "snapped to the grid"
ui_expect_new "Drawing view 1 at" "drawn there"
no_refusal
read -r PX PY <<< "$(view_moved_to)"
on_grid "$PX" "$PY" "the view's place"

echo "--- A dimension: on the view's grid, not at a spacing"
ui_mark
ui_step "Dimension"                        ui_drawing_tool "Dimension"
ui_expect_new "Drawing tool: Dimension" "the dimension tool is on"
# The view's place is the block's corner at the origin, the lower left of
# its front (40 wide, 20 high) seen at 2:1: the bottom side's corners lie
# at the place and 80 mm right of it.
X0=$PX
Y0=$PY
X1=$(awk -v x="$PX" 'BEGIN { print x + 80 }')
ui_step "a corner"                         sheet_click "$X0" "$Y0"
ui_expect_new "Drawing picked point (1)" "the first corner picked"
ui_step "the other corner"                 sheet_click "$X1" "$Y0"
ui_expect_new "Drawing picked point (2)" "the second corner picked"
ui_expect_new "Drawing placing view" "its place is clicked next"
YD=$(awk -v y="$Y0" 'BEGIN { print y - 13.4 }')
XD=$(awk -v a="$X0" -v b="$X1" 'BEGIN { print (a + b) / 2 + 1.2 }')
ui_step "point 13.4 mm below the view"     sheet_hover "$XD" "$YD"
ui_expect_new "Drawing snap: 5.00 mm grid" "the preview snapped to the grid"
ui_step "where it goes"                    sheet_click "$XD" "$YD"
ui_expect_new "Drawing dimension placed: line_offset" "its place logged"
ui_expect_new "on the 5.00 mm grid" "placed on the grid"
grep -q "x1 of annotation" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "a spacing snapped while the grid is on"
no_refusal

echo "--- A note: its text on the view's grid"
ui_mark
ui_step "Note"                             ui_drawing_tool "Note"
ui_expect_new "Drawing tool: Note" "the note tool is on"
settled_place "Drawing panel drawingOption_text"
ui_step "its text"                         ui_click_logged "Drawing panel drawingOption_text"
ui_key ctrl+a
xdotool type --delay 40 -- "DEBURR"
ui_expect_new "Drawing option text: DEBURR" "the text typed"
XE=$(awk -v a="$X0" -v b="$X1" 'BEGIN { print a + (b - a) / 4 }')
ui_step "the view's bottom edge"           sheet_click "$XE" "$(awk -v y="$Y0" 'BEGIN { print y + 0.5 }')"
ui_expect_new "Drawing picked line (1)" "the edge picked"
ui_step "where the text goes"              sheet_click "$(awk -v x="$X0" 'BEGIN { print x - 21.3 }')" "$(awk -v y="$Y0" 'BEGIN { print y - 26.2 }')"
ui_expect_new '"type":"note"' "a note asked for"
ui_expect_new "Drawing annotation placed: on the 5.00 mm grid" "its text placed on the grid"
ui_expect_new "= DEBURR" "the note drawn"
no_refusal
ui_mark
ui_step "end the tool (Esc)"               ui_key Escape
ui_expect_new "Drawing tool: selection" "back to the selection"

echo "--- The view dragged again: on the grid, its annotations with it"
ui_mark
ui_step "drag it by 21.6, 8.9"             sheet_drag_by "Drawing view 1" 21.6 8.9
ui_expect_new "Drawing view 1 moved to" "its new place logged"
ui_expect_new "on the 5.00 mm grid" "snapped to the grid"
ui_expect_new "Drawing view 1 at" "drawn there"
no_refusal
read -r PX PY <<< "$(view_moved_to)"
on_grid "$PX" "$PY" "the view's place"

echo "--- The view and an annotation selected, dragged together: by the view's snap"
ui_mark
ui_step "the view"                         ui_click_logged "Drawing view 1"
ui_sync
NOTE=$(grep -o "Drawing annotation [0-9]* at" "$UI_LOG" | tail -1 | awk '{ print $3 }')
[ -n "$NOTE" ] || ui_fail "no annotation logged on the sheet"
read -r NX NY <<< "$(ui_logged_at "Drawing annotation $NOTE")"
ui_step "Ctrl+click annotation $NOTE"      xdotool mousemove "$NX" "$NY" keydown ctrl click 1 keyup ctrl
ui_expect_new "Drawing selection: view 1, annotation $NOTE" "both selected"
ui_mark
ui_step "drag them by 12.7, 6.1"           sheet_drag_by "Drawing view 1" 12.7 6.1
ui_expect_new "Drawing selection dragged by" "the selection dragged"
ui_expect_new "Drawing selection moved by" "its move logged"
ui_expect_new "on the 5.00 mm grid" "snapped to the grid"
ui_expect_new "Drawing view 1 at" "drawn there"
no_refusal
read -r DX DY <<< "$(grep -o "Drawing selection moved by [-0-9.]*,[-0-9.]*" "$UI_LOG" | tail -1 |
  awk '{ split($NF, p, ","); print p[1], p[2] }')"
# The view's place was on the grid: moved by whole steps, it still is.
on_grid "$DX" "$DY" "the selection's move"
# A click on the view without a drag selects it alone again, so the next
# drag moves the view, not the selection.
ui_mark
ui_step "the view alone"                   ui_click_logged "Drawing view 1"
ui_expect_new "Drawing view 1 selected" "the view selected alone"

echo "--- Grid typed in Drawing settings (mitcad#4703): 0.5, 2.5 and 0.25 mm"
ui_mark
ui_step "nothing selected (Esc)"           ui_key Escape
ui_expect_new "Drawing selection cleared" "the sheet's panel with Drawing settings"
for STEP in 0.5 2.5 0.25; do
  ui_mark
  ui_step "Grid: type $STEP, Enter"        grid_typed "$STEP"
  ui_expect_new "\"grid\":$STEP" "the drawing's grid set to $STEP mm"
  ui_expect_new "Drawing grid shown: $STEP mm" "the sheet's grid at $STEP mm"
  ui_expect_new "; Grid=$STEP" "the field shows $STEP mm"
  no_refusal
done

echo "--- The view dragged with a 0.25 mm grid: on a 0.25 mm point"
ui_mark
ui_step "drag it by 13.1, -7.4"            sheet_drag_by "Drawing view 1" 13.1 -7.4
ui_expect_new "Drawing view 1 dragged by" "the view dragged"
ui_expect_new "Drawing view 1 moved to" "its new place logged"
ui_expect_new "on the 0.25 mm grid" "snapped to the 0.25 mm grid"
ui_expect_new "Drawing view 1 at" "drawn there"
no_refusal
read -r PX PY <<< "$(view_moved_to)"
on_grid "$PX" "$PY" "the view's place" 0.25
# From a 5 mm point by about 13 mm: not on the coarse grid any more.
awk -v x="$PX" 'BEGIN { d = x / 2.5 - int(x / 2.5 + (x < 0 ? -0.5 : 0.5)); exit !(d * d > 1e-3) }' ||
  ui_fail "the view's place $PX is on the 2.5 mm grid, not between its points"

echo "--- Grid's 10 mm picked from its list"
ui_mark
ui_step "nothing selected (Esc)"           ui_key Escape
ui_expect_new "Drawing selection cleared" "the sheet's panel again"
ui_mark
ui_step "the Grid field"                   grid_text_click
# Its list: 1, 2, 5, 10 mm and the typed 0.25 mm, the current one; the
# one above it is 10 mm.
ui_step "its list (Alt+Down), 10 mm"       ui_key alt+Down
ui_sync
ui_key Up Return
ui_expect_new '"grid":10' "the drawing's grid set to 10 mm"
ui_expect_new "Drawing grid shown: 10 mm" "the sheet's grid at 10 mm"
no_refusal

echo "--- Grid steps refused: 0.05, 200, abc"
for BAD in 0.05 200 abc; do
  ui_mark
  ui_step "Grid: type $BAD, Enter"         grid_typed "$BAD"
  ui_expect_new "Drawing grid step refused: $BAD, error border shown" "$BAD refused with the error border"
  no_grid_edit "the step stays 10 mm"
  no_refusal
done
grep -q "Drawing grid shown: 10 mm" <(grep -E "^Drawing grid (shown|hidden)" "$UI_LOG" | tail -1) ||
  ui_fail "the sheet's grid is no longer 10 mm"

echo "--- Snap to Grid off, from the ribbon: a drag where it is dropped"
ui_mark
ui_step "Sheet › Snap to Grid"             ui_ribbon_menu_choose "Snap to Grid" DRAWING/SHEET
ui_expect_new "Drawing Snap to Grid: off" "switched off"
ui_expect_new "Drawing grid hidden" "the grid hidden"
no_refusal
ui_mark
ui_step "drag it by 13.1, -7.4"            sheet_drag_by "Drawing view 1" 13.1 -7.4
ui_expect_new "Drawing view 1 dragged by" "the view dragged"
ui_expect_new "Drawing view 1 at" "drawn there"
grep -q "Drawing view 1 moved to" <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "the drag snapped while the grid is off"
no_refusal

ui_finish 'UI drawing snap to grid'
