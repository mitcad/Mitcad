#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewController.cpp app/view/ViewController.hpp
# check-all sources: app/view/ViewCube.cpp app/view/ViewCube.hpp app/view/ViewCubeLabel.cpp app/view/ViewCubeLabel.hpp
# check-all sources: app/framework/TestDriverViewPixels.cpp tools/ui-scripts/cube-label-height.mitcad-ui
# check-all sources: tools/ui-scripts/cube-label-height-restart.mitcad-ui app/framework/CompactView.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/MainWindow.cpp
# The height of the orientation cube's face names (mitcad#3131, GitHub
# mitcad/Mitcad#1075) through the real UI, the input script
# tools/ui-scripts/cube-label-height.mitcad-ui, in the Floating and the
# Docked layout: Preferences > Display > Label height at 110 % and 150 %
# saved and drawn (Cancel puts the old one back), in the light and the dark
# glass, at Cube Size 75 %, 100 % and 150 %; at 100 % the view is as before
# the setting, and a click on the cube's top face still turns the view to
# Top. Then, in each layout, the settings of GitHub mitcad/Mitcad#1117
# (mitcad#3290: Follow the View, Size 75 %, Label height 150 %, Compact
# view on) saved and the application started again with
# tools/ui-scripts/cube-label-height-restart.mitcad-ui: the view draws the
# saved height at once, the FRONT face's letters taller at 150 % than at
# 100 % and as wide, Cancel puts 150 % back, Compact view's tooltip says
# what it does in the layout, and its cube is nested beside the tabs in the
# Floating layout and stays below the rows in the Docked one. The view's
# pictures are kept in build/ui-cube-label-height/ (overwritten by the next
# run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-label-height-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
work=$root/build/ui-cube-label-height
mkdir -p "$work"
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50 MITCAD_LOG_ORIENTATION_CUBE=1

# run_script chrome script: the application in that layout with that input
# script, until the script's end.
run_script() {
  export MITCAD_TEST_CHROME=$1
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  ui_start_app --ui=qt --no-mcp --chrome="$1"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "cube label height driver timed out ($1, $2)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1, $2)"; exit 1; }
  UI_RUNNER=""
}

# run_layout chrome: the scripts in that layout, the second after a restart.
run_layout() {
  echo "--- the $1 layout"
  run_script "$1" cube-label-height.mitcad-ui
  ui_expect_log 'Preferences: orientation cube label height 110 %' "$1: 110 % saved"
  ui_expect_log 'Preferences: orientation cube label height 150 %' "$1: 150 % saved"
  ui_expect_log 'Orientation cube size 75 %' "$1: the cube at 75 %"
  ui_expect_log 'Orientation cube size 150 %' "$1: the cube at 150 %"
  ui_expect_log 'Preferences: compact view on' "$1: Compact view saved on for the restart"
  ui_expect_log 'TestDriver: done' "$1: the script ran to its end"
  local picture
  for picture in light-label-100-size-100 light-label-110-size-100 light-label-150-size-100 \
    dark-label-150-size-100 dark-label-150-size-75 dark-label-150-size-150 dark-label-100-size-100 \
    before-restart; do
    [ -s "$work/$1-$picture.png" ] || ui_fail "$1: no picture $picture"
  done
  # After the restart (mitcad#3290): Compact view's tooltip and the cube's
  # corner with it on, as the layout has them.
  if [ "$1" = floating ]; then
    export MITCAD_TEST_COMPACT_TIP='Moves Command Search left and the cube up by the tabs, with room and the cube at the upper right'
    export MITCAD_TEST_COMPACT_CORNER=nested
  else
    export MITCAD_TEST_COMPACT_TIP='Only the Floating layout moves Command Search and the orientation cube; this layout keeps them'
    export MITCAD_TEST_COMPACT_CORNER=below
  fi
  run_script "$1" cube-label-height-restart.mitcad-ui
  ui_expect_log 'Orientation cube face texture FRONT: label height 150 %, ' "$1: 150 % drawn after the restart"
  ui_expect_log 'Orientation cube face texture FRONT: label height 100 %, ' "$1: 100 % previewed"
  ui_expect_log 'TestDriver: cube corner: ' "$1: the cube's corner checked with Compact view on"
  ui_expect_log 'Preferences: compact view off' "$1: the defaults again"
  ui_expect_log 'TestDriver: done' "$1: the restart script ran to its end"
  [ -s "$work/$1-after-restart.png" ] || ui_fail "$1: no picture after-restart"
  echo "ok   $1: the pictures in $work"
}

ui_start_display
run_layout floating
run_layout docked
ui_finish 'UI cube label height'
