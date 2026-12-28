#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewController.cpp
# check-all sources: app/view/ViewportSamples.hpp app/view/ViewportAntialiasingPreference.cpp
# check-all sources: app/view/ViewportAntialiasingPreference.hpp
# check-all sources: tools/ui-scripts/viewport-antialiasing.mitcad-ui
# check-all sources: tools/ui-scripts/viewport-antialiasing-variable.mitcad-ui
# Preferences > Graphics > Anti-aliasing (mitcad#5002, GitHub
# mitcad/Mitcad#1649) through the real UI, in the Floating layout: Off drawn
# at once and put back by Cancel, 2x drawn at once and saved with OK, Auto
# again (tools/ui-scripts/viewport-antialiasing.mitcad-ui); then a start
# with MITCAD_VIEWPORT_AA=msaa2, where the row shows 2x and is disabled
# (tools/ui-scripts/viewport-antialiasing-variable.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-viewport-antialiasing-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=50
ui_start_display

# run_script name script: the script until its end.
run_script() {
  echo "--- $1"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  ui_start_app --ui=qt --no-mcp --chrome=floating
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "anti-aliasing driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: the script ran to its end"
}

unset MITCAD_VIEWPORT_AA
run_script "the Preferences row" viewport-antialiasing.mitcad-ui
ui_expect_log 'Viewport MSAA off (Preferences)' "Off drawn at once"
ui_expect_log 'Viewport MSAA 2 samples (Preferences)' "2x drawn at once"
ui_expect_log 'Preferences: anti-aliasing 2x' "2x saved"
ui_expect_log 'Preferences: anti-aliasing auto' "Auto saved again"

export MITCAD_VIEWPORT_AA=msaa2
run_script "the variable over the row" viewport-antialiasing-variable.mitcad-ui
ui_expect_log 'Viewport MSAA 2 samples (MITCAD_VIEWPORT_AA=msaa2)' "the variable decides"
unset MITCAD_VIEWPORT_AA
ui_finish 'UI viewport anti-aliasing'
