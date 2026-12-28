#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/OcctViewerCubeNavigate.cpp app/OcctViewerCubePlace.cpp
# check-all sources: app/view/Navigation.hpp app/view/ViewCube.cpp app/framework/FloatingLayout.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverNavigation.cpp
# check-all sources: app/platform/PrecisionTouchpad.hpp app/platform/PrecisionTouchpadReports.hpp
# check-all sources: app/icons/view-pan.svg app/icons/view-zoom.svg
# check-all sources: tools/ui-scripts/cube-navigate.mitcad-ui tools/ui-scripts/cube-navigate-docked.mitcad-ui
# The orientation cube's Pan and Zoom controls (mitcad#3794, GitHub
# mitcad/Mitcad#1307) and the default mapping's two-finger pan (GitHub
# mitcad/Mitcad#1312) through the real UI on the demo block:
#   - Floating (tools/ui-scripts/cube-navigate.mitcad-ui): both controls in
#     the corner in oblique and face views, clear of Home, the arrows and
#     the handle; drags of Pan and Zoom through the window, a click, a
#     release far away; each case through application events (mappings,
#     speeds, cut-off and lost releases) and the default mapping's
#     two-finger pan; Cube Size 75 % and 150 %; the Command card; a narrow
#     and a wide window; Compact view nested and its fallback; the cube
#     moved to the lower left and reset;
#   - Docked (tools/ui-scripts/cube-navigate-docked.mitcad-ui): the same
#     controls, drags, a click, 150 % and the moved cube.
#
# Its time (mitcad#6550: over 110 s on a loaded machine) went into some 350
# frames of the software renderer, four samples each, and into the driver's
# ticks and pauses: hence the settings below.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-navigate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
# No multisampling (as mitcad#5989): the test reads logged places, the
# camera and the widgets' geometry, never the view's pixels. The samples are
# drawn by the UI tests that read pixels.
export MITCAD_VIEWPORT_AA=off
# A 10 ms tick and a 60 ms settle after an input, in place of 50 and 250 ms
# (as tools/ui-cube-body-test.sh): the scripts wait for what each step shows
# (a logged place, the view at rest), not for a time.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
# Four moves a drag instead of eight, a window frame each.
export MITCAD_TEST_DRAG_STEPS=4
export MITCAD_LOG_ORIENTATION_CUBE=1
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "=== $chrome"
  if [ "$chrome" = floating ]; then
    export MITCAD_TEST_INPUT=$here/ui-scripts/cube-navigate.mitcad-ui
  else
    export MITCAD_TEST_INPUT=$here/ui-scripts/cube-navigate-docked.mitcad-ui
  fi
  ui_start_app --ui=qt --no-mcp --demo --chrome="$chrome"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: cube navigate driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: cube navigate driver failed"; exit 1; }
  ui_expect_log 'Orientation cube Pan control moved the view' "$chrome: a drag of Pan moved the view"
  ui_expect_log 'Orientation cube Zoom control moved the view' "$chrome: a drag of Zoom moved the view"
  ui_expect_log 'Cube navigate controls: Pan panned in three mappings' \
    "$chrome: the controls' cases through application events"
  if [ "$chrome" = floating ]; then
    ui_expect_log 'Default touchpad pan: ' 'the default mapping two-finger pan and the wheel zoom'
  fi
  ui_expect_log 'TestDriver: done' "$chrome: the steps completed"
done
ui_finish 'UI cube navigate'
