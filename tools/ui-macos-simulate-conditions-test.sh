#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/resources/layout/default.json core/model-api/src/simulation.rs core/model/src/simulation/conditions.rs core/model/src/document/simulation_conditions.rs
# check-all sources: tools/ui-scripts/simulate-conditions.mitcad-ui tools/ui-scripts/simulate-conditions.json
# Elastic Support, Point Mass, a pressure's liquid and a load's area
# (mitcad#6151) in the Qt frontend on macOS, in the Floating layout and the
# Docked toolbar: the shared steps
# tools/ui-scripts/simulate-conditions.mitcad-ui on the design mitcad-cli
# makes (tools/ui-scripts/simulate-conditions.json). As
# tools/ui-simulate-conditions-test.sh (Linux) and
# tools/ui-windows-simulate-conditions-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-conditions-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-conditions}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=300
for chrome in floating docked; do
  design=$MITCAD_TEST_WORK/conditions-$chrome.mitcad
  "$cli" run "$here/ui-scripts/simulate-conditions.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-conditions.mitcad-ui \
    ui_run_app "simulate-conditions-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: an elastic support, a force on a sketch's area, a point mass and a liquid set, solved and edited"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: elastic supports, point masses, liquids and areas; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: elastic supports, point masses, liquids and areas; evidence in $UI_OUT"
