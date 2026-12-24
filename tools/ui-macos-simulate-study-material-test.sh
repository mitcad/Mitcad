#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp core/model-api/src/simulation.rs
# check-all sources: tools/ui-scripts/simulate-study-material.mitcad-ui tools/ui-scripts/simulate-study-material.json
# Study Material's body's own material and a study's override (mitcad#5925)
# in the Qt frontend on macOS, in the Floating layout and the Docked
# toolbar: the shared steps tools/ui-scripts/simulate-study-material.mitcad-ui
# on the design mitcad-cli makes (tools/ui-scripts/simulate-study-material.json).
# As tools/ui-simulate-study-material-test.sh (Linux) and
# tools/ui-windows-simulate-study-material-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-study-material-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-study-material}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=300
for chrome in floating docked; do
  design=$MITCAD_TEST_WORK/study-material-$chrome.mitcad
  "$cli" run "$here/ui-scripts/simulate-study-material.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-study-material.mitcad-ui \
    ui_run_app "simulate-study-material-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: the body's own by default, an override said and marked, the body's own material unchanged, the override taken off"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: Study Material's body's own material; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: Study Material's body's own material; evidence in $UI_OUT"
