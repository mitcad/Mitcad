#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_snap.rs core/drafting/src/command core/drafting/src/snap
# check-all sources: tools/ui-scripts/drafting-draw.mitcad-ui tools/ui-scripts/drafting-draw.json
# The 2D drafting draw commands (mitcad#4740): the shared input script
# tools/ui-scripts/drafting-draw.mitcad-ui of tools/ui-drafting-draw-test.sh
# in the Qt frontend: every draw command typed, a circle's center snapped
# to an intersection.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-draw-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-draw.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-draw.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-draw --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"undo":"Polyline in the paper space of Sheet1 of Drawing1"' 'Polyline drew one undo step'
ui_expect_log '"undo":"Ellipse in the paper space of Sheet1 of Drawing1"' 'Ellipse drew one undo step'
ui_expect_log '^Drafting snap click: intersection at 70,100( \([0-9]+ acquired\))?$' "the circle's center snapped to the intersection"
ui_expect_log '^TestDriver: done' 'the sheet took the drawn entities'
ui_expect_no_log 'TestDriver: FAIL' 'no failed draw assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting draw'
