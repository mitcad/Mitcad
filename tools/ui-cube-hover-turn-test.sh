#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewCube.cpp app/view/ViewCube.hpp
# check-all sources: app/framework/TestDriverPointer.cpp tools/ui-scripts/cube-hover-turn.mitcad-ui
# The orientation cube's hover while the camera turns (mitcad#6567, GitHub
# mitcad/Mitcad#1909) through the real UI, the input script
# tools/ui-scripts/cube-hover-turn.mitcad-ui on a new design with a box, the
# cube following a perspective camera: the lit face, edge and corner stay
# exactly on their parts in a drag on the cube, the view's own orbit with
# the pointer on the cube, a click's turn and an arrow's, and so does the
# lit region of a body in the cube's place. One start, Floating: the cube
# is the same in both layouts. Every part and region against its own
# corners: the unit test view_cube_hover.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-hover-turn-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
# The driver's pacing, as in tools/ui-cube-body-test.sh.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
export MITCAD_LOG_ORIENTATION_CUBE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/cube-hover-turn.mitcad-ui
ui_start_display

ui_start_app --ui=qt --no-mcp --chrome=floating
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "cube hover driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "cube hover driver failed"; exit 1; }
ui_expect_log 'Orientation cube part lit: front, 0.00 px off its part' "the front face lit on its place"
ui_expect_log 'Orientation cube part lit: front-top, 0.00 px off its part' "the edge lit on its place"
ui_expect_log 'Orientation cube part lit: front-right-top, 0.00 px off its part' "the corner lit on its place"
ui_expect_log 'Orientation cube body chosen: Body1' "a body in the cube's place"
ui_expect_log 'TestDriver: done' "the steps completed"
ui_finish 'UI cube hover while the camera turns'
