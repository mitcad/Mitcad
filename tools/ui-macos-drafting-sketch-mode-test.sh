#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/resources/layout/default.json app/icons tools/cli
# check-all sources: core/drafting/src/command core/drafting/src/constraint core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-sketch-mode.mitcad-ui tools/ui-scripts/drafting-sketch-mode.json
# Sketch Mode on the Model tab (mitcad#5926, mitcad#6203), the shared
# steps tools/ui-scripts/drafting-sketch-mode.mitcad-ui of
# tools/ui-drafting-sketch-mode-test.sh in the Floating and the Docked
# layout: the Sketch Mode tab and its icons, a line drawn, made horizontal
# and dimensioned, its value edited on the Drafting tab.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-sketch-mode-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
for layout in floating docked; do
  export MITCAD_TEST_WORK=$UI_OUT/files-$layout
  mkdir -p "$MITCAD_TEST_WORK"
  "$cli" run "$here/ui-scripts/drafting-sketch-mode.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
  MITCAD_TEST_INPUT=$here/ui-scripts/drafting-sketch-mode.mitcad-ui \
    ui_run_app "drafting-sketch-mode-$layout" --ui=qt --chrome="$layout" --no-recovery --no-mcp \
    --open "$MITCAD_TEST_WORK/drafting.mitcad"
  ui_expect_log 'Ribbon groups of SKETCH MODE: CREATE, MODIFY, CONSTRAINTS, FINISH SKETCH' "$layout: the Sketch Mode tab shows its groups"
  ui_expect_log 'Drafting command from the toolbar: sketch_dimension' "$layout: the Dimension button started the command"
  ui_expect_log 'Drafting Sketch Mode: off' "$layout: Finish Sketch and the tab of the sheet ended Sketch Mode"
  ui_expect_log 'TestDriver: done' "$layout: the line was drawn, constrained, dimensioned and edited"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed assertion"
  [ "$UI_FAILURES" = 0 ] || exit 1
done
echo 'PASS: Qt drafting Sketch Mode'
