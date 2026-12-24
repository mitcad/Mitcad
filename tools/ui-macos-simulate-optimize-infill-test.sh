#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/commands/InfillZonesCommands.cpp app/browser/BrowserPanel.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-optimize-infill.mitcad-ui tools/ui-scripts/simulate-optimize-infill.json
# Optimize Infill in the Simulate workspace (mitcad#6068) in the Qt
# frontend on macOS, in the Floating layout and the Docked toolbar: the
# shared steps tools/ui-scripts/simulate-optimize-infill.mitcad-ui on the
# design mitcad-cli makes (tools/ui-scripts/simulate-optimize-infill.json):
# Optimize Infill set up and solved, the zones in Results, Use in Print
# Settings, the Infill Zones row and its panel, and a 3MF for PrusaSlicer
# with the zones as modifier volumes. As
# tools/ui-simulate-optimize-infill-test.sh (Linux) and
# tools/ui-windows-simulate-optimize-infill-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-optimize-infill-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-optimize-infill}"
export MITCAD_TEST_WORK=$UI_OUT/files
# Empty: the 3MF of an earlier run would make the export ask to replace it.
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=420
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-optimize-infill-$chrome.mitcad
  "$cli" run "$here/ui-scripts/simulate-optimize-infill.json" --save "$design" \
    > "$UI_OUT/setup-$chrome.log" 2>&1 || { cat "$UI_OUT/setup-$chrome.log" >&2; exit 1; }
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-optimize-infill.mitcad-ui \
    ui_run_app "simulate-optimize-infill-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: Optimize Infill, the zones in Results, Use in Print Settings, Infill Zones and the 3MF"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  if unzip -p "$MITCAD_TEST_WORK/zones-$chrome.3mf" Metadata/Slic3r_PE_model.config | grep -q ParameterModifier; then
    echo "ok   $chrome: the 3MF has the zones as modifier volumes"
  else
    echo "FAIL $chrome: the 3MF has no infill zones"
    UI_FAILURES=$((UI_FAILURES + 1))
  fi
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: Optimize Infill; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: Optimize Infill; evidence in $UI_OUT"
