#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/ManipulatorOverlay.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPresenter.hpp
# check-all sources: app/framework/ParameterField.cpp tools/cli tools/ui-scripts/handle-field-focus.json
# Numeric handles and their panel fields (mitcad#3828, GitHub
# mitcad/Mitcad#1322 and #1325) through the real UI, on a design that
# mitcad-cli makes: a 40 x 40 x 20 mm box (F1, body F1.b0), a plane 20 mm
# up (F2) and on it a sketch (F3) with a 20 x 10 mm rectangle over the box.
#   1. Extrude (E, F3's rectangle): Distance typed 10 mm into its field
#      clicked in the panel (the typing stays in the panel, mitcad#4142),
#      its arrow dragged up and released: the Distance field takes the
#      keyboard, and typing 12 mm with no click opens the value editor at
#      the arrow (mitcad#4142) with 12 mm, which Enter keeps and previews.
#      Start set to Offset, the Offset arrow dragged: the Offset field takes
#      it ("Extrude Offset: 4 = 4 mm" after typing 4 at the arrow).
#      Direction Two Sides, the second arrow dragged: Distance 2's field
#      takes it.
#   2. A click on the Distance arrow without a drag opens the value editor
#      over the 3D View with Distance's text; the panel's Distance label is
#      highlighted while it is open. 14 mm and Enter: kept, previewed, the
#      label plain again, the panel's field has the keyboard. Distance 2's
#      editor: 12 mm and a press in the 3D View away from the handles keep
#      it, the press picks nothing. Esc puts a value typed back; a text
#      that is no value is refused on Enter and stays; an expression
#      (10 mm + 5 mm) is kept as typed. The distances stay at 15 mm or
#      less: a longer arrow reaches up under the Floating layout's toolbar
#      card, where a click on it opens a toolbar menu instead.
#   3. Fillet on the box's top front edge: its Radius (a row of the Sets
#      list, sets.0.radius) dragged: the row's field takes the keyboard,
#      3 mm typed goes to the editor at the arrow.
#   4. Revolve of F3's rectangle about the Y axis: the Angle ring dragged:
#      Angle's field takes the keyboard, 60 typed opens the editor at the
#      ring and Enter keeps 60°; the ring clicked: the editor opens with
#      the angle, 45 and Enter keep 45°.
#   5. Typing with no click (mitcad#4142, GitHub #1371): Fillet's Radius
#      has the keyboard once its edge is picked, a click on a second edge
#      still picks it and opens nothing, 4 typed opens the editor at the
#      Radius arrow; Extrude opened with the rectangle taken, 25 typed
#      opens the editor at the Distance arrow, Enter gives Distance 25 mm
#      and its preview and does not finish the command, the field it gives
#      the keyboard back types 8 mm in the panel, Enter there is OK.
#   6. With every recompute held back (MITCAD_TEST_RECOMPUTE_DELAY_MS),
#      the Distance arrow dragged and released while its last value still
#      waits for the model: the field takes the keyboard once that value is
#      in it, and typing then opens the editor with the typed value, which
#      replaces the dragged one. Enter in the editor while 24's preview
#      computes: 24 mm comes to the field after the keyboard, and 23 mm
#      typed there replaces it whole (mitcad#6850).
# In the Floating and the Docked layout. The other handles and cases
# (Surface Extrude, Revolve's Angle 2, Free Move, Edit Form, signed and
# zero distances, a modal dialog, disabled, hidden and folded fields, the
# editor's parameter tools, a small window at a large text size):
# tools/ui-handle-field-focus-cases-test.sh (mitcad#3917).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-handle-field-focus-test.sh
source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-handle-field-focus.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

TOP_FRONT='E{F1:side0|F1:top}'
"$CLI" run "$ROOT/tools/ui-scripts/handle-field-focus.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

no_new() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1" && ui_fail "$2"
  echo "ok   $2"
}

# typed_into id text: types the text with no click first (into what has
# the keyboard) and checks that the panel's field `id` then holds exactly
# it: the field had the keyboard and its whole text was selected.
typed_into() {
  local from typed
  from=$(wc -l < "$UI_LOG")
  xdotool type --delay 40 -- "$2"
  ui_sync
  typed=$(ui_typed_since "$from" "Panel field $1: ")
  [ "$typed" = "$2" ] || ui_fail "typing after the release: the $1 field has '$typed', not '$2'"
  echo "ok   typing replaced the $1 field's text: $2"
}

# typed_at_handle command key text value-line closed: types the text with no
# click first into the panel field that has the keyboard by itself (after
# the picks, as the panel opens, after a drag); its first key opens the
# value editor at the input's arrow or ring (mitcad#4142), which takes the
# rest, and the panel's field types none of it. The value-line (if any) is
# what the session logs for the typed value; Enter then closes the editor
# with the text `closed` and gives the panel's field the keyboard.
typed_at_handle() {
  ui_mark
  xdotool type --delay 40 -- "$3"
  ui_sync
  ui_expect_new "Value box $1 $2 opened by typing: ${3:0:1}" "$1 $2: typing opened the value editor at its handle"
  ui_expect_new "Value box $1 $2 placed " "$1 $2: the editor placed in the 3D View"
  ui_expect_new "Panel $1 label $2 highlighted: " "$1 $2: its label highlighted"
  [ -n "$4" ] && ui_expect_new "$4" "$1 $2: $3 typed in the editor" 30
  no_new "Panel field $2: " "$1 $2: the panel's field typed nothing"
  ui_step "Enter"                          ui_key Return
  ui_expect_new "Value box $1 $2 closed: $5" "$1 $2: Enter kept $5"
  ui_expect_new "Panel $1 label $2 unhighlighted: " "$1 $2: the label plain again"
  ui_expect_new "Value box $1 $2: its panel field has the keyboard" "$1 $2: its panel field has the keyboard again"
}

# drag_told command key: the release logs the drag's end before the step's
# sync is answered. When it did not, what the application said since the mark
# is printed, without the panel's places, which fill the lines ui_fail shows:
# whether the drag began ("Handle drag"), what ended it ("Handle let go",
# "Manipulator:") and what the panel said meanwhile (W-504).
drag_told() {
  local since
  since=$(tail -n +$((UI_MARK + 1)) "$UI_LOG")
  [[ $since == *"Manipulator $1 $2 dragged to "* ]] && return
  echo "the application's log of the drag of $1's $2:"
  grep -vE '^Panel .* at -?[0-9]+,-?[0-9]+( \(hidden\))?$' <<< "$since" | head -n 200
}

# released command key dx dy: drags the handle of input `key` by dx, dy
# pixels and checks that its panel field takes the keyboard.
released() {
  ui_mark
  ui_step "drag $1's $2"                   ui_drag_from "Manipulator $1 $2" "$3" "$4"
  drag_told "$1" "$2"
  ui_expect_new "Manipulator $1 $2 dragged to " "$1 $2: dragged" 20
  ui_expect_new "Panel $1: the drag of $2 gives its field the keyboard: " "$1 $2: its field has the keyboard" 30
}

# editor command key: a click on the handle of input `key` without a drag
# opens the value editor; the panel's label of the input is highlighted.
editor() {
  ui_mark
  ui_step "click $1's $2"                  ui_click_logged "Manipulator $1 $2"
  ui_expect_new "Manipulator $1 $2 clicked without a drag: kept by the handle" "$1 $2: the click kept by the handle"
  ui_expect_new "Value box $1 $2 opened: " "$1 $2: the value editor opened"
  ui_expect_new "Panel $1 label $2 highlighted: " "$1 $2: its label highlighted"
  no_new "dragged to" "$1 $2: the click dragged nothing"
}

handles() {
  local layout=$1
  shift
  echo "=== Numeric handles and their fields, $layout"
  ui_start_app --open "$WORK/design.mitcad" "$@"
  ui_step "the Home view (search)"         ui_command "Home"
  ui_step "fit (F6)"                       ui_key F6
  ui_sync
  ui_wait_idle

  echo "--- 1. Extrude: a released arrow gives its field the keyboard (GitHub #1322)"
  ui_mark
  ui_step "extrude (E)"                    ui_key e
  ui_expect_new "Extrude Profiles: 1 profile" "F3's rectangle taken"
  ui_step "distance 10"                    ui_type_in "Panel Extrude input distance" "10"
  ui_expect_new "Preview Extrude: ok" "10 mm previewed" 30
  # A field clicked in the panel keeps its typing there (mitcad#4142).
  no_new "Value box Extrude distance opened" "the clicked Distance field typed in the panel"
  ui_expect_log "Manipulator Extrude distance at " "the distance's arrow" > /dev/null
  ui_wait_idle
  ui_focus_main
  released Extrude distance 0 -60
  ui_wait_idle
  typed_at_handle Extrude distance "12 mm" "Extrude Distance: 12 mm = 12 mm" "12 mm"
  ui_expect_new "Preview Extrude: ok" "12 mm previewed" 30
  ui_wait_idle

  ui_step "Offset start"                   ui_click_logged "Panel Extrude input start=offset"
  ui_expect_log "Manipulator Extrude start_offset at " "Offset has an arrow" > /dev/null
  ui_wait_idle
  ui_focus_main
  released Extrude start_offset 0 -30
  ui_wait_idle
  typed_at_handle Extrude start_offset "4" "Extrude Offset: 4 = 4 mm" "4 mm"
  ui_wait_idle

  ui_step "Two Sides"                      ui_click_logged "Panel Extrude input direction=two_sides"
  ui_expect_log "Manipulator Extrude distance2 at " "Distance 2 has an arrow" > /dev/null
  ui_wait_idle
  ui_focus_main
  released Extrude distance2 0 40
  ui_wait_idle
  typed_at_handle Extrude distance2 "6 mm" "Extrude Distance 2: 6 mm = 6 mm" "6 mm"
  ui_expect_new "Preview Extrude: ok" "6 mm previewed" 30
  ui_wait_idle

  echo "--- 2. Extrude: the value editor at a clicked arrow (GitHub #1325)"
  ui_focus_main
  editor Extrude distance
  ui_mark
  ui_key ctrl+a
  xdotool type --delay 40 -- "14 mm"
  ui_expect_new "Extrude Distance: 14 mm = 14 mm" "14 mm typed in the editor"
  ui_step "Enter"                          ui_key Return
  ui_expect_new "Value box Extrude distance closed: 14 mm" "Enter kept 14 mm"
  ui_expect_new "Panel Extrude label distance unhighlighted: " "the label plain again"
  ui_expect_new "Value box Extrude distance: its panel field has the keyboard" "the Distance field has the keyboard"
  ui_expect_new "Preview Extrude: ok" "14 mm previewed" 30
  no_new "Added extrude" "Enter did not finish the command"
  ui_wait_idle
  ui_mark
  typed_into distance "13 mm"
  ui_wait_idle

  ui_focus_main
  editor Extrude distance2
  ui_mark
  ui_key ctrl+a
  xdotool type --delay 40 -- "12 mm"
  ui_expect_new "Extrude Distance 2: 12 mm = 12 mm" "12 mm typed in the editor"
  # Empty view in both layouts: right of the Floating layout's Browser
  # card, left of the navigation bar, below the box.
  ui_step "a press in the view"            ui_view_click 25 80
  ui_expect_new "Value box Extrude distance2: a press in the view keeps it" "the press kept the value"
  ui_expect_new "Value box Extrude distance2 closed: 12 mm" "the editor closed with 12 mm"
  ui_expect_new "Value box Extrude distance2: its panel field has the keyboard" "the Distance 2 field has the keyboard"
  no_new "Extrude Profiles: " "the press picked nothing"
  ui_wait_idle

  ui_focus_main
  editor Extrude distance
  ui_mark
  ui_key ctrl+a
  xdotool type --delay 40 -- "9 mm"
  ui_step "Esc"                            ui_key Escape
  ui_expect_new "Value box Extrude distance closed: 13 mm" "Esc put 13 mm back"
  ui_expect_new "Extrude Distance: 13 mm = 13 mm" "Distance is 13 mm again"
  ui_expect_new "Value box Extrude distance: its panel field has the keyboard" "the field has the keyboard after Esc"
  no_new "Command Extrude cancelled" "Esc did not cancel the command"
  ui_wait_idle

  ui_focus_main
  editor Extrude distance
  ui_mark
  ui_key ctrl+a
  xdotool type --delay 40 -- "10 mm +"
  # Refused once the model has evaluated it; Enter before that closes the
  # editor and the panel shows the error (valueBoxRefuses).
  ui_expect_new "Extrude Distance: 10 mm + is invalid: " "the text evaluated: no value" 30
  ui_step "Enter"                          ui_key Return
  ui_expect_new "Value box Extrude distance refused: 10 mm +" "a text that is no value is refused"
  no_new "Value box Extrude distance closed" "the editor stays open"
  ui_mark
  xdotool type --delay 40 -- " 5 mm"
  ui_expect_new "Extrude Distance: 10 mm + 5 mm = 15 mm" "the expression evaluated"
  ui_step "Enter"                          ui_key Return
  ui_expect_new "Value box Extrude distance closed: 10 mm + 5 mm" "the expression kept as typed"
  ui_expect_new "Preview Extrude: ok" "15 mm previewed" 30
  ui_wait_idle
  ui_focus_main
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Extrude cancelled" "Extrude cancelled"
  ui_wait_idle

  echo "--- 3. Fillet: a list row's field after its arrow's drag"
  ui_mark
  ui_step "fillet (F)"                     ui_key f
  ui_step "pick the top front edge"        ui_click_pick "edge F1.b0/$TOP_FRONT"
  ui_expect_new "Fillet Edges: 1 edge" "the edge picked"
  ui_expect_new "Manipulator Fillet sets.0.radius at " "Radius has an arrow"
  ui_expect_new "Preview Fillet: ok" "previewed" 30
  ui_wait_idle
  ui_focus_main
  released Fillet sets.0.radius 0 -25
  ui_wait_idle
  typed_at_handle Fillet sets.0.radius "3 mm" "" "3 mm"
  ui_expect_new "Preview Fillet: ok" "3 mm previewed" 30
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
  released Revolve angle 30 30
  ui_wait_idle
  # The ring's field given the keyboard by the drag: typing opens the
  # editor at the ring (mitcad#4142).
  typed_at_handle Revolve angle "60" "" "60°"
  ui_wait_idle
  ui_focus_main
  editor Revolve angle
  ui_mark
  ui_key ctrl+a
  xdotool type --delay 40 -- "45"
  ui_step "Enter"                          ui_key Return
  ui_expect_new "Value box Revolve angle closed: 45°" "45 kept as 45°"
  ui_expect_new "Value box Revolve angle: its panel field has the keyboard" "the Angle field has the keyboard"
  ui_wait_idle
  ui_focus_main
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Revolve cancelled" "Revolve cancelled"
  ui_wait_idle

  echo "--- 5. Typing with no click opens the value editor at the handle (mitcad#4142, GitHub #1371)"
  ui_focus_main
  ui_mark
  ui_step "fillet (F)"                     ui_key f
  ui_step "pick the top front edge"        ui_click_pick "edge F1.b0/$TOP_FRONT"
  ui_expect_new "Fillet Edges: 1 edge" "the edge picked"
  ui_expect_new "Manipulator Fillet sets.0.radius at " "Radius has an arrow"
  ui_expect_new "Preview Fillet: ok" "previewed" 30
  ui_wait_idle
  ui_focus_main
  # The Radius field has the keyboard once the edge is in; a click in the
  # 3D View before any typing still picks.
  ui_mark
  ui_step "pick the top right edge"        ui_click_pick "edge F1.b0/E{F1:side1|F1:top}"
  ui_expect_new "Fillet Edges: 2 edges" "a click in the view before typing picks"
  no_new "Value box Fillet " "the click opened no value editor"
  ui_expect_new "Preview Fillet: ok" "both edges previewed" 30
  ui_wait_idle
  ui_focus_main
  # 4, not 2: the editor opens on the default 2 mm, and the same value
  # would give no new preview.
  typed_at_handle Fillet sets.0.radius "4" "" "4 mm"
  ui_expect_new "Preview Fillet: ok" "4 mm previewed" 30
  no_new "Added fillet" "Enter in the editor did not finish Fillet"
  ui_wait_idle
  ui_focus_main
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command Fillet cancelled" "Fillet cancelled"
  ui_wait_idle

  ui_mark
  ui_step "extrude (E)"                    ui_key e
  ui_expect_new "Extrude Profiles: 1 profile" "F3's rectangle taken"
  ui_expect_new "Panel Extrude: first value field (distance) focused; focus widget the field" \
    "Distance has the keyboard as Extrude opens"
  ui_expect_new "Manipulator Extrude distance at " "the Distance arrow"
  # Distance starts at 0 mm: nothing to preview until a value comes.
  ui_expect_new "Preview Extrude: not built: " "no preview before a distance" 30
  ui_wait_idle
  ui_focus_main
  typed_at_handle Extrude distance "25" "Extrude Distance: 25 = 25 mm" "25 mm"
  ui_expect_new "Preview Extrude: ok" "25 mm previewed" 30
  no_new "Added extrude" "Enter in the editor did not finish Extrude"
  ui_wait_idle
  # The field the editor gave the keyboard back to types in the panel; Enter
  # there is OK.
  ui_mark
  typed_into distance "8 mm"
  no_new "Value box Extrude distance opened" "the field after the editor typed in the panel"
  ui_expect_new "Extrude Distance: 8 mm = 8 mm" "8 mm typed in the panel"
  ui_expect_new "Preview Extrude: ok" "8 mm previewed" 30
  ui_wait_idle
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Added extrude" "OK added the extrusion" 30
  ui_expect_new ", distance 8" "the typed 8 mm"
  ui_stop_app
}

delayed() {
  echo "=== The field after a drag whose value waits for the model"
  MITCAD_TEST_RECOMPUTE_DELAY_MS=700 ui_start_app --open "$WORK/design.mitcad" --chrome=floating
  ui_step "the Home view (search)"         ui_command "Home"
  ui_step "fit (F6)"                       ui_key F6
  ui_sync
  ui_wait_idle
  ui_mark
  ui_step "extrude (E)"                    ui_key e
  ui_expect_new "Extrude Profiles: 1 profile" "F3's rectangle taken"
  ui_step "distance 10"                    ui_type_in "Panel Extrude input distance" "10"
  ui_expect_new "Preview Extrude: ok" "10 mm previewed" 30
  ui_wait_idle
  ui_focus_main
  released Extrude distance 0 -60
  ui_wait_idle
  typed_at_handle Extrude distance "22 mm" "Extrude Distance: 22 mm = 22 mm" "22 mm"
  ui_expect_new "Preview Extrude: ok" "22 mm previewed" 30
  ui_wait_idle
  # Enter in the editor while its value's preview computes (mitcad#6850):
  # the kept 24 mm comes to the panel's field after the field has the
  # keyboard, and typing still replaces it whole.
  ui_focus_main
  editor Extrude distance
  ui_mark
  ui_key ctrl+a
  xdotool type --delay 40 -- "24"
  ui_expect_new "Computing preview started" "the preview computes" 30
  ui_key Return
  ui_expect_new "Value box Extrude distance closed: 24 mm" "Enter kept 24 mm while the preview computed"
  ui_expect_new "Value box Extrude distance: its panel field has the keyboard" "the Distance field has the keyboard"
  ui_expect_new "Extrude Distance: 24 mm = 24 mm" "24 mm taken after the preview" 30
  ui_expect_new "Preview Extrude: ok" "24 mm previewed" 30
  ui_wait_idle
  typed_into distance "23 mm"
  ui_expect_new "Extrude Distance: 23 mm = 23 mm" "23 mm typed in the panel" 30
  ui_wait_idle
  ui_mark
  ui_step "OK (Enter)"                     ui_key Return
  ui_expect_new "Added extrude" "OK added the extrusion" 30
  ui_expect_new ", distance 23" "the typed 23 mm, not the value kept before it"
  ui_stop_app
}

ui_start_display
ui_origin_in_millimeters

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  handles "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  handles "Docked" --chrome=docked
fi
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  delayed
fi

ui_finish "UI numeric handles and their panel fields"
