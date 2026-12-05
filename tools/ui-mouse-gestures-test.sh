#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/Navigation.hpp app/view/MouseGestures.hpp
# check-all sources: app/view/MouseGestureGuide.cpp app/view/MouseGestureGuide.hpp
# check-all sources: app/view/NavigationPreferences.hpp app/view/ViewController.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriverNavigation.cpp
# check-all sources: tools/ui-scripts/mouse-gestures.mitcad-ui
# check-all sources: tools/ui-scripts/mouse-gestures-restored.mitcad-ui
# Mouse gestures (mitcad#3225, GitHub mitcad/Mitcad#968) through the real
# UI, in two runs that share their settings:
#   1. tools/ui-scripts/mouse-gestures.mitcad-ui on the demo block:
#      Preferences › Navigation's Mouse Gestures tab, off and unassigned at
#      first, turned on with Top View to the right and Front View up; saved.
#   2. tools/ui-scripts/mouse-gestures-restored.mitcad-ui after the restart,
#      on a new design (its origin planes' places are logged for the sketch):
#      the gestures read again; each assigned direction runs its command
#      once at the release, the guide naming it under the pointer; a right
#      click opens the menu; unassigned, cut-off and unavailable directions
#      run nothing; Right Orbit and Trackpad still orbit with the right drag
#      and take Ctrl + right drag; a Custom table's camera drags come first;
#      off, the view is as before; the script's right drags in the 3D view
#      and in an idle sketch.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mouse-gestures-test.sh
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
    grep -E 'TestDriver|Mouse gesture|Navigation controls' "$UI_LOG" | tail -12 >&2
    ui_fail "$name: the driver failed"
    exit 1
  }
  UI_RUNNER=""
}

ui_start_display
run_script "assign" mouse-gestures.mitcad-ui --demo
ui_expect_log 'Navigation controls: mouse gestures right Top View, up Front View' \
  "the Mouse Gestures tab assigns Top View to the right and Front View up"
ui_expect_log 'TestDriver: done' "assign: the script ran to its end"
ui_stop_app
run_script "restored" mouse-gestures-restored.mitcad-ui
ui_expect_log 'Mouse gestures: right ran Top View and up Front View once each' \
  "after the restart each assigned direction runs its command once, the others nothing"
ui_expect_log 'Mouse gesture guide: right, Top View' "the guide names the command under the pointer"
ui_expect_log 'Mouse gesture up: view.front' "a right drag up in an idle sketch runs Front View"
ui_expect_log 'TestDriver: done' "restored: the script ran to its end"
ui_finish 'UI mouse gestures'
