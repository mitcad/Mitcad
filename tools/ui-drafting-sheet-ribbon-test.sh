#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/framework/CommandLayout.cpp
# check-all sources: app/framework/RibbonFit.cpp app/framework/RibbonLabels.cpp app/framework/TestDriver.cpp
# check-all sources: app/framework/TestDriverSketch.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/drafting/src/command core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/drafting-sheet-ribbon.mitcad-ui tools/ui-scripts/drafting-sheet-ribbon.json
# check-all sources: tools/ui-scripts/drafting-sheet-ribbon-docked.mitcad-ui
# The Drafting tab beside the Drawing tab on a sheet (mitcad#6208) through
# the real UI, the shared input scripts (also run by
# tools/ui-windows-drafting-sheet-ribbon-test.ps1 and
# tools/ui-macos-drafting-sheet-ribbon-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-sheet-ribbon.json):
# tools/ui-scripts/drafting-sheet-ribbon.mitcad-ui in the Floating layout
# (both tabs, the 2D tools on the paper, Dimension at true size, the tab
# kept from sheet to sheet and after a drawing sketch, the Model tab's
# Drafting alone) and drafting-sheet-ribbon-docked.mitcad-ui in the Docked
# one. Both fit the tab into a 1024 px wide window with its labels and save
# pictures of both tabs, light and dark, into the test's folder
# (MITCAD_UI_LOG_DIR when check-all gives one). Two starts: the layout is
# chosen at the start.
# Dark and Light are chosen in Preferences, MitCad's own dark palette where
# the platform theme has none: not Qt's GTK theme, whose wider font would
# measure the fit in another font than ui-drawing-ribbon-fit-test.sh does.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-sheet-ribbon-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-sheet-ribbon.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
unset QT_QPA_PLATFORMTHEME GTK_THEME MITCAD_TEST_COLOR_SCHEME
"$cli" run "$here/ui-scripts/drafting-sheet-ribbon.json" --save "$work/drafting.mitcad" || exit 1
pictures=${MITCAD_UI_LOG_DIR:-$root/build}/ui-drafting-sheet-ribbon-pictures
mkdir -p "$pictures"
export MITCAD_TEST_WORK=$work MITCAD_TEST_PICTURES=$pictures
ui_start_display
# As on Windows, where the Model tab's Draw folds with the labels in a
# 1024 px desktop, and Sketch Mode's button with it; the steps choose the
# labels for the pictures.
ui_icons_only

# run_layout <floating|docked> <script>: the shared script in that layout.
run_layout() {
  local picture
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/drafting.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "drafting sheet ribbon driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Ribbon tabs: DRAWING, DRAFTING (shown DRAWING)' "$1: a sheet shows both tabs, Drawing first"
  ui_expect_log 'TestDriver: done' "$1: the Drafting tab on a sheet"
  for picture in dark-drawing dark-drafting light-drawing light-drafting; do
    [ -s "$pictures/drafting-sheet-ribbon-$1-$picture.png" ] || ui_fail "no picture drafting-sheet-ribbon-$1-$picture.png"
  done
}

run_layout floating drafting-sheet-ribbon
ui_expect_log 'Drafting command from the toolbar: trim' "Trim's button started the command"
ui_expect_log 'Drafting pick on a line of the model in view 1' "a view's line said to come from the model"
if ui_layout_part docked; then
  run_layout docked drafting-sheet-ribbon-docked
fi
ui_finish "UI Drafting tab on a drawing's sheet"
