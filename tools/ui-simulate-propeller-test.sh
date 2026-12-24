#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlowSceneOverlay.cpp app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation_propeller.rs core/model-api/src/simulation_kept.rs core/propeller
# check-all sources: tools/ui-scripts/simulate-propeller.mitcad-ui tools/ui-scripts/simulate-propeller.json
# The Simulate workspace's propeller studies (mitcad#6074, mitcad#6123, app/COMMANDS.md
# "The Simulate workspace: propeller studies" and "The Simulate
# workspace: flow studies"), the input script
# tools/ui-scripts/simulate-propeller.mitcad-ui in the Floating and the Docked
# layout on tools/ui-scripts/simulate-propeller.json: the
# Propeller tab, New Study, Propeller Operating Point with the blades as
# read and a section shown on the blade, Solve, Propeller Results with the
# thrust's arrow and the angle of attack, the pitch changed from the study,
# and a kept result compared and used.
# One start of the application a layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-propeller-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-propeller
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-propeller.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-propeller.json" --save "$WORK/simulate-propeller.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-propeller-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-propeller.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the propeller driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the propeller driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: the operating point, results, design parameters and kept results"
  ui_expect_log 'Flow study Propeller1 result kept: Result 1' "$chrome: a result kept"
  ui_expect_log 'Flow study Propeller1 values used: Result 1: Pitch, Factor' "$chrome: the kept result's pitch put back into the design"
}

run_layout floating
run_layout docked
ui_finish "UI Simulate: propeller studies in both layouts"
