#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlowSceneOverlay.cpp app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-pump.mitcad-ui tools/ui-scripts/simulate-pump.json
# The Simulate workspace's pump studies (mitcad#6075) in the Qt
# frontend on macOS, in the Floating layout and the Docked toolbar: the
# shared steps tools/ui-scripts/simulate-pump.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/simulate-pump.json): the Pump
# tab, New Study, Pump Operating Point with the impeller as read, Solve,
# Pump Results with the casing in words and the two arrows at a blade, the
# throat area given, and the study's eye.
# As tools/ui-simulate-pump-test.sh (Linux) and
# tools/ui-windows-simulate-pump-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-pump-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-pump}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=200
made=$MITCAD_TEST_WORK/simulate-pump.mitcad
"$cli" run "$here/ui-scripts/simulate-pump.json" --save "$made" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-pump-$chrome.mitcad
  cp "$made" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-pump.mitcad-ui \
    ui_run_app "simulate-pump-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: the operating point, results with the arrows at a blade, a given throat area and the eye"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  ui_expect_log 'Simulation scene: Pump1 2 arrows ' "$chrome: the two arrows at a blade shown"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: pump studies; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: pump studies; evidence in $UI_OUT"
