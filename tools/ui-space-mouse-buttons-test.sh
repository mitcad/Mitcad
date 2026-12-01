#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/NavigationPreferences.hpp app/view/SpaceMouseNavigation.hpp
# check-all sources: app/view/SpaceMouseController.cpp app/view/SpaceMouseController.hpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriverNavigation.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/space-mouse-buttons.mitcad-ui
# Preferences › Navigation's 3D Mouse tab adds a physical 3D mouse
# button's row (mitcad#2678) on a private Xvfb display, through the test
# driver's input (tools/ui-scripts/space-mouse-buttons.mitcad-ui): a press
# while the tab is shown adds the button's row and runs nothing, a button
# chosen in the add choice gets its row too, each row's command runs once
# Preferences is closed, and the saved list keeps them.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
ui_start_display
# OK of the Preferences dialog, as in ui-space-mouse-test.sh.
export MITCAD_TEST_PREFERENCES_DONE=Return
MITCAD_TEST_INPUT=$here/ui-scripts/space-mouse-buttons.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --demo
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the 3D mouse buttons script timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "a pressed 3D mouse button got its row in Preferences and runs its new command"
ui_expect_log 'Preferences: 3D mouse button 13 added (pressed)' "the press while the 3D Mouse tab was shown added the button's row"
ui_expect_log '3D mouse: button 13 runs view.iso' "the button added from its press runs the command chosen for it"
ui_finish '3D mouse buttons'
