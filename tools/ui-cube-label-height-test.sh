#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewController.cpp app/view/ViewController.hpp
# check-all sources: app/view/ViewCube.cpp app/view/ViewCube.hpp app/view/ViewCubeLabel.cpp app/view/ViewCubeLabel.hpp
# check-all sources: app/framework/TestDriverViewPixels.cpp tools/ui-scripts/cube-label-height.mitcad-ui
# The height of the orientation cube's face names (mitcad#3131, GitHub
# mitcad/Mitcad#1075) through the real UI, the input script
# tools/ui-scripts/cube-label-height.mitcad-ui, in the Floating and the
# Docked layout: Preferences > Display > Label height at 110 % and 150 %
# saved and drawn (Cancel puts the old one back), in the light and the dark
# glass, at Cube Size 75 %, 100 % and 150 %; at 100 % the view is as before
# the setting, and a click on the cube's top face still turns the view to
# Top. The view's pictures are kept in build/ui-cube-label-height/
# (overwritten by the next run).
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
export MITCAD_TEST_INPUT=$here/ui-scripts/cube-label-height.mitcad-ui

# run_layout chrome: the script in that layout.
run_layout() {
  echo "--- the $1 layout"
  export MITCAD_TEST_CHROME=$1
  ui_start_app --ui=qt --no-mcp --chrome="$1"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "cube label height driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Preferences: orientation cube label height 110 %' "$1: 110 % saved"
  ui_expect_log 'Preferences: orientation cube label height 150 %' "$1: 150 % saved"
  ui_expect_log 'Orientation cube size 75 %' "$1: the cube at 75 %"
  ui_expect_log 'Orientation cube size 150 %' "$1: the cube at 150 %"
  ui_expect_log 'TestDriver: done' "$1: the script ran to its end"
  local picture
  for picture in light-label-100-size-100 light-label-110-size-100 light-label-150-size-100 \
    dark-label-150-size-100 dark-label-150-size-75 dark-label-150-size-150 dark-label-100-size-100; do
    [ -s "$work/$1-$picture.png" ] || ui_fail "$1: no picture $picture"
  done
  echo "ok   $1: the pictures in $work"
}

ui_start_display
run_layout floating
run_layout docked
ui_finish 'UI cube label height'
