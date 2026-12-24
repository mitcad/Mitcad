#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/Ribbon.cpp app/resources/layout/default.json
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs core/model/src/document/simulation_printed.rs
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_printed.rs core/fea core/tetmesh tools/cli
# check-all sources: tools/ui-scripts/simulate-print-strength.mitcad-ui tools/ui-scripts/simulate-print-strength.json
# The Simulate workspace's print strength studies (mitcad#5986, app/COMMANDS.md
# "The Simulate workspace: Print Strength"), the input script
# tools/ui-scripts/simulate-print-strength.mitcad-ui in the Floating and the
# Docked layout in a 1024 x 768 window, on a block with its own print
# settings and a printing material with its values across the layers
# (tools/ui-scripts/simulate-print-strength.json): the Print Strength tab
# (in the Floating layout it fits 1024 px with its labels, no group
# collapsed or in the », mitcad#6479); New Study; Study Material, Fixed and
# Pressure; Print Settings with every value from the body's print settings
# and a layer height of the study's own, marked as its own; Use in Print
# Settings; Check ready; Solve; Results with the print, material and layer
# adhesion safety factors.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-print-strength-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-simulate-print-strength.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-print-strength.mitcad-ui
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-print-strength-$1.mitcad"
  echo "--- $chrome"
  export MITCAD_TEST_LAYOUT=$chrome
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  "$CLI" run "$here/ui-scripts/simulate-print-strength.json" --save "$design" > "$WORK/cli-$chrome.log" 2>&1 ||
    { cat "$WORK/cli-$chrome.log"; ui_fail "mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 2000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the print strength driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the print strength driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: a print strength study, its print settings and their sources, Use in Print Settings, check, solve and the safety factors"
  grep -qE '^Simulation print settings used: PrintStrength1: layer_height into F1[.]b0$' "$UI_LOG" ||
    ui_fail "$chrome: the study's own layer height was not written into the body's print settings"
  echo "ok   $chrome: Use in Print Settings wrote the study's own value"
  grep -qE '^Simulation results overlay: PrintStrength1 .*layer_safety, ' "$UI_LOG" ||
    ui_fail "$chrome: the layer adhesion safety factor was not shown"
  echo "ok   $chrome: the printed safety factors shown"
  if [ "$chrome" = floating ]; then
    last=$(grep '^Ribbon collapsed SIMULATE_PRINT_STRENGTH: ' "$UI_LOG" | tail -n 1)
    [ "$last" = "Ribbon collapsed SIMULATE_PRINT_STRENGTH: none" ] ||
      ui_fail "$chrome: the Print Strength tab does not fit 1024 px with its labels ('${last:-no line}')"
    # No line: no group was ever in the ».
    last=$(grep '^Ribbon more SIMULATE_PRINT_STRENGTH: ' "$UI_LOG" | tail -n 1)
    [ "${last:-Ribbon more SIMULATE_PRINT_STRENGTH: none}" = "Ribbon more SIMULATE_PRINT_STRENGTH: none" ] ||
      ui_fail "$chrome: the Print Strength tab has groups in its » at 1024 px ('$last')"
    echo "ok   $chrome: the Print Strength tab fits 1024 px with its labels"
  fi
}

run_layout floating
run_layout docked
ui_finish "UI Simulate: print strength studies in both layouts"
