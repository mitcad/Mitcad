#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/print/RubberProperties.cpp app/print/RubberLaw.cpp app/print/MaterialProperties.cpp
# check-all sources: app/print/MaterialsDialog.cpp app/framework/NoteChart.cpp app/framework/NoteRow.cpp
# check-all sources: app/framework/NoteTable.cpp app/browser/DecimalAlignDelegate.cpp
# check-all sources: core/model/src/simulation core/model-leaves/src/material_rubber.rs core/model-api/src/simulation_rubber.rs core/fea/src/rubber.rs
# check-all sources: tools/ui-scripts/simulate-rubber.mitcad-ui tools/ui-scripts/simulate-rubber.json
# Rubber in the Materials window and the Results panel (mitcad#6862,
# app/command-notes/rubber.md),
# the input script tools/ui-scripts/simulate-rubber.mitcad-ui in the Floating
# and the Docked layout on tools/ui-scripts/simulate-rubber.json:
# a rubber's law given in the Materials window by constants, a Shore A
# hardness and a tensile test's points, with the fit drawn over them; two
# nonlinear studies solved, their Results opening on the stretch and on the
# contact pressure, with the force over the movement as a chart and as a table
# on its decimal axes; and the same in inches. The accessible names of the
# rubber's controls are their visible labels (mitcad#6998).
# One start of the application a layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-rubber-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-rubber
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-rubber.mitcad-ui
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library
"$CLI" run "$here/ui-scripts/simulate-rubber.json" --save "$WORK/simulate-rubber.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-rubber-$1.mitcad"
  echo "--- $chrome"
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$WORK/simulation-cache-$chrome
  cp "$WORK/simulate-rubber.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$chrome" --open "$design"
  for _ in $(seq 1 500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the rubber driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the rubber driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: a rubber's law given, fitted and drawn, its stretch and its force over the movement, in mm and in"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: rubber in Materials and Results in both layouts"
