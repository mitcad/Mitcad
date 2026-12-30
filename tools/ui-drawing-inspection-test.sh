#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations/inspection.rs core/model/src/drawing/inspection_def.rs
# check-all sources: core/model-drawing/src/inspection.rs core/model-drawing/src/pdf_form.rs
# check-all sources: tools/ui-scripts/drawing-inspection.mitcad-ui tools/ui-scripts/drawing-inspection.json
# Inspection balloons, the inspection table, a fiducial and the PDF's
# fields (mitcad#6963, cloud report #2494) through the real UI, the input
# script tools/ui-scripts/drawing-inspection.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-inspection.json: two sheets,
# three dimensions and a text): the items numbered on both sheets, listed,
# one marked by a fiducial and one named in the table, a dimension deleted
# and the items renumbered, each one undo step; a click beside every
# annotation and one on the model's annotation that a view shows are hints,
# no errors (mitcad#7123); then the exported PDF has
# the table's blank cells and its sign-off row as fields, and with Fillable
# Inspection Fields off none.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-inspection-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-inspection.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-inspection.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-inspection.json" --save "$work/block.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'inspection driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'the script ran to its end'

# How often a text is in a file.
count() { LC_ALL=C grep -aoF -- "$1" "$2" | wc -l; }
fields=$work/fields.pdf
plain=$work/plain.pdf
[ -s "$fields" ] && [ -s "$plain" ] || { ui_fail 'a PDF was not written'; exit 1; }
# Three items with three cells each to fill in, the sign-off row's five
# texts and its signature.
[ "$(count '/AcroForm' "$fields")" = 1 ] || { ui_fail 'the PDF has no form'; exit 1; }
[ "$(count '/FT /Tx' "$fields")" = 14 ] \
  || { ui_fail "the PDF has $(count '/FT /Tx' "$fields") text fields, not 14"; exit 1; }
[ "$(count '/FT /Sig' "$fields")" = 1 ] || { ui_fail 'the PDF has no signature field'; exit 1; }
for what in /AcroForm /Widget; do
  [ "$(count "$what" "$plain")" = 0 ] || { ui_fail "the plain PDF has $what"; exit 1; }
done
echo 'ok   the PDF has 14 text fields and a signature field, the plain one none'
ui_finish 'UI drawing inspection balloons, table, fiducial and PDF fields'
