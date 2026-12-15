#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/SketchPalette.cpp
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/sketch/Sketch3dController.cpp app/sketch/Sketch3dController.hpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/ModelShapes.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-show-points.mitcad-ui tools/ui-scripts/sketch-show-points-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-show-points.json app/sketch/PointMarkers.cpp app/sketch/PointMarkers.hpp
# Sketch point markers (mitcad#1705, GitHub mitcad/Mitcad#262; mitcad#1764,
# GitHub mitcad/Mitcad#290; off by default since mitcad#3625) through the
# real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-show-points.json: two 2D sketches and a 3D
# sketch). First start, from a profile whose old saved Show points is true
# (tools/ui-scripts/sketch-show-points.mitcad-ui): no sketch draws point
# markers, the 3D sketch's points still take the hover and the Line tool's
# snap, the edited 2D sketch's still take the hover, a drag and a
# selection; the Sketch Palette's Show points draws every sketch's markers
# for the rest of the session; Preferences › Sketch › Show sketch points
# turned on with a sketch open checks the palette's box again at once.
# Second start (sketch-show-points-restart.mitcad-ui): kept, every marker
# drawn and the palette checked; turned off in Preferences, none. Show
# center points (mitcad#4705): turned off on the first start (no change
# while Show points is on); on the second, with Show points off the
# circle's centre is hidden yet hovers, gets no marker over its selected
# circle and takes a new line's snap; turned on again, the finished
# sketch draws it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-show-points-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-show-points.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/sketch-show-points.json" --save "$work/points.mitcad" || exit 1
# The palette's Show points as it was saved before mitcad#3625: true no
# longer turns the markers on.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[sketch]\nshowPoints=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display

# run <script>: the script from its start to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$work/points.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch show points driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

echo "=== First start"
run sketch-show-points
ui_expect_log 'TestDriver: sketch F3 point markers: 0 drawn,' 'by default a 3D sketch draws no point markers'
ui_expect_log '3D sketch hover ball: p2' "a hidden 3D sketch point shows under the pointer"
ui_expect_log '3D sketch snap: Point: p1 at' "the Line tool snaps to a hidden 3D sketch point"
ui_expect_log 'Sketch Sketch1 opens with Show points off' 'by default Sketch1 opens with Show points off'
ui_expect_log '0 markers over them' 'a hidden end point shows under the pointer'
ui_expect_log 'TestDriver: sketch F2 point markers: 0 drawn,' 'another shown sketch keeps its points hidden'
ui_expect_log 'Show points on' 'the palette draws the points'
ui_expect_log 'Sketch Sketch1 opens with Show points on' 'the palette holds for the session'
ui_expect_log 'Preferences: show sketch points on' 'the preference turned on in Preferences › Sketch'
ui_expect_log 'Preferences: show center points off' 'Show center points turned off; with Show points on every point stays drawn'
ui_expect_log 'TestDriver: done' 'Show points off by default, the palette for the session, the preference'

echo "=== Second start"
run sketch-show-points-restart
ui_expect_log 'Sketch Sketch1 opens with Show points on' 'the preference on is the start state after a restart'
ui_expect_log 'Preferences: show sketch points off' 'the preference turned off'
ui_expect_log 'Preferences: show center points on' 'Show center points turned on again: the finished sketch draws its centre'
ui_expect_log 'TestDriver: done' 'kept across the restart; off hides the markers at once'
ui_finish 'UI sketch show points'
