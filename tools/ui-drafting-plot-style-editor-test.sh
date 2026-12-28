#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/plot core/drafting/src/plot.rs core/model-api/src/drafting_plot.rs
# check-all sources: tools/ui-scripts/drafting-plot-style-editor.mitcad-ui tools/ui-scripts/drafting-page-setup.json
# The Plot Style Table editor (mitcad#5328) through the real UI, the shared
# input script tools/ui-scripts/drafting-plot-style-editor.mitcad-ui (also
# run by tools/ui-windows-drafting-plot-style-editor-test.ps1 and
# tools/ui-macos-drafting-plot-style-editor-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-page-setup.json): the sheet's
# Plot Style Table chosen as monochrome.ctb in its panel (mitcad#5225), that
# table opened from there and edited, saved as a file, a named table made
# with a style of its own, and the red line the sheet holds plotted red
# without a table, black before the edit and blue after it in the PDF files
# Export Drawing writes; their stroke colors are read here.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-plot-style-editor-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-plot-style-editor.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-page-setup.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-plot-style-editor.mitcad-ui
# Whether a PDF file strokes in a color (its "r g b RG" operator).
pdf_strokes() { grep -aqE "(^|[^0-9.])$2 RG" "$1"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting plot style editor driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Plot style table shown: monochrome.ctb, color, 255 style(s)' 'the editor opened on the table the sheet plots with'
ui_expect_log 'Plot style table shown: Office.stb, named, 1 style(s)' 'a named table made in the editor'
ui_expect_log 'TestDriver: done' 'the plot style editor steps finished'
[ "$(head -c 5 "$work/red.pdf")" = "%PDF-" ] || ui_fail 'red.pdf is no PDF'
[ "$(head -c 5 "$work/before.pdf")" = "%PDF-" ] || ui_fail 'before.pdf is no PDF'
[ "$(head -c 5 "$work/after.pdf")" = "%PDF-" ] || ui_fail 'after.pdf is no PDF'
pdf_strokes "$work/red.pdf" '1 0 0' || ui_fail 'the line is not red without a plot style table'
pdf_strokes "$work/before.pdf" '0 0 0' || ui_fail 'the line is not black with monochrome.ctb'
pdf_strokes "$work/before.pdf" '1 0 0' && ui_fail 'the line is still red with monochrome.ctb'
pdf_strokes "$work/after.pdf" '0 0 1' || ui_fail 'the line is not blue with the edited table'
pdf_strokes "$work/after.pdf" '1 0 0' && ui_fail 'the line plots in its own red'
echo 'ok   the PDF files have the line red without a table, black before the edit and blue after'
ui_finish 'UI drafting plot style editor'
