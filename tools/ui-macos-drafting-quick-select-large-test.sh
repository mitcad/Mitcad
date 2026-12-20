#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/drafting/src/quick_select.rs core/drafting/src/quick_select core/drafting/src/command/select_cmds.rs core/drafting/src/select.rs
# check-all sources: tools/ui-scripts/drafting-quick-select-large.mitcad-ui tools/ui-scripts/drafting-quick-select-large.json
# 2D drafting Quick Select and Select Similar on a large model space
# (mitcad#5315): the shared input script
# tools/ui-scripts/drafting-quick-select-large.mitcad-ui of
# tools/ui-drafting-quick-select-large-test.sh in the Qt frontend, on the
# same DXF file of 100 000 lines on five layers: Quick Select of the lines
# on one layer and Select Similar from one line each select 20 000 lines,
# the command line's answer and the selection's highlight each under the
# test's frame limit of 500 ms.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-quick-select-large-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-quick-select-large.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# 100 000 lines, 8 long, in 250 rows 10 apart of 400 columns 10 apart;
# row r on the layer Grid<r mod 5 + 1>.
awk 'BEGIN {
  printf "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
  h = 256
  for (r = 0; r < 250; r++) for (c = 0; c < 400; c++) {
    printf "0\nLINE\n5\n%X\n8\nGrid%d\n10\n%d\n20\n%d\n11\n%d\n21\n%d\n", h++, r % 5 + 1, c * 10, r * 10, c * 10 + 8, r * 10
  }
  printf "0\nENDSEC\n0\nEOF\n"
}' > "$MITCAD_TEST_WORK/plan.dxf"
export MITCAD_DRAFTING_DXF=$MITCAD_TEST_WORK/plan.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-quick-select-large.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-quick-select-large --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing model space shown: D2$' 'the Model tab showed the model space'
ui_expect_log ', 100000 entities, pixel ' 'the model space of 100 000 lines was drawn'
ui_expect_log 'Quick Select found 20000 entities' 'the lines on one layer selected'
ui_expect_log 'Select Similar found 20000 entities' 'the lines like one line selected'
ui_expect_log '^Drafting selection asked in [0-9]+ ms, 20000 selected$' 'the selection was shown'
ui_expect_log '^TestDriver: done' 'each answer and highlight within the frame limit'
ui_expect_no_log 'TestDriver: FAIL' 'no failed large Quick Select assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting Quick Select and Select Similar on 100 000 lines'
