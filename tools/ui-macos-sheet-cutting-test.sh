#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/LengthField.cpp app/framework/SheetStockFields.cpp app/drawings/NestFlatPatternsDialog.cpp app/drawings/CutSheetCutting.cpp app/drawings/DrawingWorkspace.cpp app/cam/NestPartsDialog.cpp app/cam/MainWindowCamNest.cpp core/model-api/src/cut_sheets/kerf.rs core/model-api/src/cut_sheets/packing.rs core/model-api/src/cut_sheets/nest.rs core/model-drawing/src/nesting.rs app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sheet-cutting.mitcad-ui tools/ui-scripts/sheet-cutting.json
# The windows of sheet cutting (mitcad#7222): the shared input script
# tools/ui-scripts/sheet-cutting.mitcad-ui of tools/ui-sheet-cutting-test.sh
# in the Qt frontend, in the Floating and then the Docked layout: Nest Flat
# Patterns, the cut sheet's panel and Nest Parts, in millimetres and inches.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sheet-cutting-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
for chrome in floating docked; do
  design=$MITCAD_TEST_WORK/sheet-cutting-$chrome.mitcad
  "$cli" run "$here/ui-scripts/sheet-cutting.json" --save "$design" || exit 1
  MITCAD_TEST_INPUT=$here/ui-scripts/sheet-cutting.mitcad-ui \
    ui_run_app "sheet-cutting-$chrome" --ui=qt --no-recovery --no-mcp "--chrome=$chrome" --open "$design"
  ui_expect_log '^TestDriver: done' "every step of the script ($chrome)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed step ($chrome)"
  [ "$UI_FAILURES" = 0 ] || exit 1
done
echo 'PASS: Qt sheet cutting (mitcad#7222)'
