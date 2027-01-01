#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/AirflowOverlay.cpp app/view/FlowSceneOverlay.cpp app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation/airflow.rs core/model/src/document/simulation_airflow.rs core/flow
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_airflow.rs core/model-api/src/simulation_airflow_curves.rs core/model-api/src/simulation_path.rs tools/cli
# check-all sources: tools/ui-scripts/simulate-airflow.mitcad-ui tools/ui-scripts/simulate-airflow-docked.mitcad-ui
# check-all sources: tools/ui-scripts/simulate-airflow.json
# The Simulate workspace's airflow studies (mitcad#6076, app/COMMANDS.md "The
# Simulate workspace: External Flow") on a round bar
# (tools/ui-scripts/simulate-airflow.json). The Floating layout runs the whole
# scenario, tools/ui-scripts/simulate-airflow.mitcad-ui: the External Flow
# tab, New Study with the flow's arrow in the view, Incoming Flow with its estimate and
# the warning of an unchecked drag, Check, Solve on the processor, the
# pressure with streamlines, the flow's speed, vortices, moving dots, a section
# and a probe, the lines' look, the pressure around the section and a curve along
# two edges (mitcad#8145), and a solve on finer cells whose flow is shown while it is
# solved, then canceled; the solved study deleted and made again by its name,
# without its results (mitcad#7414). The Docked layout runs what it places of that,
# tools/ui-scripts/simulate-airflow-docked.mitcad-ui (mitcad#6867): the tab,
# the panels and their rows, the picks beside them and the status line.
#
# The first study's solve does not depend on the layout (mitcad#6554): the
# Floating pass solves it, the Docked pass opens a copy of the design and its
# Solve finds those results in the cache, as a user's does who opens a solved
# design again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-airflow-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-airflow.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# No multisampling (as mitcad#5989): the test reads the log and the panels'
# geometry, never the view's pixels.
export MITCAD_VIEWPORT_AA=off
# A 10 ms tick and a 60 ms settle after an input, in place of 50 and 250 ms
# (as tools/ui-cube-navigate-test.sh): the scripts wait for what each step
# shows, not for a time.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
ui_start_display

"$CLI" run "$here/ui-scripts/simulate-airflow.json" --save "$WORK/simulate-airflow.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache

# run_layout <layout> <input script>: the script in that layout, on a copy of
# the design.
run_layout() {
  local chrome=$1 design="$WORK/simulate-airflow-$1.mitcad" solved=solved
  echo "--- $chrome"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  cp -r -- "$WORK/simulate-airflow.mitcad" "$design"
  # Results that an earlier pass left are found.
  [ -d "$MITCAD_SIMULATION_CACHE" ] && solved='from the cache'
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  # Longer than the script's own waits for its two solves (600 and 180 s).
  for _ in $(seq 1 4500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the airflow driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the airflow driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$chrome: an airflow study, its wind, solve and results"
  # The application's own text: the driver's log quotes the script's patterns.
  ui_expect_log "Simulation solved ExternalFlow1: 0 load case(s), $solved" "$chrome: the results are $solved"
}

run_layout floating simulate-airflow.mitcad-ui
if ui_layout_part docked; then
  run_layout docked simulate-airflow-docked.mitcad-ui
fi
ui_finish "UI Simulate: airflow studies in both layouts"
