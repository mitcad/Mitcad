#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-fatigue.mitcad-ui tools/ui-scripts/simulate-fatigue.json
# check-all sources: tools/ui-scripts/simulate-fatigue-load.csv
# The Simulate workspace's fatigue studies (mitcad#6150) in the Qt
# frontend on macOS, in the Floating layout and the Docked toolbar: the
# shared steps tools/ui-scripts/simulate-fatigue.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/simulate-fatigue.json): the Fatigue
# tab, New Study of a static study, Fatigue Settings with the S-N curve,
# Load Cycles with a history from a file, Solve, Fatigue Results with the
# life on the bodies, the study's eye, more cycles, and a static study
# changed.
# As tools/ui-simulate-fatigue-test.sh (Linux) and
# tools/ui-windows-simulate-fatigue-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-fatigue-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-fatigue}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=200
made=$MITCAD_TEST_WORK/simulate-fatigue.mitcad
cp "$here/ui-scripts/simulate-fatigue-load.csv" "$MITCAD_TEST_WORK/simulate-fatigue-load.csv"
"$cli" run "$here/ui-scripts/simulate-fatigue.json" --save "$made" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-fatigue-$chrome.mitcad
  cp "$made" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-fatigue.mitcad-ui \
    ui_run_app "simulate-fatigue-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome" \
    --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: the settings, the load cycles, the life on the bodies, the eye and results out of date"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  ui_expect_log 'Fatigue verdict of Fatigue1: Cracks after about ' "$chrome: the plate cracks before its cycles"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: fatigue studies; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: fatigue studies; evidence in $UI_OUT"
