#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewController.cpp app/view/ViewController.hpp
# check-all sources: app/view/PreferencesRestore.cpp app/view/PreferencesTransfer.cpp
# check-all sources: app/view/Navigation.hpp app/WindowManager.cpp
# check-all sources: tools/ui-scripts/view-settings-windows.mitcad-ui
# check-all sources: tools/ui-scripts/view-settings-windows-restored.mitcad-ui
# The view settings with two designs open (mitcad#4454, GitHub
# mitcad/Mitcad#1547) through the real UI, in two runs that share their
# settings:
#   1. tools/ui-scripts/view-settings-windows.mitcad-ui on the demo block
#      and a new design: the navigation preset CA chosen in Preferences from
#      the new design works at once in the demo block's design, and its
#      View menu's visual style and grid, saved after it, leave the saved
#      navigation as it was.
#   2. tools/ui-scripts/view-settings-windows-restored.mitcad-ui after the
#      restart: CA is read back and navigates the view, with the first
#      run's visual style and grid.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-settings-windows-test.sh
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
    grep -E 'TestDriver|Middle and right|Navigation controls|View settings shared' "$UI_LOG" | tail -12 >&2
    ui_fail "$name: the driver failed"
    exit 1
  }
  UI_RUNNER=""
}

ui_start_display
run_script "windows" view-settings-windows.mitcad-ui --demo
ui_expect_log 'View settings shared with 1 other window(s)' \
  "the navigation chosen in one design's Preferences reached the other design"
ui_expect_log 'Middle and right navigation: a middle drag panned, middle + right orbited, a drag after a right tap came closer going up and went away going down, no context menu' \
  "CA navigates the other design at once"
ui_expect_log 'TestDriver: done' "windows: the script ran to its end"
ui_stop_app
run_script "restored" view-settings-windows-restored.mitcad-ui
ui_expect_log 'Navigation controls: preset CA restored' "CA is chosen after the restart"
ui_expect_log 'TestDriver: done' "restored: the script ran to its end"
ui_finish 'UI view settings of two designs'
