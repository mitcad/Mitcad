#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/plot core/drafting/src/plot.rs core/model-api/src/drafting_plot.rs
# check-all sources: tools/ui-scripts/drafting-page-setup.mitcad-ui tools/ui-scripts/drafting-page-setup.json
# Page setup in the sheet's panel (mitcad#5225): the shared input script
# tools/ui-scripts/drafting-page-setup.mitcad-ui of
# tools/ui-drafting-page-setup-test.sh in the Qt frontend: a sheet's Plot
# Style Table chosen as monochrome.ctb in its panel, and the sheet's red
# line plotted red before it and black after it in the PDF files Export
# Drawing writes.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-page-setup-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=200
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
rm -f "$MITCAD_TEST_WORK/before.pdf" "$MITCAD_TEST_WORK/after.pdf"
"$cli" run "$here/ui-scripts/drafting-page-setup.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# Whether a PDF file strokes in a color (its "r g b RG" operator).
pdf_strokes() { grep -aqE "(^|[^0-9.])$2 RG" "$1"; }
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-page-setup.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-page-setup --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing plot settings: sheet 1, table none' 'the sheet panel showed the sheet without a plot style table'
ui_expect_log '^Drawing plot settings: sheet 1, table monochrome[.]ctb' 'monochrome.ctb chosen in the sheet panel'
ui_expect_log '^TestDriver: done' 'the page setup steps finished'
ui_expect_no_log 'TestDriver: FAIL' 'no failed page setup assertion'
pdf_strokes "$MITCAD_TEST_WORK/before.pdf" '1 0 0' || ui_fail 'the line is not red without a plot style table'
pdf_strokes "$MITCAD_TEST_WORK/after.pdf" '0 0 0' || ui_fail 'the line is not black with monochrome.ctb'
pdf_strokes "$MITCAD_TEST_WORK/after.pdf" '1 0 0' && ui_fail 'the line is still red with monochrome.ctb'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting page setup'
