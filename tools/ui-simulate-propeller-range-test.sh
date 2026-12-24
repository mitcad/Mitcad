#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlowSceneOverlay.cpp app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model-api/src/simulation_kept.rs core/model-api/src/simulation_propeller.rs core/propeller
# check-all sources: tools/ui-scripts/simulate-propeller-range.mitcad-ui tools/ui-scripts/simulate-propeller.json
# The Simulate workspace's parameter ranges (mitcad#6123, app/COMMANDS.md
# "The Simulate workspace: flow studies"), the input script
# tools/ui-scripts/simulate-propeller-range.mitcad-ui in the Floating and the Docked
# layout on tools/ui-scripts/simulate-propeller.json: a
# propeller study solved at three pitches in Parameter Range, the best step
# by the shaft power marked, the design as it was until Use These Values
# puts that step's pitch into it.
# One start of the application a layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-propeller-range-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-propeller-range
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-propeller-range.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-propeller.json" --save "$WORK/simulate-propeller-range.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-propeller-range-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-propeller-range.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the propeller driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the propeller driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: a range of three pitches solved on a copy, the best step marked and used"
  ui_expect_log 'Flow study Propeller1 range done: 3 step(s)' "$chrome: three steps solved"
  ui_expect_log 'Flow study Propeller1 values used: step 1: Pitch, Factor' "$chrome: the best step's pitch put into the design"
}

run_layout floating
run_layout docked
ui_finish "UI Simulate: parameter ranges in both layouts"
