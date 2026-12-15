#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/SketchPalette.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/sketch/Sketch3dController.cpp app/sketch/Sketch3dController.hpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/ModelShapes.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-show-points.mitcad-ui tools/ui-scripts/sketch-show-points-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-show-points.json app/sketch/PointMarkers.cpp app/sketch/PointMarkers.hpp
# Sketch point markers (mitcad#1705, mitcad#1764; off by default since
# mitcad#3625) in the Qt frontend on macOS, where Preferences is the
# Settings window: the shared steps of tools/ui-sketch-show-points-test.sh
# (Linux) on the design mitcad-cli makes (two 2D sketches and a 3D sketch),
# Docked as there. First start, from settings whose old saved Show points
# is true (tools/ui-scripts/sketch-show-points.mitcad-ui): no sketch draws
# point markers, hidden points still hover, drag, select and snap, the
# 3D sketch's too; the Sketch Palette's Show points draws them for the
# session; Show sketch points turned on in the Settings window checks the
# palette's box again at once. Second start
# (sketch-show-points-restart.mitcad-ui): kept; turned off, none drawn.
# Usage: bash tools/ui-macos-sketch-show-points-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-show-points}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-show-points.json" --save "$MITCAD_TEST_WORK/points.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
# The palette's Show points as it was saved before mitcad#3625: true no
# longer turns the markers on.
mkdir -p "$MITCAD_SETTINGS_DIR/nocodo.fi"
printf '[sketch]\nshowPoints=true\n' >> "$MITCAD_SETTINGS_DIR/nocodo.fi/Mitcad.ini"
UI_TIMEOUT=240

echo "=== First start"
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-show-points.mitcad-ui \
  ui_run_app sketch-show-points --ui=qt --chrome=docked --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/points.mitcad"
ui_expect_log 'TestDriver: sketch F3 point markers: 0 drawn,' 'by default a 3D sketch draws no point markers'
ui_expect_log '3D sketch hover ball: p2' 'a hidden 3D sketch point shows under the pointer'
ui_expect_log '3D sketch snap: Point: p1 at' 'the Line tool snaps to a hidden 3D sketch point'
ui_expect_log 'Sketch Sketch1 opens with Show points off' 'by default Sketch1 opens with Show points off'
ui_expect_log '0 markers over them' 'a hidden end point shows under the pointer'
ui_expect_log 'Show points on' 'the palette draws the points'
ui_expect_log 'Sketch Sketch1 opens with Show points on' 'the palette holds for the session'
ui_expect_log 'Preferences: show sketch points on' 'the preference turned on in the Settings window'
ui_expect_log 'Preferences: show center points off' 'Show center points turned off; with Show points on every point stays drawn'
ui_expect_log 'TestDriver: done' 'Show points off by default, the palette for the session, the preference'
ui_expect_no_log 'TestDriver: FAIL' 'all assertions passed (first start)'
ui_expect_no_log 'OCCT view event failed:' 'no OCCT view event failed (first start)'

echo "=== Second start"
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-show-points-restart.mitcad-ui \
  ui_run_app sketch-show-points-restart --ui=qt --chrome=docked --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/points.mitcad"
ui_expect_log 'Sketch Sketch1 opens with Show points on' 'the preference on is the start state after a restart'
ui_expect_log 'Preferences: show sketch points off' 'the preference turned off'
ui_expect_log 'Preferences: show center points on' 'Show center points turned on again: the finished sketch draws its centre'
ui_expect_log 'TestDriver: done' 'kept across the restart; off hides the markers at once'
ui_expect_no_log 'TestDriver: FAIL' 'all assertions passed (second start)'
ui_expect_no_log 'OCCT view event failed:' 'no OCCT view event failed (second start)'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch show points; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch show points; evidence in $UI_OUT"
