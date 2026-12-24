#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindowSelection.cpp app/sketch/SketchController.cpp
# check-all sources: app/framework/SelectionScope.cpp tools/cli
# What a window and a crossing take (mitcad#5997, cloud report #2170): a
# drag from left to right takes only what lies wholly inside the window, one
# from right to left also what the window touches, whichever way the drag
# goes up or down. OCCT's own apply of the window used to read the direction
# from the drag's vertical direction (dragged up: crossing), over the one
# MitCad chose, so a window dragged up took touched curves and a crossing
# dragged down did not.
#
# A sketch mitcad-cli makes on XY (Sketch1, F1) with four lines:
#   c1  (20, 20) to (40, 30): wholly inside the windows below
#   c4  (0, 40) to (25, 40): crosses their left side
#   c7  (50, 0) to (50, 25): crosses their lower side
#   c10 (80, 20) to (100, 20): outside them
#   1. In the 3D view, outside sketch mode: four drags over the view, to the
#      right down and up, to the left down and up; each is applied as its
#      horizontal direction says ("3D view window selection applied:
#      window|crossing"), never as the other.
#   2. In sketch mode, Sketch1 edited, default Selection Filter rows: the
#      same four drags between the sketch points (10, 10) and (60, 50) mm.
#      To the right (solid outline): c1 only; to the left (dashed outline):
#      c1, c4 and c7, never c10.
#
# Drags are given in sketch millimetres (ui_sketch_drag), from the
# placement the app logs.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-window-crossing-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-window-crossing.XXXXXX)
FILE=$WORK/crossing.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

cat > "$WORK/sketch.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [20, 20], "end": [40, 30]},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 40], "end": [25, 40]},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [50, 0], "end": [50, 25]},
  {"cmd": "sketch.add_line", "sketch": "F1", "start": [80, 20], "end": [100, 20]}
]
EOF
"$CLI" run "$WORK/sketch.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# since_mark: the lines logged after the mark.
since_mark() { tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG"; }

# zoom_to_show x1 y1 x2 y2: zooms out (the wheel at the view's middle)
# until the sketch rectangle from (x1, y1) to (x2, y2) mm is in the view.
zoom_to_show() {
  local area vx vy vw vh ax ay bx by
  for _ in $(seq 1 20); do
    area=$(grep -o "View area [0-9]* [0-9]* [0-9]* [0-9]*" "$UI_LOG" | tail -1)
    read -r _ _ vx vy vw vh <<< "$area"
    read -r ax ay <<< "$(ui_sketch_at "$1" "$2")"
    read -r bx by <<< "$(ui_sketch_at "$3" "$4")"
    if [ "$ax" -gt $((X + vx + 20)) ] && [ "$bx" -lt $((X + vx + vw - 20)) ] &&
      [ "$by" -gt $((Y + vy + 20)) ] && [ "$ay" -lt $((Y + vy + vh - 20)) ]; then
      return 0
    fi
    xdotool mousemove $(ui_view_at 50 50) click 5
    ui_sync
  done
  ui_fail "the view did not zoom out to show ($1, $2) to ($3, $4)"
}

# applied window|crossing description: the window applied in that
# direction since the mark, and never in the other.
applied() {
  local other=crossing
  [ "$1" = crossing ] && other=window
  ui_expect_new "3D view window selection applied: $1" "$2: applied as a $1"
  if since_mark | grep -F "3D view window selection applied: $other"; then
    ui_fail "$2: applied as a $other"
  fi
}

# view_drag from-x% from-y% to-x% to-y% window|crossing description: a left
# drag over the 3D view, applied in that direction; the selection cleared.
view_drag() {
  ui_mark
  ui_step "$6" ui_view_drag 1 "$1" "$2" "$3" "$4"
  applied "$5" "$6"
  ui_sync
  ui_step "clear the selection (Esc)" ui_key Escape
  ui_sync
}

# sketch_drag from-x from-y to-x to-y window|crossing description: a left
# drag between sketch points (mm), applied in that direction; SELECTED is
# the selection it logged (it always takes c1).
sketch_drag() {
  ui_mark
  ui_step "$6" ui_sketch_drag "$1" "$2" "$3" "$4"
  applied "$5" "$6"
  SELECTED=
  for _ in $(seq 1 25); do
    SELECTED=$(since_mark | grep "Selected: " | grep -F "sketch curve c1 of F1" | tail -1 || true)
    [ -n "$SELECTED" ] && break
    sleep 0.2
  done
  [ -n "$SELECTED" ] ||
    ui_fail "$6: the line inside the window not selected: $(since_mark | grep "Selected: " | tail -1)"
  echo "ok   $6: the line inside the window selected"
}

# taken c4 description / not_taken c4 description: a line in SELECTED or not.
taken() {
  grep -qF "sketch curve $1 of F1" <<< "$SELECTED" || ui_fail "$2: $1 not selected: $SELECTED"
  echo "ok   $2: $1 selected"
}
not_taken() {
  if grep -qF "sketch curve $1 of F1" <<< "$SELECTED"; then
    ui_fail "$2: $1 selected: $SELECTED"
  fi
  echo "ok   $2: $1 not selected"
}

# window_in_sketch from-x from-y to-x to-y description: a drag to the right,
# only the line inside.
window_in_sketch() {
  sketch_drag "$1" "$2" "$3" "$4" window "$5"
  not_taken c4 "$5"
  not_taken c7 "$5"
  not_taken c10 "$5"
  ui_step "clear the selection (Esc)" ui_key Escape
  ui_sync
}

# crossing_in_sketch from-x from-y to-x to-y description: a drag to the
# left, the line inside and those it touches.
crossing_in_sketch() {
  sketch_drag "$1" "$2" "$3" "$4" crossing "$5"
  taken c4 "$5"
  taken c7 "$5"
  not_taken c10 "$5"
  ui_step "clear the selection (Esc)" ui_key Escape
  ui_sync
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)" ui_key F6
ui_sync

echo "--- 1. The 3D view, outside sketch mode"
view_drag 3 3 97 60 window "3D view, to the right and down"
view_drag 3 60 97 3 window "3D view, to the right and up"
view_drag 97 3 3 60 crossing "3D view, to the left and down"
view_drag 97 60 3 3 crossing "3D view, to the left and up"

echo "--- 2. Sketch mode"
ui_expect_log "Timeline Sketch1 at" "the timeline is logged"
ui_mark
ui_step "edit Sketch1 (double-click)" ui_double_click_logged "Timeline Sketch1"
ui_expect_new "Editing sketch F1 (Sketch1)" "Sketch1 is edited"
ui_sync
ui_step "fit (F6)" ui_key F6
ui_sync
ui_step "zoom out" zoom_to_show -10 -10 110 60

window_in_sketch 10 50 60 10 "sketch mode, to the right and down"
window_in_sketch 10 10 60 50 "sketch mode, to the right and up"
crossing_in_sketch 60 10 10 50 "sketch mode, to the left and up"
crossing_in_sketch 60 50 10 10 "sketch mode, to the left and down"

ui_step "finish the sketch (Ctrl+Enter)" ui_key ctrl+Return

ui_finish "sketch window and crossing"
