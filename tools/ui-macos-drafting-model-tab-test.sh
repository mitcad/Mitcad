#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_view.rs core/drafting/src/render.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-model-tab.mitcad-ui tools/ui-scripts/drafting-model-tab.json
# The 2D drafting Model tab and drafting view (mitcad#4737): the shared
# input script tools/ui-scripts/drafting-model-tab.mitcad-ui of
# tools/ui-drafting-model-tab-test.sh in the Qt frontend, on the same DXF
# file of 100 000 lines: the model space whole, zoom and pan frames under
# 500 ms, Zoom and Line typed in the model space, an edit's one tile.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-model-tab-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-model-tab.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# 100 000 lines, 8 long, in 250 rows 10 apart of 400 columns 10 apart.
awk 'BEGIN {
  printf "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
  h = 256
  for (r = 0; r < 250; r++) for (c = 0; c < 400; c++) {
    printf "0\nLINE\n5\n%X\n8\n0\n10\n%d\n20\n%d\n11\n%d\n21\n%d\n", h++, c * 10, r * 10, c * 10 + 8, r * 10
  }
  printf "0\nENDSEC\n0\nEOF\n"
}' > "$MITCAD_TEST_WORK/plan.dxf"
export MITCAD_DRAFTING_DXF=$MITCAD_TEST_WORK/plan.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-model-tab.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-model-tab --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing model space shown: D2$' 'the Model tab showed the model space'
ui_expect_log ', 100000 entities, pixel ' 'the model space was drawn whole'
ui_expect_log '"view":[{]"change":"window"' 'Zoom typed showed a window of the model space'
ui_expect_log '^TestDriver: drafting ink model-window[.]png: ' 'the lines were drawn where they lie'
ui_expect_log '"undo":"Line in the model space of Plan"' 'Line typed drew in the model space'
ui_expect_log '^TestDriver: done' 'the Model tab panned, zoomed, ran typed commands and repainted one tile'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Model tab assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting Model tab'
