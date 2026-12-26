#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/model-api/src/simulation_transient.rs core/fea
# check-all sources: tools/ui-scripts/simulate-thermal-over-time.mitcad-ui tools/ui-scripts/simulate-thermal-over-time.json
# Thermal studies over time in the Simulate workspace (mitcad#6152) in the Qt
# frontend on macOS, in the Floating layout and the Docked toolbar: the
# shared steps tools/ui-scripts/simulate-thermal-over-time.mitcad-ui on the
# design mitcad-cli makes (tools/ui-scripts/simulate-thermal-over-time.json):
# a study set over time in Thermal Settings, a heater on for ten minutes from
# a CSV file, solved; Results at a time, the time to reach a temperature and
# the animation over time; the probes' curves; a thermal stress study at ten
# minutes.
# As tools/ui-simulate-thermal-over-time-test.sh (Linux) and
# tools/ui-windows-simulate-thermal-over-time-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-thermal-over-time-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-thermal-over-time}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=200
printf 'Time (min),Factor\n0,1\n10,1\n10,0\n' > "$MITCAD_TEST_WORK/heater.csv"
printf 'Heater on at noon\nOff after ten minutes\n' > "$MITCAD_TEST_WORK/notes.csv"
made=$MITCAD_TEST_WORK/simulate-thermal-over-time.mitcad
"$cli" run "$here/ui-scripts/simulate-thermal-over-time.json" --save "$made" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-thermal-over-time-$chrome.mitcad
  cp "$made" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-thermal-over-time.mitcad-ui \
    ui_run_app "simulate-thermal-over-time-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: a study over time set up, solved and shown at a time, over time and as curves"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  ui_expect_log 'Simulation thermal condition Heater1 over time: 0 1; 600 1; 600 0' "$chrome: the heater's times read from the file"
  ui_expect_log 'Simulation time animation: Thermal1 shown to its end' "$chrome: the temperatures animated to the end"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: thermal studies over time; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: thermal studies over time; evidence in $UI_OUT"
