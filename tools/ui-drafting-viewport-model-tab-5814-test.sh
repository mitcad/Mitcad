#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_viewports.rs core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-viewport-model-tab-5814.mitcad-ui tools/ui-scripts/drafting-viewport-model-tab-5814.json
# A model space view's drafting edited on the Model tab (mitcad#5814): the
# shared input script tools/ui-scripts/drafting-viewport-model-tab-5814.mitcad-ui
# on the design that mitcad-cli makes
# (tools/ui-scripts/drafting-viewport-model-tab-5814.json: an A3 sheet, a
# 1000 x 500 rectangle in the model space and two views at 1:10): part of
# the model placed by Plot to Sheet at 1:10, entered by a double-click,
# zoomed once and double-clicked again (the zoom sent, then the Model tab
# showing its window), a line drawn there and shown by the view, Edit on
# the Model Tab of a view with Display Locked, its panel's Display Locked
# note shown and gone again (mitcad#5826), the smaller view's window of one
# inside another, and a double-click while a drafting command runs.
# Also run by tools/ui-windows-drafting-viewport-model-tab-5814-test.ps1 and
# tools/ui-macos-drafting-viewport-model-tab-5814-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-viewport-model-tab-5814-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-viewport-model-tab-5814.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-viewport-model-tab-5814.json" --save "$work/views.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-viewport-model-tab-5814.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/views.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'viewport model tab driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'at 150,150, scale 1:10, frame 130,140 to 170,160' 'part of the model placed at 1:10'
ui_expect_log 'on the Model tab: a double-click inside, window 33.3' 'a double-click inside the entered view shows its zoomed window'
ui_expect_log 'model space view 1 panel note: Display Locked' 'the note shown while the frame has Display Locked'
ui_expect_log 'on the Model tab: Edit on the Model Tab, window 500,250 to 1000,500' 'Edit on the Model Tab of a view with Display Locked'
ui_expect_log 'on the Model tab: a double-click inside, window 0,0 to 50,50' 'the smaller view inside another shown'
ui_expect_log 'TestDriver: done' 'a model space view edited on the Model tab'
ui_finish 'UI drafting: a model space view edited on the Model tab'
