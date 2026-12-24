#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation_fatigue.rs core/model-api/src/simulation_fatigue.rs
# check-all sources: core/fea/src/fatigue tools/ui-scripts/simulate-fatigue.mitcad-ui tools/ui-scripts/simulate-fatigue.json
# check-all sources: tools/ui-scripts/simulate-fatigue-load.csv
# The Simulate workspace's fatigue studies (mitcad#6150, app/COMMANDS.md
# "The Simulate workspace: Fatigue"), the input script
# tools/ui-scripts/simulate-fatigue.mitcad-ui in the Floating and the Docked
# layout on tools/ui-scripts/simulate-fatigue.json: the Fatigue tab, New
# Study of a static study, Fatigue Settings with the S-N curve, Load Cycles
# with a history from a file, Solve, Fatigue Results with the life on the
# bodies, the study's eye, more cycles, and a static study changed.
# One start of the application a layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-fatigue-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-fatigue
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-fatigue.mitcad-ui
cp "$here/ui-scripts/simulate-fatigue-load.csv" "$WORK/simulate-fatigue-load.csv"
"$CLI" run "$here/ui-scripts/simulate-fatigue.json" --save "$WORK/simulate-fatigue.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-fatigue-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-fatigue.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$chrome" --open "$design"
  for _ in $(seq 1 500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the fatigue driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the fatigue driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: the settings, the load cycles, the life on the bodies, the eye and results out of date"
  ui_expect_log 'Fatigue verdict of Fatigue1: Cracks after about ' "$chrome: the plate cracks before its cycles"
}

run_layout floating
run_layout docked
ui_finish "UI Simulate: fatigue studies in both layouts"
