#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewCube.cpp app/view/ViewCube.hpp
# check-all sources: app/view/CubeBodyKeep.cpp app/view/CubeBodyKeep.hpp app/view/CubeBodyChoice.cpp app/view/CubeBodyChoice.hpp
# check-all sources: app/view/CubeBody.cpp app/view/CubeBody.hpp app/view/ViewController.cpp app/view/PickGrid.hpp
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp tools/ui-scripts/cube-body.mitcad-ui
# A body of the open design as the orientation cube (mitcad#5825) through
# the real UI, the input script tools/ui-scripts/cube-body.mitcad-ui on a
# new design of two boxes, in the Floating and the Docked layout: the
# cube's menu offers Use Body as Orientation Cube… and Restore Orientation
# Cube; Cancel changes nothing; the chosen body stands in the cube's place
# with its regions, whose clicks turn the view in the
# orthographic and the perspective view and at 150 %, selecting and
# changing nothing in the design; another body replaces it, its edit shows,
# Restore gives the cube back, and a deleted body leaves its last copy
# (mitcad#6379). Then (mitcad#5886) the cube at 75 %: hover, a click turn, a
# drag orbit and the menu on the body; a body of a turned and moved component
# lying in the corner as the design shows it; another design's window and
# another design installed in the first design's own window (New Design with
# Open in the current window on, mitcad#6049) show the same body
# (mitcad#6379) until Restore Orientation Cube clears it in both. Its
# colours and the restarts: tools/ui-cube-body-kept-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-body-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# The test's files stay in the git-ignored build folder.
work=$root/build/ui-cube-body${UI_PASS_SUFFIX-}
mkdir -p "$work"
trap 'ui_cleanup' EXIT
# The driver's pacing (mitcad#6429): a 10 ms tick and a 60 ms settle after an
# input, in place of 50 and 250 ms at each of the script's 330 steps; the
# script waits for what each step shows, not for a time.
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
export MITCAD_LOG_ORIENTATION_CUBE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/cube-body.mitcad-ui
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "=== $chrome"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: cube body driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: cube body driver failed"; exit 1; }
  ui_expect_log 'Orientation cube body choice canceled' "$chrome: Cancel in the body dialog"
  ui_expect_log 'Orientation cube body chosen: Body1' "$chrome: Body1 in the cube's place"
  ui_expect_log 'Orientation cube body chosen: Body2' "$chrome: Body2 replaced it"
  ui_expect_log 'Orientation cube restored (from the menu)' "$chrome: Restore Orientation Cube"
  ui_expect_log 'Orientation cube size 75 %' "$chrome: the body at 75 %"
  ui_expect_log 'Orientation cube hover front' "$chrome: the body's front region hovered"
  ui_expect_log 'Orientation cube body chosen: TurnedBody' "$chrome: a body of a turned component"
  ui_expect_log 'Orientation cube body extent: x 0.44, y 0.87, z 0.22' \
    "$chrome: the turned component's body in the design's axes"
  ui_expect_log 'TestDriver: done' "$chrome: the steps completed"
done
ui_finish 'UI cube body'
