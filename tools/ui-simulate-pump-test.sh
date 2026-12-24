#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlowSceneOverlay.cpp app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation_pump.rs core/pump
# check-all sources: tools/ui-scripts/simulate-pump.mitcad-ui tools/ui-scripts/simulate-pump.json
# The Simulate workspace's pump studies (mitcad#6075, app/COMMANDS.md
# "The Simulate workspace: pump studies"), the input script
# tools/ui-scripts/simulate-pump.mitcad-ui in the Floating and the Docked
# layout on tools/ui-scripts/simulate-pump.json: the Pump
# tab, New Study, Pump Operating Point with the impeller as read, Solve,
# Pump Results with the casing in words and the two arrows at a blade, the
# throat area given, and the study's eye.
# One start of the application a layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-pump-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-pump
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-pump.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-pump.json" --save "$WORK/simulate-pump.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-pump-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-pump.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the pump driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the pump driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: the operating point, results with the arrows at a blade, a given throat area and the eye"
  ui_expect_log 'Simulation scene: Pump1 2 arrows ' "$chrome: the two arrows at a blade shown"
}

run_layout floating
run_layout docked
ui_finish "UI Simulate: pump studies in both layouts"
