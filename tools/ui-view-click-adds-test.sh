#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/view/ClickSelection.cpp app/view/ClickSelection.hpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesRestore.cpp app/framework/SettingsTransfer.cpp
# check-all sources: app/OcctViewer.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/view-click-adds.mitcad-ui tools/ui-scripts/view-click-adds.json
# Click adds to the selection in the 3D view (mitcad#3242, GitHub
# mitcad/Mitcad#822), Preferences › Design, through the real UI: off by
# default a click replaces and Ctrl or Shift adds; on, plain clicks on two
# faces select both, a selected face clicked again is removed, empty space
# and Esc clear; a window, a right click, Offset Plane's input and sketch
# mode (its own preference) keep their rules; off again, a click replaces.
# The input script tools/ui-scripts/view-click-adds.mitcad-ui (also run by
# the macOS and Windows tests) on tools/ui-scripts/view-click-adds.json.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-click-adds-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-view-click-adds.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_INPUT=$here/ui-scripts/view-click-adds.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$cli" run "$here/ui-scripts/view-click-adds.json" --save "$work/view-click-adds.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/view-click-adds.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'view click adds driver timed out'; exit 1; }
# On a failure the log's end with every line, so that what a step picked
# or selected instead shows.
wait "$UI_RUNNER" || { tail -n 120 "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Preferences: click adds to the selection in the 3D view on' 'the preference saved on'
ui_expect_log 'Selected: 2 faces [face F1:top of F1.b0; face F1:side' 'two plain clicks select both faces'
ui_expect_log 'Command Offset Plane cancelled' "Offset Plane's input kept its rule"
ui_expect_log 'Editing sketch F2 (Sketch1)' 'sketch mode kept its own preference'
ui_expect_log 'Preferences: click adds to the selection in the 3D view off' 'the preference saved off'
ui_expect_log 'TestDriver: done' 'off, on, a window, a right click, a command, a sketch, off'
ui_finish "UI click adds to the selection in the 3D view"
