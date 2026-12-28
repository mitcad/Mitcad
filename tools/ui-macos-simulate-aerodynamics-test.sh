#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlightView.cpp app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: tools/ui-scripts/simulate-aerodynamics.mitcad-ui tools/ui-scripts/simulate-aerodynamics.json
# Aircraft studies and Test Flight in the Simulate workspace (mitcad#6073,
# mitcad#6077) in the Qt frontend on macOS, in the Floating layout and the
# Docked toolbar: the shared steps
# tools/ui-scripts/simulate-aerodynamics.mitcad-ui on the glider mitcad-cli
# makes (tools/ui-scripts/simulate-aerodynamics.json), as
# tools/ui-simulate-aerodynamics-test.sh (Linux) and
# tools/ui-windows-simulate-aerodynamics-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-aerodynamics-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-aerodynamics}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=60
mkdir -p "$MITCAD_TEST_WORK"
printf '30 m' > "$MITCAD_TEST_WORK/height.txt"
UI_TIMEOUT=48
design=$MITCAD_TEST_WORK/simulate-aerodynamics.mitcad
"$cli" run "$here/ui-scripts/simulate-aerodynamics.json" --save "$design" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-aerodynamics.mitcad-ui \
    ui_run_app "simulate-aerodynamics-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" --open "$design"
  ui_expect_log '^TestDriver: captured flight_height_label = Height 3[.,]0 m [(]testFlightHeightNow[.]text[)]$' "$chrome: the test flight height label shows 3 m"
  ui_expect_log 'TestDriver: done' \
    "$chrome: the aircraft read, solved and shown at the sliders' flight, a flight mode, and a test flight"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
  if [ "$chrome" = floating ]; then
    last=$(grep -E '^Ribbon collapsed SIMULATE_AERODYNAMICS: ' "$UI_LOG_FILE" | tail -n 1)
    if [ "$last" != "Ribbon collapsed SIMULATE_AERODYNAMICS: none" ]; then
      echo "FAIL $chrome: the Aircraft tab does not fit 1024 px ('${last:-no line}')"
      UI_FAILURES=$((UI_FAILURES + 1))
    fi
  fi
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: aerodynamics studies; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: aerodynamics studies; evidence in $UI_OUT"
