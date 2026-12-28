#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/framework/CommandLayout.cpp
# check-all sources: app/framework/CommandLayout.hpp app/framework/ToolbarPins.cpp app/framework/ToolbarPins.hpp
# check-all sources: tools/ui-scripts/toolbar-button-order.mitcad-ui
# check-all sources: tools/ui-scripts/toolbar-button-order-restart.mitcad-ui
# A toolbar group's buttons reordered by their right-click's Move Button
# Left and Move Button Right (mitcad#3396, GitHub #1005) through the real
# UI, the input scripts tools/ui-scripts/toolbar-button-order.mitcad-ui and
# toolbar-button-order-restart.mitcad-ui, in the Floating and the Docked
# layout: in Sketch › Create the first button has no Move Button Left and
# the last no Move Button Right; the Arcs split button moved right after
# Lines (the group's menu keeps its order); a command pinned in the group
# and one moved there with its pin come last and are moved left; after a
# restart the order is kept, Reset This Group from a button's right-click
# menu (mitcad#6257) asks and gives the default's back and
# Restore Default Layout clears the rest.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-toolbar-button-order-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
ui_start_display

# run_script <script> <floating|docked>: one of the scripts in that layout,
# on the settings the runs share.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$2"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "toolbar button order driver timed out ($1, $2)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the toolbar button order ($1, $2)"
}

# run_layout <floating|docked>: both scripts, the second after a restart.
run_layout() {
  run_script toolbar-button-order "$1"
  ui_expect_log 'Ribbon group SKETCH/CREATE button order: submenu:Lines, submenu:Arcs, sketch.point, submenu:Rectangles' "Arcs right after Lines ($1)"
  ui_expect_log 'Layout: moved sketch.chamfer from SKETCH/MODIFY to SKETCH/CREATE' "Chamfer moved to Create ($1)"
  run_script toolbar-button-order-restart "$1"
  ui_expect_log 'Ribbon group SKETCH/CREATE button order: submenu:Lines, submenu:Arcs, sketch.point, submenu:Rectangles, submenu:Circles, sketch.circle_2pt, sketch.chamfer, sketch.dimension' "the order kept after a restart ($1)"
  ui_expect_log 'Toolbar group reset: SKETCH/CREATE' "the group reset from a button's menu ($1)"
  ui_expect_log 'Preferences: layout restored to the default' "the default restored ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Toolbar button order'
