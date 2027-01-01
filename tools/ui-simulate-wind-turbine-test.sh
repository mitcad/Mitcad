#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlowSceneOverlay.cpp app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation_wind_turbine.rs core/model/src/document/simulation_propeller.rs
# check-all sources: core/model-api/src/simulation_wind_turbine.rs core/model-api/src/simulation_propeller.rs core/model-api/src/simulation_kept.rs core/propeller
# check-all sources: tools/ui-scripts/simulate-wind-turbine.mitcad-ui tools/ui-scripts/simulate-wind-turbine.json
# The Simulate workspace's wind turbine studies (mitcad#8139,
# app/command-notes/simulate-wind-turbine.md), the input script
# tools/ui-scripts/simulate-wind-turbine.mitcad-ui in the Floating and the
# Docked layout on tools/ui-scripts/simulate-wind-turbine.json: the Wind
# Turbine tab, New Study, Wind Turbine Operating Point with the wind's arrow,
# the wind turned round and back, Solve, Wind Turbine Results with the curves
# and the colors.
# One start of the application a layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-wind-turbine-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-wind-turbine
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-wind-turbine.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-wind-turbine.json" --save "$WORK/simulate-wind-turbine.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-wind-turbine-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-wind-turbine.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the wind turbine driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the wind turbine driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: the operating point, the wind turned round, the results and curves"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: wind turbine studies in both layouts"
