#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model-api/src/simulation.rs core/model-api/src/simulation_drop.rs
# check-all sources: core/fea/src/impact tools/ui-scripts/simulate-drop.mitcad-ui tools/ui-scripts/simulate-drop.json
# Drop studies in the app (mitcad#7011, app/command-notes/drop.md), the input
# script tools/ui-scripts/simulate-drop.mitcad-ui in the Floating and the
# Docked layout on tools/ui-scripts/simulate-drop.json:
# a drop study made by a script and edited from its row in the Browser keeps
# its settings; a plastic case dropped from a meter on its corner is set up on
# the Drop Test tab, its solve's time told, canceled twice and solved, its results
# read in Drop Test Results and its motion played, in metric and in inches; a knock.
# One start of the application a layout, each with two solves cut short and one
# to its end.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-drop-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-drop
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-drop.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-drop.json" --save "$WORK/simulate-drop.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-drop-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-drop.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$chrome" --open "$design"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the drop driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the drop driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: a script's drop study keeps its settings; a case dropped on its corner is set up, solved, read and played"
  ui_expect_log 'Drop estimate of DropTest1: Solving takes about ' "$chrome: the solve's time is told before the solve"
  ui_expect_log 'Drop solved: DropTest1: The highest stress is ' "$chrome: the solve ends with its verdict in words"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: drop studies in both layouts"
