#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulateCancel.cpp app/simulate/MainWindowSimulate.cpp app/simulate/MainWindowSimulateMesh.cpp app/simulate/MainWindowSimulateStudies.cpp
# check-all sources: app/simulate/MainWindowSimulateAirflow.cpp app/framework/Ribbon.cpp app/framework/Command.hpp app/framework/MessageLog.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp
# check-all sources: core/flow/src core/model/src/document/simulation_airflow.rs core/model/src/document/simulation.rs core/model/src/document/simulation_job_reading.rs
# check-all sources: core/tetmesh/src/fieldcraft.rs
# check-all sources: tools/ui-scripts/simulate-stop.mitcad-ui tools/ui-scripts/simulate-stop.json
# Stopping a solve where the user sees it (mitcad#6426,
# app/command-notes/simulate-stop.md), the input script
# tools/ui-scripts/simulate-stop.mitcad-ui in the Floating and the Docked
# layout on tools/ui-scripts/simulate-stop.json: an airflow stopped by Cancel
# beside its progress from the Design workspace, by the Browser's menu and by
# Solve's own button, which is Cancel meanwhile and as wide; a static study
# stopped while it is meshed, Solve off on the other tab; a study deleted while
# it is solved, whose name a new one takes (mitcad#7414); and a solve left
# running, which the app that ends stops. No solve is waited for to its end.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-stop-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-stop
mkdir -p "$WORK"
export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-stop.mitcad-ui
# No multisampling, a 10 ms tick and a 60 ms settle, as
# tools/ui-simulate-airflow-test.sh: the script reads the log only and waits
# for what each step shows.
export MITCAD_VIEWPORT_AA=off MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
"$CLI" run "$here/ui-scripts/simulate-stop.json" --save "$WORK/bar.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  cp -r -- "$WORK/bar.mitcad" "$WORK/bar-$chrome.mitcad"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$WORK/bar-$chrome.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the stop driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the stop driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$chrome: a solve stopped by its button, its progress and its Browser row"
  ui_expect_log 'Simulation work stopped: its window goes' "$chrome: the app that ends stops the solve"
  if grep -q '^Simulation work .* still running after ' "$UI_LOG"; then
    ui_fail "$chrome: the solve outlived the closing: $(grep -m 1 '^Simulation work .* still running after ' "$UI_LOG")"
  fi
done
ui_finish 'UI Simulate: a solve stopped where the user sees it'
