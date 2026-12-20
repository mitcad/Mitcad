#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DraftingCanvas.cpp app/drawings/DraftingTiles.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/model-api/src/drafting_view.rs core/drafting/src/render core/drafting/src/text
# check-all sources: tools/ui-scripts/drafting-mtext-pan.mitcad-ui tools/ui-scripts/drafting-mtext-pan.json
# A long multiline text panned in the 2D drafting Model tab (mitcad#5321)
# through the real UI, the shared input script
# tools/ui-scripts/drafting-mtext-pan.mitcad-ui (also run by
# tools/ui-windows-drafting-mtext-pan-test.ps1 and
# tools/ui-macos-drafting-mtext-pan-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-mtext-pan.json) and a DXF file of one
# multiline text of 1 000 paragraphs written here (a numbered list, tabs
# to a right and a decimal stop, a stacked fraction in each): eight
# middle-button pans down it, past the window each view holds, paint each
# frame and ask each view under the limit of 500 ms, and lay the text out
# for none of them; the text is drawn where the pans brought it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-mtext-pan-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-mtext-pan.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-mtext-pan.json" --save "$work/drafting.mitcad" || exit 1
# One multiline text, 2.5 high and 80 wide, its top left corner at the
# origin: 1 000 paragraphs, each "<n>.<tab>Item <n><tab><n><tab><n>.25 1/2"
# with the list's indent at 10, a right stop at 45, a decimal stop at 60
# and the fraction stacked; the text in pieces of group 3, the last in 1.
awk 'BEGIN {
  printf "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
  printf "0\nMTEXT\n5\n100\n8\n0\n10\n0\n20\n0\n30\n0\n40\n2.5\n41\n80\n71\n1\n"
  printf "3\n%s\n", "\\pxi-10,l10,t10,r45,d60;"
  for (n = 1; n < 1000; n++) {
    printf "3\n%d.^IItem %d^I%d^I%d.25 %s\n", n, n, n, n, "\\S1/2;\\P"
  }
  printf "1\n%d.^IItem %d^I%d^I%d.25 %s\n", 1000, 1000, 1000, 1000, "\\S1/2;"
  printf "0\nENDSEC\n0\nEOF\n"
}' > "$work/notes.dxf"
export MITCAD_DRAFTING_DXF=$work/notes.dxf
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-mtext-pan.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting multiline text pan driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing model space shown: D2' 'the Model tab showed the model space'
ui_expect_log ', 1 entities, pixel ' 'the text was drawn whole'
ui_expect_log 'TestDriver: drafting ink notes-top.png: ' 'the text'"'"'s first lines were drawn'
ui_expect_log 'Drafting view time: ' 'each view logged its time and the texts it laid out'
ui_expect_log 'TestDriver: drafting ink pan-8.png: ' 'the text was drawn where the pans brought it'
ui_expect_log 'TestDriver: done' 'the text panned within the limit and was not laid out again'
ui_finish 'UI drafting multiline text pan'
