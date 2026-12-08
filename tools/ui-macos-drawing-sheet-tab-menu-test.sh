#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/OcctViewer.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-sheet-tab-menu.mitcad-ui tools/ui-scripts/drawing-sheet-tab-menu.json
# Right clicks on the drawing bar's sheet tabs (mitcad#3644): the shared
# input script tools/ui-scripts/drawing-sheet-tab-menu.mitcad-ui of
# tools/ui-drawing-sheet-tab-menu-test.sh in the Qt frontend, in the
# Floating and the Docked layout: the tab's menu alone, never the 3D view's
# menu behind the drawing; the tabs' scroll button and the drawing's name
# open none.
# Usage: tools/ui-macos-drawing-sheet-tab-menu-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drawing-sheet-tab-menu-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drawing-sheet-tab-menu.json" --save "$MITCAD_TEST_WORK/tabs.mitcad" || exit 1
for layout in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/drawing-sheet-tab-menu.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "drawing-sheet-tab-menu-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout" \
    --open "$MITCAD_TEST_WORK/tabs.mitcad"
  ui_expect_log '^Drawing sheet menu: sheet 1: Rename' "the shown sheet's tab opened its menu ($layout)"
  ui_expect_log '^Drawing sheet menu: sheet 2: Rename' "another sheet's tab opened its menu ($layout)"
  ui_expect_log '^TestDriver: done' "no 3D view menu on the sheet tabs ($layout)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed sheet tab menu assertion ($layout)"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drawing sheet tabs open their own menu alone'
