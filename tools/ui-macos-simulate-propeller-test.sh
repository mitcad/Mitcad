#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlowSceneOverlay.cpp app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-propeller.mitcad-ui tools/ui-scripts/simulate-propeller.json
# The Simulate workspace's propeller studies (mitcad#6074, mitcad#6123) in the Qt
# frontend on macOS, in the Floating layout and the Docked toolbar: the
# shared steps tools/ui-scripts/simulate-propeller.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/simulate-propeller.json): the
# Propeller tab, New Study, Propeller Operating Point with the blades as
# read and a section shown on the blade, Solve, Propeller Results with the
# thrust's arrow and the angle of attack, the pitch changed from the study,
# and a kept result compared and used.
# As tools/ui-simulate-propeller-test.sh (Linux) and
# tools/ui-windows-simulate-propeller-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-propeller-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-propeller}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=200
made=$MITCAD_TEST_WORK/simulate-propeller.mitcad
"$cli" run "$here/ui-scripts/simulate-propeller.json" --save "$made" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-propeller-$chrome.mitcad
  cp "$made" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-propeller.mitcad-ui \
    ui_run_app "simulate-propeller-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: the operating point, results, design parameters and kept results"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  ui_expect_log 'Flow study Propeller1 result kept: Result 1' "$chrome: a result kept"
  ui_expect_log 'Flow study Propeller1 values used: Result 1: Pitch, Factor' "$chrome: the kept result's pitch put back into the design"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: propeller studies; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: propeller studies; evidence in $UI_OUT"
