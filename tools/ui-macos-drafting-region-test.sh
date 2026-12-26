#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_region.rs core/drafting/src/command core/drafting/src/region.rs core/drafting/src/region core/drafting/src/inquiry.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-region.mitcad-ui tools/ui-scripts/drafting-region.json
# Boundary, Region, Subtract and Area of 2D drafting (mitcad#5218): the
# shared input script tools/ui-scripts/drafting-region.mitcad-ui of
# tools/ui-drafting-region-test.sh in the Qt frontend: regions of a
# frame's area and its island, regions of two circles, the small one
# subtracted from the big one, the result's area.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-region-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-region.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-region.mitcad-ui \
  ui_run_app drafting-region --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"undo":"Boundary in the paper space of Sheet1 of Drawing1"' 'Boundary made the regions as one undo step'
ui_expect_log '"undo":"Region in the paper space of Sheet1 of Drawing1"' 'Region made regions of the circles as one undo step'
ui_expect_log '"undo":"Subtract in the paper space of Sheet1 of Drawing1"' 'Subtract took the small region from the big one'
ui_expect_log '^Panel Drafting result values: Area = 2513[.]27' "the result's area shown"
ui_expect_log '^TestDriver: done' 'bounded, made, subtracted and measured'
ui_expect_no_log 'TestDriver: FAIL' 'no failed region assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting region'
