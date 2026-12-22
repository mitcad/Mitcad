#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewCube.cpp app/view/ViewCube.hpp
# check-all sources: app/view/CubeBody.cpp app/view/CubeBody.hpp app/view/ViewController.cpp
# check-all sources: app/MainWindow.cpp tools/ui-scripts/cube-body.mitcad-ui
# A body of the open design as the orientation cube (mitcad#5825) through
# the real UI, the input script tools/ui-scripts/cube-body.mitcad-ui on a
# new design of two boxes, in the Floating and the Docked layout: the
# cube's menu offers Use Body as Orientation Cube… and Restore Orientation
# Cube; Cancel changes nothing; the chosen body stands in the cube's place
# with its regions, whose clicks turn the view in the
# orthographic and the perspective view and at 150 %, selecting and
# changing nothing in the design; another body replaces it, its edit shows,
# Restore gives the cube back, and deleting the body gives it back by
# itself.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-body-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# The test's files stay in the git-ignored build folder.
work=$root/build/ui-cube-body
mkdir -p "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_LOG_ORIENTATION_CUBE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/cube-body.mitcad-ui
ui_start_display

for chrome in floating docked; do
  echo "=== $chrome"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: cube body driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: cube body driver failed"; exit 1; }
  ui_expect_log 'Orientation cube body choice canceled' "$chrome: Cancel in the body dialog"
  ui_expect_log 'Orientation cube body chosen: Body1' "$chrome: Body1 in the cube's place"
  ui_expect_log 'Orientation cube body chosen: Body2' "$chrome: Body2 replaced it"
  ui_expect_log 'Orientation cube restored (from the menu)' "$chrome: Restore Orientation Cube"
  ui_expect_log 'Orientation cube restored (body removed)' "$chrome: the cube back when the body went"
  ui_expect_log 'TestDriver: done' "$chrome: the steps completed"
done
ui_finish 'UI cube body'
