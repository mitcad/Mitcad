#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate core/fea/src/topology core/fea/src/printed.rs core/model/src/simulation
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_lightest.rs core/model-api/src/simulation_printed.rs tools/cli
# check-all sources: tools/ui-scripts/simulate-lightest.mitcad-ui tools/ui-scripts/simulate-lightest-docked.mitcad-ui tools/ui-scripts/simulate-lightest.json
# The target Lightest in the Simulate workspace (mitcad#6645,
# app/command-notes/simulate-lightest.md), the input
# script tools/ui-scripts/simulate-lightest.mitcad-ui in the Floating layout
# on an arm with a topology study and a print strength study
# (tools/ui-scripts/simulate-lightest.json): Target Lightest in Topology
# Settings and in Optimize Infill with the rows it shows and hides, both
# solved, their numbers in the message band, Optimization History and
# Results, each card opened again with its values. The Docked layout runs what
# it places of that, tools/ui-scripts/simulate-lightest-docked.mitcad-ui. With
# MITCAD_UI_LOG_DIR the Floating pass's pictures of both cards and both
# results, light and dark, are kept there.
#
# The solves do not depend on the layout and are most of the test's time
# (mitcad#7197): the Floating pass solves, the Docked pass opens a copy of the
# design with the same settings and its Solve finds those results in the cache.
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
# No multisampling, a 10 ms tick and a 60 ms settle after an input (as
# tools/ui-simulate-airflow-test.sh): no step reads the view's pixels, and
# each waits for what it shows, not for a time.
export MITCAD_VIEWPORT_AA=off MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
# What each body of the shape gave and how long it took, in the application's
# log.
export MITCAD_MESH_STAGES=1 MITCAD_SOLVE_STAGES=1
ui_start_display

"$CLI" run "$here/ui-scripts/simulate-lightest.json" --save "$WORK/simulate-lightest.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache

# run_layout <layout> <input script>: the script in that layout, on a copy of
# the design.
run_layout() {
  local chrome=$1 design="$WORK/simulate-lightest-$1.mitcad" status
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome MITCAD_TEST_INPUT=$here/ui-scripts/$2
  cp -r -- "$WORK/simulate-lightest.mitcad" "$design"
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

run_layout floating simulate-lightest.mitcad-ui
if ui_layout_part docked; then
  run_layout docked simulate-lightest-docked.mitcad-ui
fi
ui_finish "UI Simulate: the target Lightest in both layouts"
