#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/view/FlightView.cpp app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/aero core/airfoil core/flight core/ffi/src/flight.rs
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_aerodynamics.rs tools/cli
# check-all sources: tools/ui-scripts/simulate-aerodynamics.mitcad-ui tools/ui-scripts/simulate-aerodynamics.json
# Aircraft studies and Test Flight in the Simulate workspace (mitcad#6073,
# mitcad#6077, app/COMMANDS.md "The Simulate workspace: Aircraft"), the
# input script tools/ui-scripts/simulate-aerodynamics.mitcad-ui in the
# Floating and the Docked layout in a 1024 x 768 window, on a glider with its
# study (tools/ui-scripts/simulate-aerodynamics.json): the tab, the Browser's
# rows, Surfaces with the sections drawn, Flight Conditions, Solve, Results
# whose picture follows the angle of attack, Flight Modes, and a Test Flight
# that is paused, touches the ground, is reset, takes a pasted height with its
# unit (mitcad#6813) and is closed; then an Aircraft Load on the wing's spar and
# a range of its angle by the spar's height (mitcad#8144).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-aerodynamics-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the library's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/simulate-aerodynamics
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
printf '30 m' > "$WORK/height.txt"
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-aerodynamics.mitcad-ui
ui_start_display
design=$WORK/simulate-aerodynamics.mitcad
"$CLI" run "$here/ui-scripts/simulate-aerodynamics.json" --save "$design" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }

run_layout() {
  local chrome=$1
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  # A copy each, so that nothing kept of the first is offered to the second.
  cp "$design" "$WORK/simulate-aerodynamics-$chrome.mitcad"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$WORK/simulate-aerodynamics-$chrome.mitcad"
  # Up to 180 s: about 35 s alone, about 40 s beside other tests, and past
  # 48 s on a machine under a full load (mitcad#6596). It ends with the driver.
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the aerodynamics driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the aerodynamics driver failed"; exit 1; }
  UI_RUNNER=""
  # A regular expression (a decimal point or comma), which ui_expect_log
  # refuses; the driver has ended, so the line is there or never comes.
  if grep -qE '^TestDriver: captured flight_height_label = Height 3[.,]0 m [(]testFlightHeightNow[.]text[)]$' "$UI_LOG"; then
    echo "ok   $chrome: the test flight height label shows 3 m"
  else
    ui_fail "$chrome: the test flight height label does not show 3 m"
  fi
  ui_expect_log 'TestDriver: done' \
    "$chrome: the aircraft read, solved and shown at the sliders' flight, a flight mode, and a test flight"
  if [ "$chrome" = floating ]; then
    last=$(grep -E '^Ribbon collapsed SIMULATE_AERODYNAMICS: ' "$UI_LOG" | tail -n 1)
    [ "$last" = "Ribbon collapsed SIMULATE_AERODYNAMICS: none" ] ||
      ui_fail "$chrome: the Aircraft tab does not fit 1024 px ('${last:-no line}')"
    echo "ok   $chrome: the Aircraft tab fits 1024 px"
  fi
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: aerodynamics studies and Test Flight in both layouts"
