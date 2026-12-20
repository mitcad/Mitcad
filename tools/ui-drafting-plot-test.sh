#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/printing app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/command core/model-api/src/drafting_line.rs core/model-api/src/drafting_plot.rs
# check-all sources: tools/ui-scripts/drafting-plot.mitcad-ui tools/ui-scripts/drafting-plot.json
# Plot to the system's printer (mitcad#4756) through the real UI, the
# shared input script tools/ui-scripts/drafting-plot.mitcad-ui (also run
# by tools/ui-windows-drafting-plot-test.ps1 and
# tools/ui-macos-drafting-plot-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-plot.json): Plot typed on the command
# line prints the current sheet, Print with All both sheets, each on its
# plot's paper. The print dialog is skipped and each plot written to a PDF
# file (MITCAD_TEST_PRINT_PDF, set by the script): never a printer. The
# files' pages are counted and their sizes read here.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-plot-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-plot.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-plot.json" --save "$work/drafting.mitcad" || exit 1
# Never a printer, also before the script names its files.
export MITCAD_TEST_PRINT_PDF=$work/unexpected.pdf
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-plot.mitcad-ui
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
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting plot driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting plot asked: current, sheets 1' 'Plot with Enter asked for the current sheet'
ui_expect_log 'Plotted drawing Drawing1: 1 page(s), sheet 1 (420 x 297 mm, 1:1' 'the current sheet plotted'
ui_expect_log 'Drafting plot asked: all, sheets 1, 2' 'Print with All asked for both sheets'
ui_expect_log 'sheet 2 (297 x 210 mm, fit, monochrome.ctb)' 'the second sheet plotted on its page setup'
ui_expect_log 'TestDriver: done' 'the plots finished'
[ ! -e "$work/unexpected.pdf" ] || ui_fail 'a plot went to a file the script did not name'
[ "$(head -c 5 "$work/current.pdf")" = "%PDF-" ] || ui_fail 'current.pdf is no PDF'
[ "$(pdf_pages "$work/current.pdf")" = 1 ] || ui_fail "current.pdf has $(pdf_pages "$work/current.pdf") pages, not 1"
[ "$(pdf_pages_of "$work/current.pdf" 420 297)" = 1 ] || ui_fail 'the current sheet is not on an A3 landscape page'
[ "$(pdf_pages "$work/all.pdf")" = 2 ] || ui_fail "all.pdf has $(pdf_pages "$work/all.pdf") pages, not 2"
[ "$(pdf_pages_of "$work/all.pdf" 420 297)" = 1 ] || ui_fail 'the first sheet is not on an A3 landscape page'
[ "$(pdf_pages_of "$work/all.pdf" 297 210)" = 1 ] || ui_fail 'the second sheet is not on its A4 landscape paper'
echo 'ok   the PDF files have the plotted pages at their papers'
ui_finish 'UI drafting plot'
