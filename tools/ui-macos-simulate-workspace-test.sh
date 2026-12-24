#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp
# check-all sources: tools/ui-scripts/simulate-workspace.mitcad-ui tools/ui-scripts/simulate.json
# The Simulate workspace (mitcad#5712) in the Qt frontend on macOS, in the
# Floating layout and the Docked toolbar: the shared steps
# tools/ui-scripts/simulate-workspace.mitcad-ui on the design mitcad-cli
# makes (tools/ui-scripts/simulate.json): Simulate right after Design in
# the selector's list, its tabs the study types, New Study of the tab's
# type, a study's Browser row showing its type's tab, the glyphs only in the
# workspace. As tools/ui-simulate-workspace-test.sh (Linux) and
# tools/ui-windows-simulate-workspace-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-workspace-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-workspace}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=300
for chrome in floating docked; do
  design=$MITCAD_TEST_WORK/simulate-$chrome.mitcad
  "$cli" run "$here/ui-scripts/simulate.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-workspace.mitcad-ui \
    ui_run_app "simulate-workspace-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: a study of each tab's type, the Browser's rows showing their type's tab, the glyphs only in the workspace"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: the Simulate workspace; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: the Simulate workspace; evidence in $UI_OUT"
