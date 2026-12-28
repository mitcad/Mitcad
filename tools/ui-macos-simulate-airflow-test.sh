#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/AirflowOverlay.cpp app/view/FlowSceneOverlay.cpp app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-airflow.mitcad-ui tools/ui-scripts/simulate-airflow-docked.mitcad-ui
# check-all sources: tools/ui-scripts/simulate-airflow.json
# The Simulate workspace's airflow studies (mitcad#6076) in the Qt frontend on
# macOS: the shared steps tools/ui-scripts/simulate-airflow.mitcad-ui in the
# Floating layout, and what the Docked toolbar's layout places of them,
# tools/ui-scripts/simulate-airflow-docked.mitcad-ui, on the round bar mitcad-cli
# makes (tools/ui-scripts/simulate-airflow.json): the External Flow tab, New Study,
# Incoming Flow with its estimate and warning, Check, Solve on the processor, the
# results' picture and its choices, a probe, and the flow shown while it is
# solved. As tools/ui-simulate-airflow-test.sh (Linux) and
# tools/ui-windows-simulate-airflow-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-airflow-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-airflow}"
mkdir -p "$UI_OUT/files"
UI_TIMEOUT=240
for chrome in floating docked; do
  script=simulate-airflow.mitcad-ui
  if [ "$chrome" = docked ]; then
    script=simulate-airflow-docked.mitcad-ui
  fi
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$UI_OUT/files/simulate-airflow-$chrome.mitcad
  "$cli" run "$here/ui-scripts/simulate-airflow.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/$script \
    ui_run_app "simulate-airflow-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  # The Floating script waits for the flow shown while it is solved.
  ui_expect_log 'TestDriver: done' "$chrome: an airflow study, its wind, solve and results"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  ui_expect_log '^Simulation airflow of ExternalFlow1: settled, drag 0[.]000[0-9]+ N, checked, ' \
    "$chrome: the drag settled, held to measurements"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: airflow studies; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: airflow studies; evidence in $UI_OUT"
