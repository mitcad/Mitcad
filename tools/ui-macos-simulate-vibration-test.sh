#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/SimulationResultsOverlay.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/NoteTable.cpp app/framework/NoteChart.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-vibration.mitcad-ui tools/ui-scripts/simulate-vibration.json
# The Simulate workspace's vibration studies (mitcad#6852) in the Qt
# frontend on macOS: the shared steps
# tools/ui-scripts/simulate-vibration.mitcad-ui in the Floating and the Docked
# layout on tools/ui-scripts/simulate-vibration.json: the Vibration tab, a
# study made and set up in the panels (material, Fixed, Shaking, Frequencies
# and Damping, mesh), Check, Solve, Vibration Results with the largest
# stress, the peaks named by mode, a picked point's curves and the shape
# played with its phase, a fatigue study of its stress, and the supports
# shaken at random.
# As tools/ui-simulate-vibration-test.sh (Linux) and
# tools/ui-windows-simulate-vibration-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-vibration-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-vibration}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
UI_TIMEOUT=200
made=$MITCAD_TEST_WORK/simulate-vibration.mitcad
"$cli" run "$here/ui-scripts/simulate-vibration.json" --save "$made" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-vibration-$chrome.mitcad
  cp "$made" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-vibration.mitcad-ui \
    ui_run_app "simulate-vibration-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome" \
    --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: the panels, the largest stress, the curves named by mode, the played shape, its fatigue and a random shaking"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  ui_expect_log 'Vibration verdict of Vibration1: The stress is the largest at [0-9]+ Hz, a natural frequency [(]mode 1[)]: ' "$chrome: the arm's first mode"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: vibration studies; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: vibration studies; evidence in $UI_OUT"
