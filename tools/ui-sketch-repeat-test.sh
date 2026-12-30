#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/MainWindowContextMenu.cpp
# check-all sources: app/framework/DocumentSession.hpp app/commands/SketchCommands.cpp app/sketch tools/cli
# Repeat in the sketch's context menu (mitcad#2659, GitHub mitcad/Mitcad#719)
# through the real UI, in both layouts, on a design mitcad-cli makes: an
# empty sketch on XY (Sketch1, F1).
#   1. Sketch1 edited, nothing started yet: the right-click menu has no
#      Repeat.
#   2. 2-Point Circle (command search), a circle, Esc: the right-click
#      menu's first entry is Repeat 2-Point Circle; chosen, it starts the
#      tool again, which draws a second circle.
#   3. Line (L), ended by a right-click (the tool's Esc, as before): the
#      menu's first entry is now Repeat Line; Undo does not take its place.
#   4. Finish Sketch: the model's menu has no Repeat of a sketch tool.
#      Extrude (E) with the circles, OK: the model's menu repeats Extrude.
#   5. Sketch1 edited again: Repeat Line, not Extrude; Trim (T), ended by a
#      right-click: Repeat Trim; then Center to Center Slot the same way.
#   6. A new 3D sketch on XZ: a slot is no 3D sketch's, so no Repeat; Trim
#      (T), a 3D sketch's tool too (mitcad#6979), and Esc: Repeat Trim,
#      which starts the 3D sketch's Trim; Line (L) and Esc: Repeat Line,
#      which starts the 3D sketch's Line.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-repeat-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-sketch-repeat.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$WORK/design.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# The entries of the last "Context menu: ..." line since the mark.
menu_since() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Context menu: " | tail -1 | sed "s/.*Context menu: //"
}
# first_entry "entry" description: the menu logged last starts with it.
first_entry() {
  local menu
  menu=$(menu_since)
  [[ "$menu | " == "$1 | "* ]] || ui_fail "$2: the menu is '$menu'"
  echo "ok   $2"
}
# no_repeat description: the menu logged last has no Repeat entry.
no_repeat() {
  local menu
  menu=$(menu_since)
  [[ "| $menu" == *"| Repeat "* ]] && ui_fail "$1: the menu is '$menu'"
  echo "ok   $1"
}
# right_click x y: a right-click at a sketch point (mm), its menu logged.
right_click() {
  ui_sync
  ui_mark
  ui_step "right-click at ($1, $2)"       ui_sketch_click "$1" "$2" 3
  ui_expect_new "Context menu: " "the sketch's menu"
}
close_menu() {
  ui_step "Escape (close the menu)"       ui_key Escape
  ui_sync
}

repeat_steps() {
  local layout=$1
  echo "=== $layout"
  ui_start_app --chrome="$layout" --open "$WORK/design.mitcad"
  ui_expect_log "Timeline Sketch1 at" "$layout: the timeline is laid out"
  ui_double_click_expect "Timeline Sketch1" "Editing sketch F1 (Sketch1)" "$layout: Sketch1 is edited"
  ui_expect_new "Sketch view " "$layout: the sketch view is logged"

  echo "--- 1. Nothing started yet: no Repeat"
  right_click 40 40
  no_repeat "$layout: no sketch command to repeat yet"
  close_menu

  echo "--- 2. 2-Point Circle, then Repeat 2-Point Circle"
  ui_mark
  ui_step "2-Point Circle (search)"       ui_command "2-Point Circle"
  ui_expect_new "Sketch tool 2-Point Circle" "$layout: the tool started"
  ui_step "a diameter's first end"        ui_sketch_click -30 0
  ui_step "its second end"                ui_sketch_click -10 0
  ui_expect_new "Added circle, diameter 20 mm" "$layout: a circle"
  ui_mark
  ui_step "Esc (leave the tool)"          ui_key Escape
  ui_expect_new "Sketch tool ended: 2-Point Circle" "$layout: the tool ended"
  right_click 40 40
  first_entry "Repeat 2-Point Circle" "$layout: Repeat 2-Point Circle comes first"
  ui_mark
  ui_step "choose Repeat 2-Point Circle"  ui_menu_choose "Repeat 2-Point Circle"
  ui_expect_new "Repeat 2-Point Circle (sketch)" "$layout: Repeat chosen"
  ui_expect_new "Sketch tool 2-Point Circle" "$layout: a fresh 2-Point Circle"
  ui_step "a diameter's first end"        ui_sketch_click 10 0
  ui_step "its second end"                ui_sketch_click 30 0
  ui_expect_new "Added circle, diameter 20 mm" "$layout: a second circle"
  ui_mark
  ui_step "Esc (leave the tool)"          ui_key Escape
  ui_expect_new "Sketch tool ended: 2-Point Circle" "$layout: the tool ended again"

  echo "--- 3. Line: Repeat Line; Undo keeps it"
  ui_mark
  ui_step "Line (L)"                      ui_key l
  ui_expect_new "Sketch tool Line" "$layout: the Line tool started"
  ui_mark
  ui_step "right-click (the tool's Esc)"  ui_sketch_click 40 40 3
  ui_expect_new "Sketch right-click: Esc of the tool" "$layout: a right-click in a tool is still its Esc"
  ui_expect_new "Sketch tool ended: Line" "$layout: the Line tool ended"
  right_click 40 40
  first_entry "Repeat Line" "$layout: Repeat Line replaces Repeat 2-Point Circle"
  close_menu
  ui_mark
  ui_step "undo (Ctrl+Z)"                 ui_key ctrl+z
  ui_expect_new "Undo: " "$layout: the second circle undone"
  right_click 40 40
  first_entry "Repeat Line" "$layout: Undo does not take Repeat's place"
  close_menu

  echo "--- 4. The model's menu: no sketch Repeat; Extrude's Repeat"
  ui_mark
  ui_step "finish sketch (Ctrl+Enter)"    ui_key ctrl+Return
  ui_expect_new "Sketch finished" "$layout: Sketch1 finished"
  ui_sync
  ui_mark
  ui_step "right-click in the view"       ui_view_click 70 75 3
  ui_expect_new "Context menu: " "$layout: the model's menu"
  no_repeat "$layout: the model's menu repeats no sketch tool"
  close_menu
  ui_step "Escape (clear the selection)"  ui_key Escape
  ui_mark
  ui_step "extrude (E)"                   ui_key e
  ui_expect_new "Command Extrude started" "$layout: Extrude started"
  ui_step "distance 5"                    ui_type_in "Panel Extrude input distance" "5"
  ui_expect_new "Preview Extrude: ok" "$layout: previewed"
  ui_mark
  ui_step "OK (Enter in the field)"       ui_key Return
  ui_expect_new "Added extrude" "$layout: the extrusion is added"
  ui_sync
  ui_mark
  ui_step "right-click in the view"       ui_view_click 70 75 3
  ui_expect_new "Context menu: " "$layout: the model's menu"
  first_entry "Repeat Extrude" "$layout: the model's Repeat is Extrude's"
  close_menu
  ui_step "Escape (clear the selection)"  ui_key Escape

  echo "--- 5. Sketch1 again: Repeat Line, then Trim, then a slot"
  ui_double_click_expect "Timeline Sketch1" "Editing sketch F1 (Sketch1)" "$layout: Sketch1 is edited again"
  ui_expect_new "Sketch view " "$layout: the sketch view is logged"
  right_click 40 40
  first_entry "Repeat Line" "$layout: Extrude did not take the sketch's Repeat"
  close_menu
  ui_mark
  ui_step "Trim (T)"                      ui_key t
  ui_expect_new "Sketch tool Trim" "$layout: the Trim tool started"
  ui_mark
  ui_step "right-click (the tool's Esc)"  ui_sketch_click 40 40 3
  ui_expect_new "Sketch tool ended: Trim" "$layout: the Trim tool ended"
  right_click 40 40
  first_entry "Repeat Trim" "$layout: Repeat Trim comes first"
  close_menu
  ui_mark
  ui_step "slot (search)"                 ui_command "Center to Center Slot"
  ui_expect_new "Sketch tool Center to Center Slot" "$layout: the slot tool started"
  ui_mark
  ui_step "right-click (the tool's Esc)"  ui_sketch_click 40 40 3
  ui_expect_new "Sketch tool ended: Center to Center Slot" "$layout: the slot tool ended"
  right_click 40 40
  first_entry "Repeat Center to Center Slot" "$layout: Repeat Center to Center Slot comes first"
  close_menu
  ui_mark
  ui_step "finish sketch (Ctrl+Enter)"    ui_key ctrl+Return
  ui_expect_new "Sketch finished" "$layout: Sketch1 finished again"

  echo "--- 6. A 3D sketch: the slot is not offered, its Trim and Line are"
  ui_mark
  ui_step "create sketch (search)"        ui_command "Create Sketch"
  ui_expect_new "Create Sketch kind 3D at" "$layout: the 3D choice is on the card"
  ui_step "choose 3D"                     ui_click_logged "Create Sketch kind 3D"
  ui_expect_new "Create Sketch kind: 3D" "$layout: 3D chosen"
  ui_sync
  ui_step "pick XZ"                       ui_click_logged "Datum xz"
  ui_expect_new "3D sketch started on xz" "$layout: a new 3D sketch on XZ"
  ui_sync
  ui_mark
  # Left of the middle, below the ribbon: in the Floating layout the right
  # side of the view is under the 3D Sketch Palette's card, which takes a
  # click there (no view menu).
  ui_step "right-click in the view"       ui_view_click 45 30 3
  ui_expect_new "Context menu: " "$layout: the 3D sketch's menu"
  no_repeat "$layout: a slot, a 2D sketch tool, is not repeated in a 3D sketch"
  close_menu
  ui_mark
  ui_step "Trim (T)"                      ui_key t
  ui_expect_new "3D sketch tool Trim: started" "$layout: the 3D sketch's Trim started"
  ui_mark
  ui_step "Esc (leave the tool)"          ui_key Escape
  ui_expect_new "3D sketch tool Trim: stopped" "$layout: the 3D Trim ended"
  ui_sync
  ui_mark
  ui_step "right-click in the view"       ui_view_click 45 30 3
  ui_expect_new "Context menu: " "$layout: the 3D sketch's menu"
  first_entry "Repeat Trim" "$layout: Repeat Trim in the 3D sketch"
  ui_mark
  ui_step "choose Repeat Trim"            ui_menu_choose "Repeat Trim"
  ui_expect_new "Repeat Trim (sketch)" "$layout: Repeat chosen"
  ui_expect_new "3D sketch tool Trim: started" "$layout: the 3D sketch's Trim started again"
  ui_mark
  ui_step "Esc (leave the tool)"          ui_key Escape
  ui_expect_new "3D sketch tool Trim: stopped" "$layout: the 3D Trim ended again"
  ui_mark
  ui_step "Line (L)"                      ui_key l
  ui_expect_new "3D sketch tool Line: started" "$layout: the 3D sketch's Line started"
  ui_mark
  ui_step "Esc (leave the tool)"          ui_key Escape
  ui_expect_new "3D sketch tool Line: stopped" "$layout: the 3D Line ended"
  ui_sync
  ui_mark
  ui_step "right-click in the view"       ui_view_click 45 30 3
  ui_expect_new "Context menu: " "$layout: the 3D sketch's menu"
  first_entry "Repeat Line" "$layout: Repeat Line in the 3D sketch"
  ui_mark
  ui_step "choose Repeat Line"            ui_menu_choose "Repeat Line"
  ui_expect_new "Repeat Line (sketch)" "$layout: Repeat chosen"
  ui_expect_new "3D sketch tool Line: started" "$layout: the 3D sketch's Line started again"
  ui_mark
  ui_step "Esc (leave the tool)"          ui_key Escape
  ui_expect_new "3D sketch tool Line: stopped" "$layout: the 3D Line ended again"

  grep -q "Recompute failed" "$UI_LOG" && ui_fail "$layout: a recompute failed"
  ui_crashed && ui_fail "$layout: the application crashed"
  ui_stop_app
}

ui_start_display
repeat_steps floating
if ui_layout_part docked; then
  repeat_steps docked
fi
ui_finish "Repeat in the sketch's context menu"
