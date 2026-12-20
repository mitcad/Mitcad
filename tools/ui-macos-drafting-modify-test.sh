#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/drafting/src/modify.rs core/drafting/src/transform.rs
# check-all sources: tools/ui-scripts/drafting-modify.mitcad-ui tools/ui-scripts/drafting-modify.json
# The 2D drafting modify commands (mitcad#4741): the shared input script
# tools/ui-scripts/drafting-modify.mitcad-ui of
# tools/ui-drafting-modify-test.sh in the Qt frontend: Move and Rotate of a
# line selected by a click on the sheet, a polar Array of a circle, each
# one undo step, and the sheet's picture.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-modify-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-modify.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-modify.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-modify --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"undo":"Move in the paper space of Sheet1 of Drawing1"' 'Move ended as one undo step'
ui_expect_log '"undo":"Rotate in the paper space of Sheet1 of Drawing1"' 'Rotate ended as one undo step'
ui_expect_log '"undo":"Array in the paper space of Sheet1 of Drawing1"' 'the polar Array ended as one undo step'
ui_expect_log '^TestDriver: done' 'the sheet shows the modified entities'
ui_expect_no_log 'TestDriver: FAIL' 'no failed modify assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting modify'
