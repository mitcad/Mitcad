#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate core/fea/src/topology core/model/src/simulation core/model-api/src/simulation_lightest.rs
# check-all sources: tools/ui-scripts/simulate-lightest.mitcad-ui tools/ui-scripts/simulate-lightest.json
# The target Lightest in the Simulate workspace (mitcad#6645) in the Qt
# frontend on macOS, in the Floating layout and the Docked toolbar: the
# shared steps tools/ui-scripts/simulate-lightest.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/simulate-lightest.json): Target
# Lightest in Topology Settings and in Optimize Infill, both solved, their
# numbers in Results. As tools/ui-simulate-lightest-test.sh (Linux) and
# tools/ui-windows-simulate-lightest-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-lightest-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-lightest}"
export MITCAD_TEST_WORK=$UI_OUT/files
# The shared result assertions use decimal points regardless of the host locale.
export MITCAD_TEST_C_LOCALE=1
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=420
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same studies not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-lightest-$chrome.mitcad
  "$cli" run "$here/ui-scripts/simulate-lightest.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-lightest.mitcad-ui \
    ui_run_app "simulate-lightest-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' "$chrome: Lightest in both cards, both solved, their results"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: the target Lightest; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: the target Lightest; evidence in $UI_OUT"
