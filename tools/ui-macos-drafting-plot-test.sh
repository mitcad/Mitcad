#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/printing app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/command core/model-api/src/drafting_line.rs core/model-api/src/drafting_plot.rs
# check-all sources: tools/ui-scripts/drafting-plot.mitcad-ui tools/ui-scripts/drafting-plot.json
# Plot to the system's printer (mitcad#4756): the shared input script
# tools/ui-scripts/drafting-plot.mitcad-ui of tools/ui-drafting-plot-test.sh
# in the Qt frontend: Plot typed on the command line prints the current
# sheet, Print with All both sheets, each on its plot's paper, into PDF
# files (MITCAD_TEST_PRINT_PDF, set by the script): never a printer.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-plot-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=200
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
rm -f "$MITCAD_TEST_WORK/current.pdf" "$MITCAD_TEST_WORK/all.pdf" "$MITCAD_TEST_WORK/unexpected.pdf"
"$cli" run "$here/ui-scripts/drafting-plot.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# Never a printer, also before the script names its files.
export MITCAD_TEST_PRINT_PDF=$MITCAD_TEST_WORK/unexpected.pdf
# A PDF file's pages, and its pages of a size in millimeters (within a
# point; their media boxes as Qt writes them).
pdf_pages() { grep -aoE '/Type */Page([^s]|$)' "$1" | wc -l | tr -d ' '; }
pdf_pages_of() {
  grep -aoE '/MediaBox *\[ *0 +0 +[0-9.]+ +[0-9.]+ *\]' "$1" |
    sed -E 's/.*\[ *0 +0 +([0-9.]+) +([0-9.]+) *\]/\1 \2/' |
    awk -v w="$2" -v h="$3" '{ k = 72 / 25.4
      if ($1 > w * k - 1 && $1 < w * k + 1 && $2 > h * k - 1 && $2 < h * k + 1) n++ }
      END { print n + 0 }'
}
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-plot.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-plot --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting plot asked: current, sheets 1$' 'Plot with Enter asked for the current sheet'
ui_expect_log '^Plotted drawing Drawing1: 1 page[(]s[)], sheet 1 [(]420 x 297 mm, 1:1' 'the current sheet plotted'
ui_expect_log '^Drafting plot asked: all, sheets 1, 2$' 'Print with All asked for both sheets'
ui_expect_log 'sheet 2 [(]297 x 210 mm, fit, monochrome[.]ctb[)]' 'the second sheet plotted on its page setup'
ui_expect_log '^TestDriver: done' 'the plots finished'
ui_expect_no_log 'TestDriver: FAIL' 'no failed plot assertion'
[ ! -e "$MITCAD_TEST_WORK/unexpected.pdf" ] || ui_fail 'a plot went to a file the script did not name'
[ "$(pdf_pages "$MITCAD_TEST_WORK/current.pdf")" = 1 ] || ui_fail 'current.pdf has not 1 page'
[ "$(pdf_pages_of "$MITCAD_TEST_WORK/current.pdf" 420 297)" = 1 ] || ui_fail 'the current sheet is not on an A3 landscape page'
[ "$(pdf_pages "$MITCAD_TEST_WORK/all.pdf")" = 2 ] || ui_fail 'all.pdf has not 2 pages'
[ "$(pdf_pages_of "$MITCAD_TEST_WORK/all.pdf" 420 297)" = 1 ] || ui_fail 'the first sheet is not on an A3 landscape page'
[ "$(pdf_pages_of "$MITCAD_TEST_WORK/all.pdf" 297 210)" = 1 ] || ui_fail 'the second sheet is not on its A4 landscape paper'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting plot'
