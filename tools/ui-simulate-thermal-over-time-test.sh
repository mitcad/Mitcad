#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation.rs core/model-api/src/simulation_transient.rs core/fea
# check-all sources: tools/ui-scripts/simulate-thermal-over-time.mitcad-ui tools/ui-scripts/simulate-thermal-over-time.json
# Thermal studies over time in the Simulate workspace (mitcad#6152,
# app/COMMANDS.md "The Simulate workspace: thermal studies over time"), the
# input script tools/ui-scripts/simulate-thermal-over-time.mitcad-ui in the
# Floating and the Docked layout on
# tools/ui-scripts/simulate-thermal-over-time.json:
# a study set over time in Thermal Settings, a heater on for ten minutes from
# a CSV file, solved; Results at a time, the time to reach a temperature and
# the animation over time; the probes' curves; a thermal stress study at ten
# minutes.
# One start of the application a layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-thermal-over-time-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-thermal-over-time
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-thermal-over-time.mitcad-ui
printf 'Time (min),Factor\n0,1\n10,1\n10,0\n' > "$WORK/heater.csv"
printf 'Heater on at noon\nOff after ten minutes\n' > "$WORK/notes.csv"
"$CLI" run "$here/ui-scripts/simulate-thermal-over-time.json" --save "$WORK/simulate-thermal-over-time.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-thermal-over-time-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-thermal-over-time.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$chrome" --open "$design"
  for _ in $(seq 1 500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the thermal driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the thermal driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: a study over time set up, solved and shown at a time, over time and as curves"
  ui_expect_log 'Simulation thermal condition Heater1 over time: 0 1; 600 1; 600 0' "$chrome: the heater's times read from the file"
  ui_expect_log 'Simulation time animation: Thermal1 shown to its end' "$chrome: the temperatures animated to the end"
}

run_layout floating
run_layout docked
ui_finish "UI Simulate: thermal studies over time in both layouts"
