#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowSelectionStep.cpp app/framework/SelectionStep.hpp app/OcctViewer.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowSelection.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/selection-step.mitcad-ui tools/ui-scripts/selection-step.json
# Select Parent and Select Child (mitcad#5212) in the Qt frontend on macOS:
# the shared steps tools/ui-scripts/selection-step.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/selection-step.json): an edge stepped up
# by Command+Shift+wheel (the driver's ctrl is Command) to the top and back
# down, a root body's face through the command search, a face of a component
# placed twice through the selection card's arrows, and the wheel without
# the keys or in a command's panel stepping nothing. As
# tools/ui-selection-step-test.sh (Linux) and
# tools/ui-windows-selection-step-test.ps1 (Windows).
# Usage: bash tools/ui-macos-selection-step-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-selection-step}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/selection-step.json" --save "$MITCAD_TEST_WORK/selection-step.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
UI_TIMEOUT=240
MITCAD_TEST_INPUT=$here/ui-scripts/selection-step.mitcad-ui \
  ui_run_app selection-step --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/selection-step.mitcad"
ui_expect_log 'Select Parent: 1 component to 1 component' 'the nested occurrence stepped up to the top-level one'
ui_expect_log 'Select Child: 1 body to 1 edge' 'the wheel walked back down to the edge'
ui_expect_log 'Selection card Select Parent' 'the card arrow stepped up'
ui_expect_log 'TestDriver: done' 'edges, faces, bodies and occurrences stepped up and down'
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' 'all assertions passed'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: selection step; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: selection step; evidence in $UI_OUT"
