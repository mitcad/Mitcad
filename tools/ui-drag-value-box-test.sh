#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/ManipulatorOverlay.hpp
# check-all sources: tools/cli
# The value in sight at a dragged arrow or ring, and the value editor kept
# open through a drag of its own handle (mitcad#4638, GitHub
# mitcad/Mitcad#1523), through the real UI, on a design that mitcad-cli
# makes: a 40 x 40 x 20 mm box (F1, body F1.b0), a plane 20 mm up (F2) and
# on it a sketch (F3) with a 20 x 10 mm rectangle over the box.
#   1. Extrude: while the Distance arrow is dragged (the button still
#      held), a box at the arrow shows the value as it changes ("Drag value
#      box Extrude distance: ..."); the release hands the keyboard to the
#      Distance field as before, and 7 typed opens the value editor at the
#      arrow with 7.
#   2. Extrude: the arrow clicked, 5 mm typed in the editor, the arrow
#      dragged: the editor stays open through the drag, its text following
#      the dragged value, and no second box is drawn; after the release it
#      has the keyboard with the dragged value selected: 6 replaces it,
#      Enter keeps 6 mm. Once more with Esc after the drag: the value from
#      before the editor opened comes back.
#   3. Fillet's Radius arrow: the box during a plain drag; after the
#      release a click on a second edge still picks and opens nothing; the
#      editor clicked open, 5 typed, dragged, released: 6 and Enter keep
#      6 mm.
#   4. Revolve's Angle ring: the box during the drag.
# In the Floating and the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drag-value-box-test.sh
source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-drag-value-box.XXXXXX") || exit 2
trap 'xdotool mouseup 1 2> /dev/null; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

TOP_FRONT='E{F1:side0|F1:top}'
cat > "$WORK/design.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 40, "width": 40, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "construction_plane",
    "definition": {"type": "offset", "plane": "xy", "distance": 20}}},
  {"cmd": "sketch.create", "plane": "F2"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 15], "width": 20, "height": 10},
  {"cmd": "add_named_view", "name": "Home", "eye": [80, -120, 100], "target": [20, 20, 20], "up": [0, 0, 1],
    "height": 90}
]
EOF
"$CLI" run "$WORK/design.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

no_new() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1" && ui_fail "$2"
  echo "ok   $2"
}

# count_new text: how many lines logged since the mark hold the text.
count_new() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -cF -- "$1" || true
}

# held command key dx dy [place]: presses the handle of input `key` and
# drags it by dx, dy pixels, the button still held at the end (release
# ends it). Pressed where "<place> <command> <key> at x,y" was logged last:
# "Manipulator", the arrow's grab point, by default; "Arrow knob", its
# knob, which a value editor open above it leaves clear (the grab point on
# the shaft above the knob may lie under the editor).
held() {
  local fx fy i at
  at=$(ui_logged_at "${5:-Manipulator} $1 $2") || ui_failed_within "$at"
  read -r fx fy <<< "$at"
  ui_apart "$fx" "$fy"
  xdotool mousemove "$fx" "$fy" mousedown 1
  for i in 1 2 3 4 5 6 7 8; do
    xdotool mousemove $((fx + $3 * i / 8)) $((fy + $4 * i / 8))
    sleep 0.08
  done
  ui_sync
}

release() {
  xdotool mouseup 1
  ui_sync
}

# live_box command key dx dy: a plain drag (no editor open) shows the
# value in a box at the handle while the button is held, the box's text
# changing with the value; the release gives the field the keyboard.
live_box() {
  ui_mark
  ui_step "drag $1's $2, held"             held "$1" "$2" "$3" "$4"
  ui_expect_new "Drag value box $1 $2: " "$1 $2: the value in a box at the handle during the drag" 20
  # Its text at the drag's start, then the dragged values (they may wait
  # for the model while it computes the preview).
  local i
  for i in $(seq 1 100); do
    [ "$(count_new "Drag value box $1 $2: ")" -ge 2 ] && break
    sleep 0.2
  done
  [ "$(count_new "Drag value box $1 $2: ")" -ge 2 ] ||
    ui_fail "$1 $2: the box at the handle did not follow the dragged value"
  echo "ok   $1 $2: the box's text followed the value"
  no_new "Manipulator $1 $2 dragged to " "$1 $2: still dragging"
  no_new "Value box $1 $2 opened" "$1 $2: the drag opened no value editor"
  ui_step "release"                        release
  ui_expect_new "Manipulator $1 $2 dragged to " "$1 $2: released" 20
  ui_expect_new "Panel $1: the drag of $2 gives its field the keyboard: " "$1 $2: its field has the keyboard" 30
}

# editor command key: a click on the handle of input `key` without a drag
# opens the value editor.
editor() {
  ui_mark
  ui_step "click $1's $2"                  ui_click_logged "Manipulator $1 $2"
  ui_expect_new "Manipulator $1 $2 clicked without a drag: kept by the handle" "$1 $2: the click kept by the handle"
  ui_expect_new "Value box $1 $2 opened: " "$1 $2: the value editor opened"
}

# kept_through command key dx dy: with the value editor of `key` open, its
# handle dragged by dx, dy: the editor stays open, follows the value, no
# second box is drawn, and after the release it has the keyboard.
kept_through() {
  ui_mark
  ui_step "drag $1's $2 with its editor"   held "$1" "$2" "$3" "$4" "Arrow knob"
  ui_expect_new "Value box $1 $2 stays open for a drag of its handle" "$1 $2: the press kept the editor"
  ui_expect_new "Value box $1 $2 follows the drag: " "$1 $2: the editor's text follows the drag" 20
  no_new "Value box $1 $2 closed" "$1 $2: the editor stays open during the drag"
  no_new "Drag value box $1 $2: " "$1 $2: one box only, the editor"
  ui_step "release"                        release
  ui_expect_new "Manipulator $1 $2 dragged to " "$1 $2: released" 20
  ui_expect_new "Value box $1 $2 has the keyboard after the drag: " "$1 $2: the editor has the keyboard again" 30
  no_new "Value box $1 $2 closed" "$1 $2: the editor stays open after the release"
  no_new "Panel $1: the drag of $2 gives its field the keyboard" "$1 $2: the panel's field was not given the keyboard"
}

# replaced command key: 6 typed replaces the dragged value selected in the
# editor; Enter keeps 6 mm and gives the panel's field the keyboard.
replaced() {
  ui_mark
  xdotool type --delay 40 -- "6"
  ui_sync
  ui_step "Enter"                          ui_key Return
  ui_expect_new "Value box $1 $2 closed: 6 mm" "$1 $2: 6 replaced the dragged value, Enter kept 6 mm"
  ui_expect_new "Value box $1 $2: its panel field has the keyboard" "$1 $2: its panel field has the keyboard"
}

boxes() {
  local layout=$1
  shift
  echo "=== The value at a dragged handle, $layout"
  ui_start_app --open "$WORK/design.mitcad" "$@"
  ui_step "the Home view (search)"         ui_command "Home"
  ui_step "fit (F6)"                       ui_key F6
  ui_sync
  ui_wait_idle

  echo "--- 1. Extrude: the Distance in a box during a plain drag"
  ui_mark
  ui_step "extrude (E)"                    ui_key e
  ui_expect_new "Extrude Profiles: 1 profile" "F3's rectangle taken"
  ui_step "distance 10 mm"                 ui_type_in "Panel Extrude input distance" "10 mm"
  ui_expect_new "Preview Extrude: ok" "10 mm previewed" 30
  ui_expect_log "Manipulator Extrude distance at " "the distance's arrow" > /dev/null
  ui_wait_idle
  ui_focus_main
  live_box Extrude distance 0 25
  ui_wait_idle
  # As before: the first key typed opens the editor at the arrow.
  ui_mark
  xdotool type --delay 40 -- "7"
  ui_sync
  ui_expect_new "Value box Extrude distance opened by typing: 7" "7 typed opened the editor at the arrow"
  ui_step "Enter"                          ui_key Return
  ui_expect_new "Value box Extrude distance closed: 7 mm" "Enter kept 7 mm"
  ui_expect_new "Preview Extrude: ok" "7 mm previewed" 30
  ui_wait_idle

  echo "--- 2. Extrude: the editor kept open through a drag of its arrow"
  ui_focus_main
  editor Extrude distance
  ui_key ctrl+a
  xdotool type --delay 40 -- "5 mm"
  ui_expect_new "Extrude Distance: 5 mm = 5 mm" "5 mm typed in the editor"
  ui_wait_idle
  kept_through Extrude distance 0 -30
  ui_wait_idle
  replaced Extrude distance
  ui_expect_new "Preview Extrude: ok" "6 mm previewed" 30
  ui_wait_idle
  # Esc after the drag: the value from before the editor opened.
  ui_focus_main
  editor Extrude distance
  ui_key ctrl+a
  xdotool type --delay 40 -- "9 mm"
  ui_expect_new "Extrude Distance: 9 mm = 9 mm" "9 mm typed in the editor"
  ui_wait_idle
  kept_through Extrude distance 0 20
  ui_wait_idle
  ui_mark
  ui_step "Esc"                            ui_key Escape
  ui_expect_new "Value box Extrude distance closed: 6 mm" "Esc put back 6 mm, the value before the editor"
  ui_expect_new "Extrude Distance: 6 mm = 6 mm" "Distance is 6 mm again"
  no_new "Command Extrude cancelled" "Esc did not cancel the command"
  ui_wait_idle
  ui_focus_main
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Extrude cancelled" "Extrude cancelled"
  ui_wait_idle

  echo "--- 3. Fillet: the Radius arrow"
  ui_mark
  ui_step "fillet (F)"                     ui_key f
  ui_step "pick the top front edge"        ui_click_pick "edge F1.b0/$TOP_FRONT"
  ui_expect_new "Fillet Edges: 1 edge" "the edge picked"
  ui_expect_new "Manipulator Fillet sets.0.radius at " "Radius has an arrow"
  ui_expect_new "Preview Fillet: ok" "previewed" 30
  ui_wait_idle
  ui_focus_main
  # Down and right, along the arrow: a larger radius (up and left would
  # make it negative).
  live_box Fillet sets.0.radius 6 8
  ui_wait_idle
  # A plain drag leaves no editor open: a click in the view still picks.
  # The edge at x = 0: the field has the keyboard, so the sketch's
  # parameter labels are shown (a click on one would put its name in the
  # field), and they lie at the rectangle's front and right sides.
  ui_mark
  ui_step "pick the top left edge"         ui_click_pick "edge F1.b0/E{F1:side3|F1:top}"
  ui_expect_new "Fillet Edges: 2 edges" "a click in the view after a plain drag picks"
  no_new "Value box Fillet " "the click opened no value editor"
  ui_expect_new "Preview Fillet: ok" "both edges previewed" 30
  ui_wait_idle
  ui_focus_main
  editor Fillet sets.0.radius
  ui_key ctrl+a
  xdotool type --delay 40 -- "5"
  ui_sync
  ui_wait_idle
  kept_through Fillet sets.0.radius 6 8
  ui_wait_idle
  replaced Fillet sets.0.radius
  ui_expect_new "Preview Fillet: ok" "6 mm previewed" 30
  ui_wait_idle
  ui_focus_main
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Fillet cancelled" "Fillet cancelled"
  ui_wait_idle

  echo "--- 4. Revolve: the Angle ring"
  ui_mark
  ui_step "revolve (search)"               ui_command "Revolve"
  ui_expect_new "Revolve Profiles: 1 profile" "F3's rectangle taken"
  ui_step "the axis input"                 ui_click_logged "Panel Revolve input axis"
  ui_show_origin
  # By its Browser row: a block's edge covers the axis in the view, and is picked there (mitcad#7716).
  ui_pick_origin_row Y
  ui_expect_log "Revolve Axis: 1 axis [axis y]" "Y axis picked"
  ui_step "Angle"                          ui_choose "Panel Revolve input type" 1
  ui_expect_log "Manipulator Revolve angle at" "the angle has a ring"
  ui_wait_idle
  ui_focus_main
  live_box Revolve angle 30 30
  ui_wait_idle
  ui_focus_main
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Revolve cancelled" "Revolve cancelled"
  ui_stop_app
}

ui_start_display
ui_origin_in_millimeters

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  boxes "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  boxes "Docked" --chrome=docked
fi

ui_finish "UI value box at a dragged handle"
