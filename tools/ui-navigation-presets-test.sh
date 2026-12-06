#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/Navigation.hpp
# check-all sources: app/view/NavigationPreferences.hpp app/view/MiddleRightChord.hpp app/view/ViewController.cpp
# check-all sources: app/framework/TestDriverNavigation.cpp
# check-all sources: tools/ui-scripts/navigation-presets.mitcad-ui
# check-all sources: tools/ui-scripts/navigation-presets-restored.mitcad-ui
# The named navigation presets SW, I, F, FC, BL and CA (mitcad#3138, GitHub
# mitcad/Mitcad#987 and #1061) through the real UI, in two runs that share
# their settings:
#   1. tools/ui-scripts/navigation-presets.mitcad-ui on the demo block:
#      Preferences › Navigation lists the presets with their tooltips, each
#      applies its scheme, the scheme before comes back, CA is saved; CA's
#      middle + right orbit, its right tap zoom, its middle click center and
#      its middle double-click (a fit in empty space, the home view on the
#      block, mitcad#3397) in the view, a plain right click still opens the
#      menu; FC's, BL's,
#      SW's and F's own gestures.
#   2. tools/ui-scripts/navigation-presets-restored.mitcad-ui after the
#      restart: CA still chosen, and its gestures in the view and in a
#      sketch.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-navigation-presets-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=100

# run_script name script [app options]: one run of the app with the script.
run_script() {
  local name=$1 script=$2
  shift 2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp --chrome=floating "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || {
    grep -E 'TestDriver|Middle and right|Drag zoom|Navigation controls' "$UI_LOG" | tail -12 >&2
    ui_fail "$name: the driver failed"
    exit 1
  }
  UI_RUNNER=""
}

ui_start_display
run_script "presets" navigation-presets.mitcad-ui --demo
ui_expect_log 'Navigation controls: presets SW, I, F, FC, BL, CA applied with tooltips' \
  "the six presets are listed with tooltips and apply their schemes"
ui_expect_log 'Middle and right navigation: a middle drag panned, middle + right orbited, a drag after a right tap came closer going up and went away going down, no context menu' \
  "CA: middle + right orbits, a right tap zooms, no menu"
ui_expect_log 'Middle and right navigation: a middle drag panned, middle + right orbited, a drag after a right tap panned, no context menu' \
  "FC: middle + right orbits, a drag after a right tap pans"
ui_expect_log 'View centered: middle click' "CA: a middle click centers the view"
ui_expect_log 'View fit: middle-button double-click in empty space' "CA: a middle double-click in empty space fits"
ui_expect_log 'View fit: middle-button double-click' "F: a middle double-click fits"
ui_expect_log 'TestDriver: done' "presets: the script ran to its end"
ui_stop_app
run_script "restored" navigation-presets-restored.mitcad-ui
ui_expect_log 'Navigation controls: preset CA restored' "CA is chosen after the restart"
ui_expect_log 'TestDriver: done' "restored: the script ran to its end, the sketch's gestures too"
ui_finish 'UI navigation presets'
