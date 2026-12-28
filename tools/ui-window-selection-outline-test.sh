#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/WindowBoxLook.hpp app/view/SelectionLook.cpp
# check-all sources: tools/cli
# The window selection's outline while it is dragged (mitcad#5419), on a
# small synthetic design: Box1 (F1.b0, 40 x 20 x 10 on XY) and Sketch1 (F2)
# on XY with a rectangle beside it.
#   1. In the 3D view a left drag to the right draws a solid outline, one to
#      the left a dashed one, both in the Selection color logged by the view
#      ("View selection look: color #rrggbb, ...") over a fill of the same
#      color at alpha 30 ("3D view window selection: window|crossing
#      outline (solid|dashed #rrggbb, <w> px; fill #rrggbb alpha 30)"). Each
#      window still selects.
#   2. In one drag the outline turns dashed as the pointer passes left of
#      the press point, and solid again as it comes back to the right.
#   3. In sketch mode (Sketch1 edited) the same: solid to the right, dashed
#      to the left, switching during the drag, and the windows select.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-window-selection-outline-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-window-outline.XXXXXX)
FILE=$WORK/outline.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 40, "width": 20, "height": 10, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [60, 0], "width": 20, "height": 10}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# since_mark: the lines logged after the mark.
since_mark() { tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG"; }

# gesture x1 y1 x2 y2 ...: a drag through these points (percent of the
# view) is about to start. When one of them lies under the cards over the
# view (mitcad#5991), all its points are taken in the room they leave free
# (ui_view_drag does the same), so that the drag keeps its shape and never
# passes left of its press point by accident.
gesture() {
  VIEW_FREE=0
  while [ $# -ge 4 ]; do
    ui_view_drag_free "$1" "$2" "$3" "$4" && VIEW_FREE=1
    shift 2
  done
  return 0
}

# glide x1 y1 x2 y2: the pointer moved in five steps between two points of
# the view (percent of its size), with the button as it is.
glide() {
  local i
  for i in 1 2 3 4 5; do
    xdotool mousemove $(UI_VIEW_FREE=${VIEW_FREE:-0} ui_view_at $(($1 + ($3 - $1) * i / 5)) $(($2 + ($4 - $2) * i / 5)))
    sleep 0.08
  done
}

# press x y: the left button pressed at a point of the view (percent).
press() {
  local at
  at=$(UI_VIEW_FREE=${VIEW_FREE:-0} ui_view_at "$1" "$2") || ui_failed_within "$at"
  ui_apart $at
  xdotool mousemove $at mousedown 1
}

# The look line of a direction in the Selection color: solid for a window,
# dashed for a crossing, the fill of the same color at alpha 30.
look_line() {
  local line=solid
  [ "$1" = crossing ] && line=dashed
  echo "3D view window selection: $1 outline ($line $COLOR, "
}

# expect_look window|crossing description: the band drawn in that look
# since the mark, with its fill.
expect_look() {
  ui_expect_new "$(look_line "$1")" "$2"
  since_mark | grep -F "3D view window selection: $1 outline" | tail -1 |
    grep -qF "; fill $COLOR alpha 30)" ||
    ui_fail "$2: the fill is not the Selection color at alpha 30: $(since_mark | grep -F 'window selection:' | tail -1)"
}

# not_look window|crossing description: no band of that look since the mark.
not_look() {
  if since_mark | grep -F "3D view window selection: $1 outline"; then
    ui_fail "$2"
  fi
  echo "ok   $2"
}

# window right|left description: a window over the whole view, dragged to
# the right (from the upper left) or to the left (from the lower right):
# its look while dragged, only that one, and the selection at the release.
window() {
  local look=window other=crossing
  [ "$1" = left ] && look=crossing other=window
  ui_mark
  gesture 3 3 97 97
  if [ "$1" = right ]; then
    press 3 3
    glide 3 3 97 97
  else
    press 97 97
    glide 97 97 3 3
  fi
  expect_look "$look" "$2: the $look outline while dragged"
  xdotool mouseup 1
  ui_expect_new "Selected: " "$2: the window selected at the release"
  not_look "$other" "$2: never the $other outline"
  ui_step "clear the selection (Esc)" ui_key Escape
}

# switching description: one drag pressed at the top middle of the view,
# to the right, past the press point to the left, and back to the right:
# the outline switches each time the pointer passes the press point.
switching() {
  local window crossing again
  ui_mark
  gesture 50 4 75 40 25 40 80 45
  press 50 4
  glide 50 4 75 40
  expect_look window "$1: to the right of the press point, solid"
  glide 75 40 25 40
  expect_look crossing "$1: past it to the left, dashed"
  glide 25 40 80 45
  ui_sync
  xdotool mouseup 1
  ui_sync
  window=$(since_mark | grep -m1 -nF "$(look_line window)" | cut -d: -f1)
  crossing=$(since_mark | grep -m1 -nF "$(look_line crossing)" | cut -d: -f1)
  again=$(since_mark | grep -nF "$(look_line window)" | tail -1 | cut -d: -f1)
  [ -n "$window" ] && [ -n "$crossing" ] && [ -n "$again" ] && [ "$window" -lt "$crossing" ] &&
    [ "$crossing" -lt "$again" ] ||
    ui_fail "$1: not solid, dashed and solid again in one drag: $(since_mark | grep -F 'window selection:')"
  echo "ok   $1: back to the right, solid again"
  ui_step "clear the selection (Esc)" ui_key Escape
}

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)" ui_key F6
ui_expect_log "View selection look: color #" "the view logs its selection color"
COLOR=$(grep -o "View selection look: color #[0-9a-f]*" "$UI_LOG" | tail -1 | sed 's/.*color //')
[ -n "$COLOR" ] || ui_fail "no selection color logged"
echo "ok   the Selection color is $COLOR"

echo "--- 1. Windows in the 3D view"
window right "3D view, to the right"
window left "3D view, to the left"

echo "--- 2. The outline switches during one drag"
switching "3D view"

echo "--- 3. Sketch mode"
ui_expect_log "Timeline Sketch1 at" "the timeline is logged"
ui_step "edit Sketch1 (double-click)" ui_double_click_logged "Timeline Sketch1"
ui_expect_log "Editing sketch F2 (Sketch1)" "Sketch1 is edited"
window right "sketch mode, to the right"
window left "sketch mode, to the left"
switching "sketch mode"

ui_step "finish the sketch (Ctrl+Enter)" ui_key ctrl+Return

ui_finish "window selection outline"
