#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/NoteRow.cpp app/framework/NoteTable.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ListLineLayout.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-loads.mitcad-ui tools/ui-scripts/simulate-loads.json
# Load cases, forces by geometry, reactions and the mesh before the solve in
# the Simulate workspace (mitcad#6149) in the Qt frontend on macOS, in the
# Floating layout and the Docked toolbar: the shared steps
# tools/ui-scripts/simulate-loads.mitcad-ui on the design mitcad-cli makes
# (tools/ui-scripts/simulate-loads.json): a force into a slanted face, a
# rotation, two load cases with factors, the mesh estimate, the mesh made and
# shown before the solve, each case's reactions beside its loads, and a
# contact's conductance.
# As tools/ui-simulate-loads-test.sh (Linux) and
# tools/ui-windows-simulate-loads-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-loads-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-loads}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=200
made=$MITCAD_TEST_WORK/simulate-loads.mitcad
"$cli" run "$here/ui-scripts/simulate-loads.json" --save "$made" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-loads-$chrome.mitcad
  cp "$made" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-loads.mitcad-ui \
    ui_run_app "simulate-loads-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: a force into a slanted face, a rotation, two load cases, the mesh before the solve, the reactions and a conductance"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  ui_expect_log 'Simulation mesh panel: Bar, meshed' "$chrome: the mesh shown before the solve"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: Simulate loads; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: Simulate loads; evidence in $UI_OUT"
