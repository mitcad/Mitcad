#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/browser/BrowserController.cpp core/model/src/simulation core/model-api/src/simulation.rs
# check-all sources: core/fea tools/cli tools/ui-scripts/simulate.mitcad-ui tools/ui-scripts/simulate.json
# The Simulate workspace (mitcad#1335, mitcad#3283) in the Qt frontend on macOS: the
# shared steps tools/ui-scripts/simulate.mitcad-ui on the design mitcad-cli
# makes (tools/ui-scripts/simulate.json): a study made, its supports, loads
# and material set, checked, solved, and its results and Browser rows read.
# As tools/ui-simulate-test.sh (Linux) and tools/ui-windows-simulate-test.ps1
# (Windows).
# Usage: bash tools/ui-macos-simulate-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate}"
# Keep reports from earlier runs and avoid their overwrite prompts.
MITCAD_TEST_WORK=$(mktemp -d "$UI_OUT/files.XXXXXX") || exit 2
export MITCAD_TEST_WORK
"$cli" run "$here/ui-scripts/simulate.json" --save "$MITCAD_TEST_WORK/simulate.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
UI_TIMEOUT=540
MITCAD_TEST_INPUT=$here/ui-scripts/simulate.mitcad-ui \
  ui_run_app simulate --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$MITCAD_TEST_WORK/simulate.mitcad"
ui_expect_log 'TestDriver: done' "a study set up, checked and solved, its results and the Browser's rows read"
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' 'all assertions passed'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: the Simulate workspace; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: the Simulate workspace; evidence in $UI_OUT"
