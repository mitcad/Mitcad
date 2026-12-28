#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_viewports.rs core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-viewport-model-tab-5814.mitcad-ui tools/ui-scripts/drafting-viewport-model-tab-5814.json
# A model space view's drafting edited on the Model tab (mitcad#5814), and
# the Display Locked note in its panel (mitcad#5826): the shared steps of
# tools/ui-drafting-viewport-model-tab-5814-test.sh in the Qt frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-viewport-model-tab-5814-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=420
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-viewport-model-tab-5814.json" --save "$MITCAD_TEST_WORK/views.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-viewport-model-tab-5814.mitcad-ui \
  ui_run_app drafting-viewport-model-tab-5814 --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/views.mitcad"
ui_expect_log 'at 150,150, scale 1:10, frame 130,140 to 170,160' 'part of the model placed at 1:10'
ui_expect_log 'on the Model tab: a double-click inside, window 33.3' 'a double-click inside the entered view shows its zoomed window'
ui_expect_log 'model space view 1 panel note: Display Locked' 'the note shown while the frame has Display Locked'
ui_expect_log 'on the Model tab: Edit on the Model Tab, window 500,250 to 1000,500' 'Edit on the Model Tab of a view with Display Locked'
ui_expect_log 'on the Model tab: a double-click inside, window 0,0 to 50,50' 'the smaller view inside another shown'
ui_expect_log '^TestDriver: done' 'a model space view edited on the Model tab'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting: a model space view edited on the Model tab'
