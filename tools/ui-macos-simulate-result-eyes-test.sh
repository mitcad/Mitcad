#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/BrowserEyeSwipe.cpp
# check-all sources: tools/ui-scripts/simulate-result-eyes.mitcad-ui tools/ui-scripts/simulate-result-eyes.json
# The studies' Show eyes and the results that follow the current study
# (mitcad#5924) in the Qt frontend on macOS, in the Floating layout and the
# Docked toolbar: the shared steps
# tools/ui-scripts/simulate-result-eyes.mitcad-ui on the design mitcad-cli
# makes (tools/ui-scripts/simulate-result-eyes.json): a static and a thermal
# study solved, each study's eye showing its results and its tab, one at a
# time, the results following the tabs, Hide Results, an unsolved study's
# eye. As tools/ui-simulate-result-eyes-test.sh (Linux) and
# tools/ui-windows-simulate-result-eyes-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-result-eyes-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-result-eyes}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=420
for chrome in floating docked; do
  design=$MITCAD_TEST_WORK/result-eyes-$chrome.mitcad
  "$cli" run "$here/ui-scripts/simulate-result-eyes.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-result-eyes.mitcad-ui \
    ui_run_app "simulate-result-eyes-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: two solved studies' eyes, one at a time, the results following the tabs, Hide Results, an unsolved study's eye"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: the studies' Show eyes; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: the studies' Show eyes; evidence in $UI_OUT"
