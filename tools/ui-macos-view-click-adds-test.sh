#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/view/ClickSelection.cpp app/view/ClickSelection.hpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/view-click-adds.mitcad-ui tools/ui-scripts/view-click-adds.json
# Click adds to the selection in the 3D view on macOS (mitcad#3242): the
# shared input script of tools/ui-view-click-adds-test.sh through the real
# UI, Preferences being the Settings window and Ctrl the Command key: off a
# click replaces and Command or Shift adds; on, plain clicks select both
# faces and remove a selected one, empty space and Esc clear; a window, a
# right click, Offset Plane's input and sketch mode keep their rules.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-view-click-adds-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/view-click-adds.json" --save "$MITCAD_TEST_WORK/view-click-adds.mitcad" || exit 1
# Preferences is the Settings window here (no OK): Cmd+W closes it.
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
MITCAD_TEST_INPUT=$here/ui-scripts/view-click-adds.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app view-click-adds --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/view-click-adds.mitcad"
ui_expect_log '^Preferences: click adds to the selection in the 3D view on$' 'the preference saved on'
ui_expect_log '^Selected: 2 faces \[face F1:top of F1[.]b0; face F1:side[0-9]+ of F1[.]b0\]$' \
  'two plain clicks select both faces'
ui_expect_log '^Command Offset Plane cancelled' "Offset Plane's input kept its rule"
ui_expect_log '^Preferences: click adds to the selection in the 3D view off$' 'the preference saved off'
ui_expect_log '^TestDriver: done' 'off, on, a window, a right click, a command, a sketch, off'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Click adds to the selection in the 3D view on macOS"
