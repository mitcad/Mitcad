#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model-api/src/simulation.rs core/model-api/src/simulation_drop.rs
# check-all sources: core/fea/src/impact tools/ui-scripts/simulate-drop.mitcad-ui tools/ui-scripts/simulate-drop.json
# Drop studies in the app (mitcad#7011) in the Qt frontend on macOS, in the
# Floating layout and the Docked toolbar: the shared steps
# tools/ui-scripts/simulate-drop.mitcad-ui on the design mitcad-cli makes
# (tools/ui-scripts/simulate-drop.json):
# a drop study made by a script and edited from its row in the Browser keeps
# its settings; a plastic case dropped from a meter on its corner is set up on
# the Drop Test tab, its solve's time told, canceled twice and solved, its results
# read in Drop Test Results and its motion played, in metric and in inches; a knock.
# As tools/ui-simulate-drop-test.sh (Linux) and
# tools/ui-windows-simulate-drop-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-drop-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-drop}"
# Keep the reports from earlier runs and avoid their overwrite prompts.
MITCAD_TEST_WORK=$(mktemp -d "$UI_OUT/files.XXXXXX") || exit 2
export MITCAD_TEST_WORK
UI_TIMEOUT=400
made=$MITCAD_TEST_WORK/simulate-drop.mitcad
"$cli" run "$here/ui-scripts/simulate-drop.json" --save "$made" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-drop-$chrome.mitcad
  cp "$made" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-drop.mitcad-ui \
    ui_run_app "simulate-drop-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome" \
    --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: a script's drop study keeps its settings; a case dropped on its corner is set up, solved, read and played"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  ui_expect_log 'Drop estimate of DropTest1: Solving takes about ' "$chrome: the solve's time is told before the solve"
  ui_expect_log 'Drop solved: DropTest1: The highest stress is ' "$chrome: the solve ends with its verdict in words"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: drop studies; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: drop studies; evidence in $UI_OUT"
