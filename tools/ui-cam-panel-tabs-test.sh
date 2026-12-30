#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanelTabs.cpp app/framework/PanelTabRail.cpp app/cam/CamPanelTabs.cpp
# check-all sources: app/framework/CommandPanel.cpp app/cam/MainWindowCam.cpp app/MainWindowPanelHelp.cpp
# check-all sources: tools/ui-scripts/cam-panel-tabs.mitcad-ui tools/ui-scripts/cam-adaptive-ramp.json
# check-all sources: tools/ui-scripts/cam-panel-tabs-floated.mitcad-ui app/framework/TabCaption.hpp
# check-all sources: tools/cli/tests/cam_auto_bottom.json
# The CAM panels' tabs (app/COMMANDS-3.md "Tabs of the CAM panels"), the
# input script tools/ui-scripts/cam-panel-tabs.mitcad-ui on the plate of
# tools/cli/tests/cam_auto_bottom.json with the operations of
# tools/ui-scripts/cam-adaptive-ramp.json: each tab shows its own inputs, a
# value typed on one tab is kept from another, a wrong value marks its tab,
# a pick brings its tab forward, an operation opened again shows the tab
# used last, the title row's button puts everything in one list and back,
# an error under a hidden tab is said in the panel, a value typed there is
# saved and undone, and the keyboard goes along the tabs. From a user's own
# settings with nothing chosen: the tabs are there by default.
#
# The Docked run (ui-cam-panel-tabs-docked) does the same Docked, and then,
# with the Command panel floated and too low for the tabs, chooses one from
# their list (tools/ui-scripts/cam-panel-tabs-floated.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-panel-tabs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-panel-tabs.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export UI_PANEL_TABS=1
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/cli/tests/cam_auto_bottom.json" --save "$WORK/plate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the plate"; exit 1; }
"$CLI" run "$here/ui-scripts/cam-adaptive-ramp.json" --open "$WORK/plate.mitcad" \
  --save "$WORK/cam-panel-tabs.mitcad" > "$WORK/cli-saved.log" 2>&1 ||
  { cat "$WORK/cli-saved.log"; ui_fail "mitcad-cli: the saved operations"; exit 1; }
ui_start_display
# run <script> <what it shows>
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$WORK/cam-panel-tabs.mitcad"
  for _ in $(seq 1 1000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "$2"
}
run cam-panel-tabs "the tabs show their own inputs, keep what is typed, mark a wrong value and are put away"
if ui_layout_part docked; then
  run cam-panel-tabs-floated "too low for the tabs, the one shown opens their list"
fi
ui_finish "UI CAM panel tabs"
