#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-print-strength.mitcad-ui tools/ui-scripts/simulate-print-strength.json
# The Simulate workspace's print strength studies (mitcad#5986) in the Qt
# frontend on macOS, in the Floating layout and the Docked toolbar: the
# shared steps tools/ui-scripts/simulate-print-strength.mitcad-ui on the
# design mitcad-cli makes (tools/ui-scripts/simulate-print-strength.json):
# the Print Strength tab (in the Floating layout it fits 1024 px with its
# labels), New Study, Study Material, Fixed and Pressure, Print Settings
# with each value's source and a layer height of the study's own, Use in
# Print Settings, Check ready, Solve and the printed safety factors in
# Results. As tools/ui-simulate-print-strength-test.sh (Linux) and
# tools/ui-windows-simulate-print-strength-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-print-strength-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-print-strength}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=420
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-print-strength-$chrome.mitcad
  "$cli" run "$here/ui-scripts/simulate-print-strength.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-print-strength.mitcad-ui \
    ui_run_app "simulate-print-strength-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: a print strength study, its print settings and their sources, Use in Print Settings, check, solve and the safety factors"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  ui_expect_log '^Simulation print settings used: PrintStrength1: layer_height into F1[.]b0$' \
    "$chrome: Use in Print Settings wrote the study's own value"
  if [ "$chrome" = floating ]; then
    last=$(grep -E '^Ribbon collapsed SIMULATE_PRINT_STRENGTH: ' "$UI_LOG_FILE" | tail -n 1)
    if [ "$last" != "Ribbon collapsed SIMULATE_PRINT_STRENGTH: none" ]; then
      echo "FAIL $chrome: the Print Strength tab does not fit 1024 px with its labels ('${last:-no line}')"
      UI_FAILURES=$((UI_FAILURES + 1))
    fi
  fi
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: print strength studies; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: print strength studies; evidence in $UI_OUT"
