#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/framework/Ribbon.cpp app/framework/SelectionCreate.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-bar.mitcad-ui tools/ui-scripts/simulate.json
# The Simulate bar and card per study type (mitcad#5947) in the Qt frontend
# on macOS, in the Floating layout and the Docked toolbar: the shared steps
# tools/ui-scripts/simulate-bar.mitcad-ui on the design mitcad-cli makes
# (tools/ui-scripts/simulate.json): the buttons per tab, no menu arrow
# under a group of one command, disabled buttons and their tooltips, New
# Study's name and no Type choice, the card's "Add to study" row, a Browser
# edit showing the study's tab; in the Floating layout every type's tab
# fits 1024 px with its labels; Solve never collapses in either layout
# (mitcad#6479). As tools/ui-simulate-bar-test.sh (Linux)
# and tools/ui-windows-simulate-bar-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-bar-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-bar}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=300
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  design=$MITCAD_TEST_WORK/simulate-$chrome.mitcad
  "$cli" run "$here/ui-scripts/simulate.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-bar.mitcad-ui \
    ui_run_app "simulate-bar-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: the bar per tab, the disabled buttons' reasons, New Study's name, the card's Add to study row, a Browser edit on its tab"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  left=$(grep -E '^Ribbon (collapsed|more) SIMULATE_[A-Z_]+: (.*, )?SOLVE(,|$)' "$UI_LOG_FILE" | head -n 1)
  if [ -n "$left" ]; then
    echo "FAIL $chrome: Solve left the toolbar ('$left')"
    UI_FAILURES=$((UI_FAILURES + 1))
  fi
  if [ "$chrome" = floating ]; then
    for tab in STATIC MODAL BUCKLING THERMAL THERMAL_STRESS NONLINEAR TOPOLOGY; do
      last=$(grep -E "^Ribbon collapsed SIMULATE_$tab: " "$UI_LOG_FILE" | tail -n 1)
      if [ "$last" != "Ribbon collapsed SIMULATE_$tab: none" ]; then
        echo "FAIL $chrome: the $tab tab does not fit 1024 px with its labels ('${last:-no line}')"
        UI_FAILURES=$((UI_FAILURES + 1))
      fi
    done
  fi
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: the Simulate bar; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: the Simulate bar; evidence in $UI_OUT"
