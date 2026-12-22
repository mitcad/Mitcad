#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/Ribbon.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp app/resources/layout/default.json tools/cli
# check-all sources: core/drafting/src/command core/model-api/src/drafting_line.rs
# check-all sources: tools/ui-scripts/drafting-ribbon.mitcad-ui tools/ui-scripts/drafting-ribbon.json
# The Model tab's ribbon of 2D drafting (mitcad#5348): the shared input
# script tools/ui-scripts/drafting-ribbon.mitcad-ui of
# tools/ui-drafting-ribbon-test.sh in the Qt frontend: the Model tab shows
# the Drafting tab with its groups, Line and Rectangle draw from their
# buttons by picks, and a sheet's tab brings the Drawing tab back.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-ribbon-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-ribbon.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-ribbon.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-ribbon --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Ribbon groups of DRAFTING: CLOSE DRAWING, DRAW, MODIFY, ANNOTATE, LAYERS, BLOCKS, OUTPUT$' "the Model tab's ribbon shows its groups"
ui_expect_log '^Drafting command from the toolbar: line$' "Line's button started the command"
ui_expect_log '^Drafting command from the toolbar: rectangle$' "Rectangle's button started the command"
ui_expect_log '^TestDriver: done' "the line and the rectangle were drawn and the sheet's ribbon came back"
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion of the Model tab ribbon'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Qt drawing Model tab's ribbon"
