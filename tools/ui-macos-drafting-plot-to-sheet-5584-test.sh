#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp app/icons tools/cli
# check-all sources: core/model-api/src/drafting_viewports.rs core/model-api/src/drafting_dxf.rs core/drafting/src/dxf/viewports.rs
# check-all sources: tools/ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui tools/ui-scripts/drafting-plot-to-sheet-5584.json
# The model space on a sheet (mitcad#5584): the shared input script
# tools/ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui on the design
# that mitcad-cli makes (tools/ui-scripts/drafting-plot-to-sheet-5584.json:
# one A3 sheet, an empty model space): a 200 x 100 rectangle drawn on the
# Model tab, Plot to Sheet cancelled, then its area placed at 1:10 (a
# 20 x 10 frame where it was placed), Model Space View fitting the model
# into a frame drawn by two corners, and its panel's Scale set to 1:5.
# The shared steps of tools/ui-drafting-plot-to-sheet-5584-test.sh in the Qt
# frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-plot-to-sheet-5584-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=420
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-plot-to-sheet-5584.json" --save "$MITCAD_TEST_WORK/plot.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-plot-to-sheet-5584 --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/plot.mitcad"
ui_expect_log 'Drawing plot to sheet cancelled' 'Plot to Sheet cancelled with Esc'
ui_expect_log 'at 150,150, scale 1:10, frame 140,145 to 160,155' 'the area placed at 1:10'
ui_expect_log 'at 300,125, scale 1:2, frame 250,100 to 350,150' 'Model Space View fitted into its frame'
ui_expect_log 'edited: scale 1:5, window 0,0 to 200,100' 'the Scale of its panel set'
ui_expect_log 'Drawing plot to sheet: no area picked, the extents 0,0 to 200,100 taken on sheet 1' 'the whole drawing taken when no area was picked'
ui_expect_log ', scale 1:20, frame ' 'the whole drawing placed by a click at 1:20'
ui_expect_log 'at 305,205, scale 1:1, frame 205,155 to 405,255' 'Model Space View at 1:1 holds the whole drawing'
ui_expect_log '^TestDriver: done' 'the model space put on a sheet and its view edited'
ui_expect_no_log 'TestDriver: FAIL' 'no failed plot to sheet assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting: the model space on a sheet'
