#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/print/RubberProperties.cpp app/print/RubberLaw.cpp app/print/MaterialProperties.cpp
# check-all sources: app/print/MaterialsDialog.cpp app/framework/NoteChart.cpp app/framework/NoteRow.cpp
# check-all sources: core/model/src/simulation core/model-leaves/src/material_rubber.rs core/model-api/src/simulation_rubber.rs core/fea/src/rubber.rs
# check-all sources: tools/ui-scripts/simulate-rubber.mitcad-ui tools/ui-scripts/simulate-rubber.json
# Rubber in the Materials window and the Results panel (mitcad#6862) in the
# Qt frontend on macOS, in the Floating layout and the Docked toolbar: the
# shared steps tools/ui-scripts/simulate-rubber.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/simulate-rubber.json):
# a rubber's law given in the Materials window by constants, a Shore A
# hardness and a tensile test's points, with the fit drawn over them; two
# nonlinear studies solved, their Results opening on the stretch and on the
# contact pressure, with the force over the movement as a chart; and the
# same in inches.
# As tools/ui-simulate-rubber-test.sh (Linux) and
# tools/ui-windows-simulate-rubber-test.ps1 (Windows).
# Usage: bash tools/ui-macos-simulate-rubber-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-simulate-rubber}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
export MITCAD_PRINT_LIBRARY_DIR=$MITCAD_TEST_WORK/print-library
UI_TIMEOUT=200
made=$MITCAD_TEST_WORK/simulate-rubber.mitcad
"$cli" run "$here/ui-scripts/simulate-rubber.json" --save "$made" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for chrome in floating docked; do
  # Each layout solves: the other's results of the same study not found.
  export MITCAD_SIMULATION_CACHE=$UI_ROOT/simulation-cache/$chrome
  design=$MITCAD_TEST_WORK/simulate-rubber-$chrome.mitcad
  cp "$made" "$design"
  MITCAD_TEST_INPUT=$here/ui-scripts/simulate-rubber.mitcad-ui \
    ui_run_app "simulate-rubber-$chrome" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$chrome" \
    --open "$design"
  ui_expect_log 'TestDriver: done' \
    "$chrome: a rubber's law given, fitted and drawn, its stretch and its force over the movement, in mm and in"
  ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' "$chrome: all assertions passed"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: rubber in Materials and Results; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: rubber in Materials and Results; evidence in $UI_OUT"
