#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DraftingCanvas.cpp app/drawings/DraftingTiles.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/model-api/src/drafting_view.rs core/drafting/src/render core/drafting/src/text
# check-all sources: tools/ui-scripts/drafting-mtext-pan.mitcad-ui tools/ui-scripts/drafting-mtext-pan.json
# A long multiline text panned in the 2D drafting Model tab (mitcad#5321):
# the shared input script tools/ui-scripts/drafting-mtext-pan.mitcad-ui of
# tools/ui-drafting-mtext-pan-test.sh in the Qt frontend, on the same DXF
# file of one multiline text of 1 000 paragraphs: pans down it with each
# frame and view under 500 ms and the text laid out for none of them.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-mtext-pan-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-mtext-pan.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# One multiline text of 1 000 paragraphs, as tools/ui-drafting-mtext-pan-test.sh writes it.
awk 'BEGIN {
  printf "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
  printf "0\nMTEXT\n5\n100\n8\n0\n10\n0\n20\n0\n30\n0\n40\n2.5\n41\n80\n71\n1\n"
  printf "3\n%s\n", "\\pxi-10,l10,t10,r45,d60;"
  for (n = 1; n < 1000; n++) {
    printf "3\n%d.^IItem %d^I%d^I%d.25 %s\n", n, n, n, n, "\\S1/2;\\P"
  }
  printf "1\n%d.^IItem %d^I%d^I%d.25 %s\n", 1000, 1000, 1000, 1000, "\\S1/2;"
  printf "0\nENDSEC\n0\nEOF\n"
}' > "$MITCAD_TEST_WORK/notes.dxf"
export MITCAD_DRAFTING_DXF=$MITCAD_TEST_WORK/notes.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-mtext-pan.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-mtext-pan --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing model space shown: D2$' 'the Model tab showed the model space'
ui_expect_log ', 1 entities, pixel ' 'the text was drawn whole'
ui_expect_log '^TestDriver: drafting ink notes-top[.]png: ' 'the text'"'"'s first lines were drawn'
ui_expect_log '^Drafting view time: ' 'each view logged its time and the texts it laid out'
ui_expect_log '^TestDriver: drafting ink pan-8[.]png: ' 'the text was drawn where the pans brought it'
ui_expect_log '^TestDriver: done' 'the text panned within the limit and was not laid out again'
ui_expect_no_log 'TestDriver: FAIL' 'no failed pan assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting multiline text pan'
