#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/WheelZoomGlide.hpp
# check-all sources: app/framework/PaneMotion.cpp app/framework/PaneMotion.hpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp
# check-all sources: tools/ui-scripts/wheel-zoom-glide.mitcad-ui
# check-all sources: tools/ui-scripts/wheel-zoom-glide-reduced.mitcad-ui
# Smooth wheel zoom (mitcad#3367) through the real view on the demo block:
# tools/ui-scripts/wheel-zoom-glide.mitcad-ui with the system's reduced
# motion off, where a burst of notches glides over several frames to the
# zoom of the notches taken one by one, a reversal while it glides ends at
# the sum of the notches, and the cursor's point stays put; then
# wheel-zoom-glide-reduced.mitcad-ui with reduced motion on, where the
# wheel zooms at once. The notches of a burst follow each other closely
# (MITCAD_TEST_STEP_MS, MITCAD_TEST_SETTLE_MS), well within a glide.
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
    ui_expect_log 'View wheel zoom glided: 3 wheel step(s) over' "$script: three notches glide to their zoom"
  fi
  ui_expect_log 'TestDriver: done' "$script: the steps completed"
done
ui_finish 'UI wheel zoom glide'
