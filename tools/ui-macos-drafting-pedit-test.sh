#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_pedit.rs core/drafting/src/command core/drafting/src/pedit.rs core/drafting/src/grips.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-pedit.mitcad-ui tools/ui-scripts/drafting-pedit.json
# Edit Polyline and the polyline grips of 2D drafting (mitcad#5221): the
# shared input script tools/ui-scripts/drafting-pedit.mitcad-ui of
# tools/ui-drafting-pedit-test.sh in the Qt frontend: the polyline closed,
# a vertex inserted and a segment widened by Edit vertex, a vertex added by
# its grip, spline-fit and decurved.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-pedit-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-pedit.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-pedit.mitcad-ui \
  ui_run_app drafting-pedit --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting mark at 30,25$' 'Edit vertex marked the inserted vertex'
ui_expect_log '"undo":"Edit Polyline in the model space of Drawing1"' 'Edit Polyline was one undo step'
ui_expect_log '^TestDriver: model text entity[.]vertices[.]2[.]start_width = 2$' 'the segment after the new vertex widened'
ui_expect_log '^TestDriver: model text entity[.]vertices[.]1[.]at = \[25,5\]$' 'a vertex added by its grip'
ui_expect_log '^TestDriver: model text entity[.]curve[.]fit = cubic$' 'the polyline spline-fit'
ui_expect_log '^TestDriver: model text entity[.]vertices[.]4[.]at = \[40,40\]$' 'Decurve gave the frame back'
ui_expect_log '^TestDriver: done' 'closed, edited by vertex and grip, fitted and decurved'
ui_expect_no_log 'TestDriver: FAIL' 'no failed pedit assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting pedit'
