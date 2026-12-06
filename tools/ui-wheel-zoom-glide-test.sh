#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/WheelZoomGlide.hpp
# check-all sources: app/framework/PaneMotion.cpp app/framework/PaneMotion.hpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp
# check-all sources: tools/ui-scripts/wheel-zoom-glide.mitcad-ui
# check-all sources: tools/ui-scripts/wheel-zoom-glide-reduced.mitcad-ui
# check-all sources: tools/ui-scripts/wheel-zoom-glide-dense.mitcad-ui
# Smooth wheel zoom (mitcad#3367) through the real view on the demo block:
# tools/ui-scripts/wheel-zoom-glide.mitcad-ui with the system's reduced
# motion off, where the cursor's point stays put, notches sent together
# glide over several frames to the zoom of the notches taken one by one,
# and notches both ways end at their sum; then
# wheel-zoom-glide-reduced.mitcad-ui with reduced motion on, where the
# wheel zooms at once. The notches of one glide go in one driver action
# (wheel-notches), so that a busy machine cannot end a glide between them,
# and each frame of a glide counts as 16 ms
# (MITCAD_TEST_WHEEL_GLIDE_FRAME_MS, mitcad#3487), so that a glide takes the
# same frames however slowly a busy machine draws them.
#
# Then, with a dense design of the private test files that draws slowly
# (MITCAD_UI_DENSE_DESIGN, else the reported design of GitHub #133 under
# MITCAD_MITCAD_REPORTED; never committed), wheel-zoom-glide-dense.mitcad-ui
# with the glide's own clock: the same final zooms, the cursor's point kept
# with Zoom about the cursor, and a reversal right after a notch that ends
# where the view was (mitcad#3487). Skipped without the design.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wheel-zoom-glide-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=20 MITCAD_TEST_SETTLE_MS=0
ui_start_display
for run in wheel-zoom-glide:0 wheel-zoom-glide-reduced:1; do
  script=${run%%:*}
  export MITCAD_REDUCED_MOTION=${run##*:}
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  export MITCAD_TEST_WHEEL_GLIDE_FRAME_MS=16
  echo "=== $script"
  ui_start_app --ui=qt --no-mcp --demo
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$script: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|View wheel' "$UI_LOG" | tail -20 >&2; ui_fail "$script: the driver failed"; exit 1; }
  UI_RUNNER=""
  if [ "$MITCAD_REDUCED_MOTION" = 0 ]; then
    ui_expect_log 'View wheel zoom glided: 3 wheel step(s) over 16 frame(s)' "$script: three notches glide to their zoom"
  fi
  ui_expect_log 'TestDriver: done' "$script: the steps completed"
done

# A dense design of the private test files (never committed): the given
# one, else the reported design of GitHub #133.
dense=${MITCAD_UI_DENSE_DESIGN:-}
if [ -z "$dense" ] && [ -n "${MITCAD_MITCAD_REPORTED:-}" ]; then
  dense=$(find "$MITCAD_MITCAD_REPORTED" -maxdepth 1 -name 'github-133-*.mitcad' 2> /dev/null | sort | head -1)
fi
if [ -n "$dense" ] && [ -f "$dense" ]; then
  script=wheel-zoom-glide-dense
  export MITCAD_REDUCED_MOTION=0
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  unset MITCAD_TEST_WHEEL_GLIDE_FRAME_MS
  echo "=== $script"
  # ui_start_app starts the application's log afresh: this run's lines are
  # all of it (no mark from the runs before).
  UI_WINDOW_WAIT=180 ui_start_app --ui=qt --no-mcp --open "$dense"
  for _ in $(seq 1 3000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$script: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|View wheel' "$UI_LOG" | tail -20 >&2; ui_fail "$script: the driver failed"; exit 1; }
  UI_RUNNER=""
  # The glides' frames on the dense design, for the record (none asserted:
  # they follow how slowly the machine draws).
  grep -E 'View wheel zoom glided: ' "$UI_LOG" | sed 's/^/     /'
  ui_expect_log 'TestDriver: done' "$script: the same zooms, the cursor's point kept, the reversal undone"
else
  echo "skip the dense design of the private test files (MITCAD_UI_DENSE_DESIGN or MITCAD_MITCAD_REPORTED)"
fi
ui_finish 'UI wheel zoom glide'
