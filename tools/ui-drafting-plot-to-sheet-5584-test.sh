#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp app/icons tools/cli
# check-all sources: core/model-api/src/drafting_viewports.rs core/model-api/src/drafting_dxf.rs core/drafting/src/dxf/viewports.rs
# check-all sources: core/model-api/src/drawings.rs core/model/src/drawing/view_numbers.rs
# check-all sources: tools/ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui tools/ui-scripts/drafting-plot-to-sheet-5584.json
# The model space on a sheet (mitcad#5584): the shared input script
# tools/ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui on the design
# that mitcad-cli makes (tools/ui-scripts/drafting-plot-to-sheet-5584.json:
# one A3 sheet with a base view, an empty model space): a 200 x 100 rectangle drawn on the
# Model tab, Plot to Sheet cancelled, then its area placed at 1:10 (a
# 20 x 10 frame where it was placed), Model Space View fitting the model
# into a frame drawn by two corners, and its panel's Scale set to 1:5.
# Also run by tools/ui-windows-drafting-plot-to-sheet-5584-test.ps1 and
# tools/ui-macos-drafting-plot-to-sheet-5584-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-plot-to-sheet-5584-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-plot-to-sheet-5584.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-plot-to-sheet-5584.json" --save "$work/plot.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/plot.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'plot to sheet driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing plot to sheet cancelled' 'Plot to Sheet cancelled with Esc'
ui_expect_log 'at 150,150, scale 1:10, frame 140,145 to 160,155' 'the area placed at 1:10'
ui_expect_log 'at 300,125, scale 1:2, frame 250,100 to 350,150' 'Model Space View fitted into its frame'
ui_expect_log 'edited: scale 1:5, window 0,0 to 200,100' 'the Scale of its panel set'
ui_expect_log 'Drawing plot to sheet: no area picked, the extents 0,0 to 200,100 taken on sheet 1' 'the whole drawing taken when no area was picked'
ui_expect_log ', scale 1:20, frame ' 'the whole drawing placed by a click at 1:20'
ui_expect_log 'at 305,205, scale 1:1, frame 205,155 to 405,255' 'Model Space View at 1:1 holds the whole drawing'
ui_expect_log 'TestDriver: done' 'the model space put on a sheet and its view edited'
ui_finish 'UI drafting: the model space on a sheet'
