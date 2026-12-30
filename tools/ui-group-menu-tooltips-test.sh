#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/commands/FilletCommands.cpp app/commands/SketchCommands.cpp
# check-all sources: app/commands/TraceImageCommands.cpp app/render/RenderWorkspace.cpp
# Command tooltips in the toolbar groups' menus (mitcad#5524), through the
# real UI: the pointer rests on a command's row as a person's does, and Qt
# asks the menu for its tooltip after the usual delay. The menu logs what
# it shows ("Ribbon menu tooltip SOLID/MODIFY solid.fillet: Fillet: ...");
# it is the command's own tooltip, the one its toolbar button shows (the
# same action), with the shortcut, or its reason while it cannot run.
# In the Floating layout (in the Docked one in the test's Docked run,
# ui-group-menu-tooltips-docked):
#   - Solid › Modify ˅: the Fillet row, "Fillet: Rounds edges, each set of
#     edges with its own radius (F)";
#   - a sketch's Circles split button's arrow menu: the Center Diameter
#     Circle row with its key C;
#   - Create › Project / Intersect (opened with the keys) › Trace Image,
#     which cannot run while no image reference lies on the sketch's
#     plane: its reason, as on a button (mitcad#2446).
# Floating only: in a narrow window the » menu's first group's menu shows
# its command rows' tooltips (the same group menus).
# The Render workspace's groups (mitcad#5582), in either layout: the Output
# stage's Output ˅ menu, a plain menu of the workspace's, shows the Check
# Now row's tooltip, its toolbar button's (the same action); the menu logs
# it as the group menus do ("Ribbon menu tooltip renderOutput
# render-check: ...").
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-group-menu-tooltips-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

FILLET="Fillet: Rounds edges, each set of edges with its own radius (F)"
CIRCLE="Center Diameter Circle: A circle from its center and a point on it (C)"
TRACE="Trace Image: No image reference lies on the sketch's plane"
CHECK="Finds hidden bodies, bodies without an appearance, a missing image or folder"

# last_line "prefix": the last log line with the prefix, the text after it.
last_line() {
  grep -F -- "$1" "$UI_LOG" | tail -1 | awk -v p="$1" '{ print substr($0, index($0, p) + length(p)) }'
}

# expect_tooltip PATH ID TEXT DESCRIPTION: the menu PATH shown since the
# mark; the pointer rests on its command row ID, left of the row's ⋮ (its
# "Ribbon menu dots PATH ID at x,y"), until the menu's tooltip for it is
# logged: exactly TEXT, or with TEXT empty any "Name: description" (not
# "none").
expect_tooltip() {
  local at x y shown
  ui_expect_new "Ribbon menu dots $1 $2 at " "$4: the $2 row's place"
  at=$(ui_logged_at "Ribbon menu dots $1 $2") || ui_failed_within "$at"
  read -r x y <<< "$at"
  ui_step "rest on the $2 row"             xdotool mousemove $((x - 60 * UI_SCALE)) "$y"
  ui_expect_new "Ribbon menu tooltip $1 $2: " "$4: Qt asked the menu for the $2 row's tooltip"
  shown=$(last_line "Ribbon menu tooltip $1 $2: ")
  if [ -n "$3" ]; then
    [ "$shown" = "$3" ] || ui_fail "$4: the $2 row's tooltip is '$shown', expected '$3'"
  else
    [[ $shown != none && $shown == *": "* ]] || ui_fail "$4: the $2 row's tooltip is '$shown'"
  fi
  echo "ok   $4: the $2 row shows '$shown'"
}

# check_menus LAYOUT: a group's ˅ menu, a split button's arrow menu and a
# disabled command's row in a submenu.
check_menus() {
  local layout=$1
  echo "=== $layout"
  echo "--- Solid › Modify ˅"
  ui_mark
  ui_step "open the MODIFY menu"           ui_click_logged "Ribbon SOLID/MODIFY"
  ui_expect_new "Ribbon menu SOLID/MODIFY: " "$layout: the MODIFY menu opened"
  expect_tooltip SOLID/MODIFY solid.fillet "$FILLET" "$layout, Solid › Modify"
  ui_step "close it (Esc)"                 ui_key Escape

  echo "--- A split button's arrow menu"
  ui_mark
  ui_create_sketch
  ui_expect_new "Ribbon split SKETCH/CREATE/Circles arrow at" "$layout: the Circles split button"
  ui_mark
  ui_step "the Circles arrow"              ui_click_logged "Ribbon split SKETCH/CREATE/Circles arrow"
  ui_expect_new "Ribbon menu SKETCH/CREATE/Circles: " "$layout: the circle variants"
  expect_tooltip SKETCH/CREATE/Circles sketch.circle "$CIRCLE" "$layout, the Circles arrow"
  ui_step "close it (Esc)"                 ui_key Escape

  echo "--- A command that cannot run, in a submenu"
  ui_mark
  ui_step "open the CREATE menu"           ui_click_logged "Ribbon SKETCH/CREATE"
  ui_expect_new "Ribbon menu SKETCH/CREATE: " "$layout: the CREATE menu opened"
  # The last row is Sketch Dimension, the one before it Project / Intersect.
  ui_step "Project / Intersect (keys)"     ui_key End Up Right
  ui_expect_new "Ribbon menu SKETCH/CREATE/References: " "$layout: the Project / Intersect submenu"
  ui_expect_new "Ribbon menu disabled SKETCH/CREATE/References: " "$layout: Trace Image cannot run"
  expect_tooltip SKETCH/CREATE/References sketch.trace_image "$TRACE" "$layout, Create › Project / Intersect"
  ui_step "close the menus (Esc)"          ui_key Escape Escape
}

# more_menu: the Floating toolbar panel in a narrow window; the » menu's
# first group opened with the keys.
more_menu() {
  local width more line path id
  echo "--- The » menu"
  for width in 760 640 540; do
    ui_step "a $width px window"           xdotool windowsize "$UI_WINDOW" "$width" 800
    ui_sync
    ui_sync
    more=$(last_line "Ribbon more SOLID: ")
    case "$more" in "" | none | SELECT) ;; *) break ;; esac
  done
  case "$more" in "" | none | SELECT) ui_fail "no group with commands in the » menu: '$more'" ;; esac
  echo "ok   the » holds $more"
  ui_mark
  ui_step "open the » menu"                ui_click_logged "Ribbon more SOLID"
  ui_expect_new "Ribbon more menu SOLID: " "the » menu opened"
  ui_step "its first group (keys)"         ui_key Down Right
  ui_expect_new "Ribbon menu dots SOLID/" "the first group's menu shown"
  line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -m1 "^Ribbon menu dots SOLID/")
  line=${line#Ribbon menu dots }
  path=${line%% *}
  line=${line#"$path "}
  id=${line%% *}
  expect_tooltip "$path" "$id" "" "Floating, the » menu's $path"
  ui_step "close the menus (Esc)"          ui_key Escape Escape
  ui_step "the tests' window"              xdotool windowsize "$UI_WINDOW" 1280 800
  ui_sync
  eval "$(xdotool getwindowgeometry --shell "$UI_WINDOW")"
}

# check_render LAYOUT: the Render workspace's Output stage, its Output
# group's ˅ menu (Ribbon::createContentGroup, mitcad#5582); the pointer
# rests on the Check Now row (its "Ribbon menu row renderOutput
# render-check at x,y") until the menu's tooltip for it is logged. Then the
# Design workspace again, its toolbar in place.
check_render() {
  local layout=$1 at x y shown
  echo "--- Render › Output ˅ ($layout)"
  ui_mark
  ui_step "the Render workspace"           ui_workspace RENDER
  ui_expect_new "Render stage Output at " "$layout: the Render stages in place"
  ui_mark
  ui_step "the Output stage"               ui_click_logged "Render stage Output"
  ui_expect_new "Render group Output caption at " "$layout: the Output group shown"
  ui_mark
  ui_step "open the Output menu"           ui_click_logged "Render group Output caption"
  ui_expect_new "Ribbon menu row renderOutput render-check at " "$layout: the Output menu opened"
  at=$(ui_logged_at "Ribbon menu row renderOutput render-check") || ui_failed_within "$at"
  read -r x y <<< "$at"
  ui_step "rest on the Check Now row"      xdotool mousemove "$x" "$y"
  ui_expect_new "Ribbon menu tooltip renderOutput render-check: " \
    "$layout, Render › Output: Qt asked the menu for the Check Now row's tooltip"
  shown=$(last_line "Ribbon menu tooltip renderOutput render-check: ")
  [ "$shown" = "$CHECK" ] ||
    ui_fail "$layout, Render › Output: the Check Now row's tooltip is '$shown', expected '$CHECK'"
  echo "ok   $layout, Render › Output: the Check Now row shows '$shown'"
  ui_step "close it (Esc)"                 ui_key Escape
  ui_mark
  ui_step "the Design workspace"           ui_workspace DESIGN
  ui_expect_new "Ribbon SOLID/MODIFY at " "$layout: the Solid tab's groups in place again"
}

ui_start_display
# One pass a run: Floating in the test's own, Docked in its Docked run; the
# start leaves the layout to the run (ui_start_app). With a start for each
# layout the test's own run checked Floating twice, once under Docked's name
# (mitcad#7882), so each pass checks which layout it got.
for layout in Docked Floating; do
  ui_layout_pass "$layout" || continue
  ui_start_app
  ui_expect_log "Chrome: ${layout,,}" "$layout: the window in that layout"
  if [ "$layout" = Floating ]; then
    more_menu
  fi
  check_render "$layout"
  # Last: it ends in a sketch, where the workspace cannot change.
  check_menus "$layout"
  ui_stop_app
done

ui_finish "UI group menu tooltips test"
