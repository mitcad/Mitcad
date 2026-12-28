#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewController.cpp app/view/ViewController.hpp
# check-all sources: app/view/ViewCube.cpp app/view/ViewCube.hpp app/view/ViewCubeLabel.cpp app/view/ViewCubeLabel.hpp
# check-all sources: app/view/PreferencesRestore.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/cube-style.mitcad-ui
# The orientation cube's Style (mitcad#4774, GitHub mitcad/Mitcad#1638)
# through the real UI, the shared input script
# tools/ui-scripts/cube-style.mitcad-ui (also run by
# app.ui-windows-cube-style), in the Floating and the Docked layout:
# Preferences > 3D View > Style Plain drawn at once and put back by Cancel,
# saved with OK, over a white and a dark background, the hover on a face,
# an edge and a corner, Glass again as before, and a click on the top face
# in Plain still turning the view to Top. The view's pictures are kept in
# build/ui-cube-style${UI_PASS_SUFFIX-}/ (overwritten by the next run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-style-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
work=$root/build/ui-cube-style${UI_PASS_SUFFIX-}
mkdir -p "$work"
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50 MITCAD_LOG_ORIENTATION_CUBE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/cube-style.mitcad-ui
ui_start_display

# run_layout chrome: the script in that layout, until its end.
run_layout() {
  echo "--- the $1 layout"
  export MITCAD_TEST_CHROME=$1
  ui_start_app --ui=qt --no-mcp --chrome="$1"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "cube style driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Orientation cube style plain' "$1: Plain drawn"
  ui_expect_log 'Orientation cube style glass' "$1: Glass drawn again"
  ui_expect_log 'Preferences: orientation cube style plain' "$1: Plain saved"
  ui_expect_log 'Preferences: orientation cube style glass' "$1: Glass saved again"
  ui_expect_log 'TestDriver: done' "$1: the orientation cube's style"
  local picture
  for picture in light-glass light-plain dark-plain; do
    [ -s "$work/$1-$picture.png" ] || ui_fail "$1: no picture $picture"
  done
  echo "ok   $1: the pictures in $work"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI cube style'
