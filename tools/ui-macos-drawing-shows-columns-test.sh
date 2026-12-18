#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-shows-columns.mitcad-ui tools/ui-scripts/drawing-shows-columns.json
# A base view's Shows list with its Hidden and Tangent columns at the
# drawing panel's narrowest (mitcad#5377): the shared input script
# tools/ui-scripts/drawing-shows-columns.mitcad-ui of
# tools/ui-drawing-shows-columns-test.sh in the Qt frontend, in the
# Floating and the Docked layout: the panel widened for whole names, the
# boxes at the right of every row, one body's hidden lines, Use View Style
# and every box by the keys.
# Usage: tools/ui-macos-drawing-shows-columns-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drawing-shows-columns-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drawing-shows-columns.json" --save "$MITCAD_TEST_WORK/blocks.mitcad" || exit 1
for layout in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/drawing-shows-columns.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "drawing-shows-columns-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/blocks.mitcad"
  ui_expect_log ' for the Shows names [(]chosen 230[)]$' "the panel widened for the Shows names at its narrowest ($layout)"
  ui_expect_log '^Drawing view 1 Shows current cell Mounting Plate Left: Tangent$' "the keys reached a row's Tangent box ($layout)"
  ui_expect_log '^TestDriver: done' "names whole, boxes at the right, every box by the keys ($layout)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed Shows columns assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Shows list keeps whole names beside its Hidden and Tangent boxes, every box by the keys'
