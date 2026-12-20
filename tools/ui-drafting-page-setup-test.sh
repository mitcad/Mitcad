#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/plot core/drafting/src/plot.rs core/model-api/src/drafting_plot.rs
# check-all sources: tools/ui-scripts/drafting-page-setup.mitcad-ui tools/ui-scripts/drafting-page-setup.json
# Page setup in the sheet's panel (mitcad#5225) through the real UI, the
# shared input script tools/ui-scripts/drafting-page-setup.mitcad-ui (also
# run by tools/ui-windows-drafting-page-setup-test.ps1 and
# tools/ui-macos-drafting-page-setup-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-page-setup.json): a sheet's
# Plot Style Table chosen as monochrome.ctb in its panel, and the red line
# the sheet holds plotted red before it and black after it in the PDF
# files Export Drawing writes; their stroke colors are read here.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-page-setup-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-page-setup.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-page-setup.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-page-setup.mitcad-ui
# Whether a PDF file strokes in a color (its "r g b RG" operator).
pdf_strokes() { grep -aqE "(^|[^0-9.])$2 RG" "$1"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting page setup driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing plot settings: sheet 1, table none' 'the sheet panel showed the sheet without a plot style table'
ui_expect_log 'Drawing plot settings: sheet 1, table monochrome.ctb' 'monochrome.ctb chosen in the sheet panel'
ui_expect_log 'TestDriver: done' 'the page setup steps finished'
[ "$(head -c 5 "$work/before.pdf")" = "%PDF-" ] || ui_fail 'before.pdf is no PDF'
[ "$(head -c 5 "$work/after.pdf")" = "%PDF-" ] || ui_fail 'after.pdf is no PDF'
pdf_strokes "$work/before.pdf" '1 0 0' || ui_fail 'the line is not red without a plot style table'
pdf_strokes "$work/after.pdf" '0 0 0' || ui_fail 'the line is not black with monochrome.ctb'
pdf_strokes "$work/after.pdf" '1 0 0' && ui_fail 'the line is still red with monochrome.ctb'
echo 'ok   the PDF files have the line red before and black after'
ui_finish 'UI drafting page setup'
