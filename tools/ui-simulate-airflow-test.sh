#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/AirflowOverlay.cpp app/view/FlowSceneOverlay.cpp app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation/airflow.rs core/model/src/document/simulation_airflow.rs core/flow
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_airflow.rs tools/cli
# check-all sources: tools/ui-scripts/simulate-airflow.mitcad-ui tools/ui-scripts/simulate-airflow.json
# The Simulate workspace's airflow studies (mitcad#6076, app/COMMANDS.md "The
# Simulate workspace: Airflow"), the input script
# tools/ui-scripts/simulate-airflow.mitcad-ui in the Floating and the Docked
# layout on a round bar (tools/ui-scripts/simulate-airflow.json): the Airflow
# tab, New Study with the wind's arrow in the view, Wind with its estimate and
# the warning of an unchecked drag, Check, Solve on the processor, the
# pressure with streamlines, the air's speed, vortices, moving dots, a section
# and a probe, and a solve on finer cells whose flow is shown while it is
# solved, then canceled.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-airflow-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-simulate-airflow.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-airflow.mitcad-ui
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-airflow-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  "$CLI" run "$here/ui-scripts/simulate-airflow.json" --save "$design" > "$WORK/cli-$chrome.log" 2>&1 ||
    { cat "$WORK/cli-$chrome.log"; ui_fail "mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  # Longer than the script's own waits for its two solves (600 and 180 s).
  for _ in $(seq 1 4500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the airflow driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the airflow driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: an airflow study, its wind, solve, results and the flow while it is solved"
  ui_expect_log '^Simulation airflow of Airflow1: settled, drag 0[.]000[0-9]+ N, checked, ' \
    "$chrome: the drag settled, held to measurements"
  ui_expect_log '^Simulation airflow so far of Airflow1: travel ' "$chrome: the flow shown while it is solved"
}

run_layout floating
run_layout docked
ui_finish "UI Simulate: airflow studies in both layouts"
