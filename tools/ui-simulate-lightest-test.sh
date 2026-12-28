#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate core/fea/src/topology core/fea/src/printed.rs core/model/src/simulation
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_lightest.rs core/model-api/src/simulation_printed.rs tools/cli
# check-all sources: tools/ui-scripts/simulate-lightest.mitcad-ui tools/ui-scripts/simulate-lightest.json
# The target Lightest in the Simulate workspace (mitcad#6645,
# app/command-notes/simulate-lightest.md), the input
# script tools/ui-scripts/simulate-lightest.mitcad-ui in the Floating and the
# Docked layout on an arm with a topology study and a print strength study
# (tools/ui-scripts/simulate-lightest.json): Target Lightest in Topology
# Settings and in Optimize Infill with the rows it shows and hides, both
# solved, their numbers in the message band, Optimization History and
# Results, each card opened again with its values. With MITCAD_UI_LOG_DIR
# the pictures of both cards and both results, light and dark, are kept
# there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-lightest-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own data folder, which ui_cleanup removes.
WORK=$UI_DATA/simulate-lightest
mkdir -p "$WORK"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-lightest.mitcad-ui
# What each body of the shape gave and how long it took, in the application's
# log.
export MITCAD_MESH_STAGES=1 MITCAD_SOLVE_STAGES=1
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-lightest-$1.mitcad" status
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same studies not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  "$CLI" run "$here/ui-scripts/simulate-lightest.json" --save "$design" > "$WORK/cli-$chrome.log" 2>&1 ||
    { cat "$WORK/cli-$chrome.log"; ui_fail "mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 2000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the Lightest driver timed out"; exit 1; }
  wait "$UI_RUNNER"
  status=$?
  if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
    cp "$WORK"/simulate-lightest-"$chrome"-*.png "$MITCAD_UI_LOG_DIR"/ 2> /dev/null || true
  fi
  [ "$status" -eq 0 ] || { cat "$UI_LOG" >&2; ui_fail "$chrome: the Lightest driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$chrome: Lightest in both cards, both solved, their results"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: the target Lightest in both layouts"
