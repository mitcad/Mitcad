#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/plot core/drafting/src/plot.rs core/model-api/src/drafting_plot.rs
# check-all sources: tools/ui-scripts/drafting-plot-style-editor.mitcad-ui tools/ui-scripts/drafting-page-setup.json
# The Plot Style Table editor (mitcad#5328): the shared input script
# tools/ui-scripts/drafting-plot-style-editor.mitcad-ui of
# tools/ui-drafting-plot-style-editor-test.sh in the Qt frontend: the
# sheet's Plot Style Table chosen as monochrome.ctb in its panel
# (mitcad#5225), that table opened from there and edited, saved as a file, a
# named table made with a style of its own, and the sheet's red line plotted
# red without a table, black before the edit and blue after it in the PDF
# files Export Drawing writes.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-plot-style-editor-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=200
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
rm -f "$MITCAD_TEST_WORK/red.pdf" "$MITCAD_TEST_WORK/before.pdf" "$MITCAD_TEST_WORK/after.pdf" "$MITCAD_TEST_WORK/pens.ctb"
"$cli" run "$here/ui-scripts/drafting-page-setup.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# Whether a PDF file strokes in a color (its "r g b RG" operator).
pdf_strokes() { grep -aqE "(^|[^0-9.])$2 RG" "$1"; }
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-plot-style-editor.mitcad-ui \
  ui_run_app drafting-plot-style-editor --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Plot style table shown: monochrome[.]ctb, color, 255 style' 'the editor opened on the table the sheet plots with'
ui_expect_log '^Plot style table shown: Office[.]stb, named, 1 style' 'a named table made in the editor'
ui_expect_log '^TestDriver: done' 'the plot style editor steps finished'
ui_expect_no_log 'TestDriver: FAIL' 'no failed plot style editor assertion'
pdf_strokes "$MITCAD_TEST_WORK/red.pdf" '1 0 0' || ui_fail 'the line is not red without a plot style table'
pdf_strokes "$MITCAD_TEST_WORK/before.pdf" '0 0 0' || ui_fail 'the line is not black with monochrome.ctb'
pdf_strokes "$MITCAD_TEST_WORK/before.pdf" '1 0 0' && ui_fail 'the line is still red with monochrome.ctb'
pdf_strokes "$MITCAD_TEST_WORK/after.pdf" '0 0 1' || ui_fail 'the line is not blue with the edited table'
pdf_strokes "$MITCAD_TEST_WORK/after.pdf" '1 0 0' && ui_fail 'the line plots in its own red'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting plot style editor'
