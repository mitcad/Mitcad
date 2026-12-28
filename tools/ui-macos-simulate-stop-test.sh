#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulateCancel.cpp app/simulate/MainWindowSimulate.cpp app/simulate/MainWindowSimulateMesh.cpp app/simulate/MainWindowSimulateStudies.cpp
# check-all sources: app/simulate/MainWindowSimulateAirflow.cpp app/framework/Ribbon.cpp app/framework/Command.hpp app/framework/MessageLog.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp
# check-all sources: core/flow/src core/model/src/document/simulation_airflow.rs core/model/src/document/simulation.rs core/model/src/document/simulation_job_reading.rs
# check-all sources: tools/ui-scripts/simulate-stop.mitcad-ui tools/ui-scripts/simulate-stop.json
# Stopping a solve where the user sees it (mitcad#6426) in the Qt frontend on
# macOS: the shared steps tools/ui-scripts/simulate-stop.mitcad-ui in the
# Floating layout and the Docked toolbar, on the bar mitcad-cli makes
# (tools/ui-scripts/simulate-stop.json). As tools/ui-simulate-stop-test.sh
# (Linux) and tools/ui-windows-simulate-stop-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-stop-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-stop}"
mkdir -p "$UI_OUT/files"
UI_TIMEOUT=180
export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache
for chrome in floating docked; do
  design=$UI_OUT/files/simulate-stop-$chrome.mitcad
  "$cli" run "$here/ui-scripts/simulate-stop.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-stop.mitcad-ui \
    ui_run_app "simulate-stop-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' "$chrome: a solve stopped by its button, its progress and its Browser row"
  ui_expect_no_log 'TestDriver: FAIL' "$chrome: all assertions passed"
  ui_expect_log '^Simulation work stopped: its window goes$' "$chrome: the app that ends stops the solve"
  ui_expect_no_log 'still running after' "$chrome: within the time the closing waits"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: a solve stopped where the user sees it; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: a solve stopped where the user sees it; evidence in $UI_OUT"
