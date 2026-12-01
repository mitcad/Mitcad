#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/NavigationPreferences.hpp app/view/SpaceMouseNavigation.hpp
# check-all sources: app/view/SpaceMouseController.cpp app/view/SpaceMouseController.hpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriverNavigation.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/space-mouse-buttons.mitcad-ui
# Settings › Navigation's 3D Mouse tab adds a physical 3D mouse button's
# row (mitcad#2678) in the macOS VM, through the test driver's input
# (tools/ui-scripts/space-mouse-buttons.mitcad-ui, the same script as the
# Linux and Windows tests'): a press while the tab is shown adds the
# button's row and runs nothing, a button chosen in the add choice gets
# its row too, each row's command runs once the Settings window is
# closed, and the saved list keeps them.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-space-mouse-buttons-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=240
export MITCAD_SETTINGS_DIR=$UI_ROOT/settings
mkdir -p "$MITCAD_SETTINGS_DIR"
# Closes the Settings window, as in ui-macos-space-mouse-test.sh.
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
MITCAD_TEST_INPUT=$here/ui-scripts/space-mouse-buttons.mitcad-ui MITCAD_TEST_STEP_MS=70 \
  ui_run_app space-mouse-buttons --ui=qt --no-recovery --no-mcp --demo
ui_expect_log '^TestDriver: done' 'a pressed 3D mouse button got its row in Settings and runs its new command'
ui_expect_log 'Preferences: 3D mouse button 13 added \(pressed\)' \
  "the press while the 3D Mouse tab was shown added the button's row"
ui_expect_log '3D mouse: button 13 runs view\.iso' 'the button added from its press runs the command chosen for it'
ui_expect_no_log 'TestDriver: FAIL' 'no failed 3D mouse buttons assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: space-mouse-buttons'
