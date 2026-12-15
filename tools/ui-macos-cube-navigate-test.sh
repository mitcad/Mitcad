#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/OcctViewerCubeNavigate.cpp app/OcctViewerCubePlace.cpp
# check-all sources: app/view/Navigation.hpp app/view/ViewCube.cpp app/framework/FloatingLayout.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverNavigation.cpp
# check-all sources: app/icons/view-pan.svg app/icons/view-zoom.svg
# check-all sources: tools/ui-scripts/cube-navigate.mitcad-ui tools/ui-scripts/cube-navigate-docked.mitcad-ui
# The orientation cube's Pan and Zoom controls (mitcad#3794, mitcad#3947) in
# the macOS VM through the Qt frontend, as tools/ui-cube-navigate-test.sh
# does on Linux, with the same shared steps on the demo block:
#   - Floating (tools/ui-scripts/cube-navigate.mitcad-ui): both controls in
#     the corner in oblique and face views, clear of Home, the arrows and
#     the handle; drags of Pan and Zoom through the window, a click, a
#     release far away; each case through application events (mappings,
#     speeds, cut-off and lost releases); Cube Size 75 % and 150 %; the
#     Command card; a narrow and a wide window; Compact view nested and its
#     fallback (switched in the Settings window, which saves at once); the
#     cube moved to the lower left and reset;
#   - Docked (tools/ui-scripts/cube-navigate-docked.mitcad-ui): the same
#     controls, drags, a click, 150 % and the moved cube.
# The default mapping's two-finger pan (expect-default-touchpad-pan) is a
# Windows and Linux behaviour of Middle pan: the macOS default is Trackpad,
# whose two-finger scroll pans already, and on macOS Middle pan is a choice
# the user made, in which every scroll zooms as before. The shared step
# checks that on macOS (navigationPansRecognizedTouchpad), so the macOS line
# is expected here instead of the Linux one.
# Each layout starts from its own empty settings, as on a first start.
# Usage: tools/ui-macos-cube-navigate-test.sh <app> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo "usage: $0 <app> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=240
export MITCAD_TEST_STEP_MS=100
export MITCAD_LOG_ORIENTATION_CUBE=1

for chrome in floating docked; do
  echo "--- $chrome"
  export MITCAD_SETTINGS_DIR=$UI_ROOT/settings-$chrome
  export MITCAD_TEST_WORK=$UI_OUT/$chrome
  mkdir -p "$MITCAD_SETTINGS_DIR" "$MITCAD_TEST_WORK"
  if [ "$chrome" = floating ]; then
    script=$here/ui-scripts/cube-navigate.mitcad-ui
  else
    script=$here/ui-scripts/cube-navigate-docked.mitcad-ui
  fi
  MITCAD_TEST_INPUT=$script ui_run_app "cube-navigate-$chrome" --ui=qt --no-recovery --no-mcp --demo \
    "--chrome=$chrome"
  ui_expect_log 'Orientation cube Pan control moved the view' "$chrome: a drag of Pan moved the view"
  ui_expect_log 'Orientation cube Zoom control moved the view' "$chrome: a drag of Zoom moved the view"
  ui_expect_log 'Cube navigate controls: Pan panned in three mappings' \
    "$chrome: the controls' cases through application events"
  if [ "$chrome" = floating ]; then
    ui_expect_log '^Default touchpad pan: macOS Middle pan zoomed with every scroll$' \
      'Middle pan zooms with every scroll on macOS (its default is Trackpad)'
    ui_expect_log '^Preferences: compact view on$' 'Compact view switched on in the Settings window'
    ui_expect_log '^Preferences: compact view off$' 'Compact view switched off again'
  fi
  ui_expect_log '^TestDriver: done' "$chrome: the steps completed"
  ui_expect_no_log 'TestDriver: FAIL' "$chrome: no failed driver assertion"
  [ "$UI_FAILURES" = 0 ] || exit 1
done
echo 'PASS: Qt: the orientation cube Pan and Zoom controls'
