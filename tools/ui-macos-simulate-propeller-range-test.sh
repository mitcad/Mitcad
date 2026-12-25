#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlowSceneOverlay.cpp app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-propeller-range.mitcad-ui tools/ui-scripts/simulate-propeller.json
# The Simulate workspace's parameter ranges (mitcad#6123) in the Qt
# frontend on macOS, in the Floating layout and the Docked toolbar: the
# shared steps tools/ui-scripts/simulate-propeller-range.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/simulate-propeller.json): a
# propeller study solved at three pitches in Parameter Range, the best step
# by the shaft power marked, the design as it was until Use These Values
# puts that step's pitch into it.
# As tools/ui-simulate-propeller-range-test.sh (Linux) and
# tools/ui-windows-simulate-propeller-range-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-propeller-range-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-propeller-range}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=200
made=$MITCAD_TEST_WORK/simulate-propeller-range.mitcad
"$cli" run "$here/ui-scripts/simulate-propeller.json" --save "$made" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-propeller-range-$chrome.mitcad
  cp "$made" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-propeller-range.mitcad-ui \
    ui_run_app "simulate-propeller-range-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: a range of three pitches solved on a copy, the best step marked and used"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  ui_expect_log '^Flow study Propeller1 range done: 3 step[(]s[)]$' "$chrome: three steps solved"
  ui_expect_log 'Flow study Propeller1 values used: step 1: Pitch, Factor' "$chrome: the best step's pitch put into the design"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: parameter ranges; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: parameter ranges; evidence in $UI_OUT"
