#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/ResultRows.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_spline.rs core/drafting/src/command core/drafting/src/spline_edit.rs core/drafting/src/spline_edit core/drafting/src/grips.rs core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-spline-edit.mitcad-ui tools/ui-scripts/drafting-spline-edit.json
# Edit Spline of 2D drafting (mitcad#5220): the shared input script
# tools/ui-scripts/drafting-spline-edit.mitcad-ui of
# tools/ui-drafting-spline-edit-test.sh in the Qt frontend: a fit point
# added and moved by its grip, the spline closed and converted to a
# polyline.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-spline-edit-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-spline-edit.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-spline-edit.mitcad-ui \
  ui_run_app drafting-spline-edit --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"undo":"Edit Spline in the model space of Drawing1"' 'Edit Spline added a fit point as one undo step'
ui_expect_log '^Drafting selection shown: 1 selected, 5 grips, 1 drawn$' "the spline's five fit points are its grips"
ui_expect_log '^Drafting grip edit at 27,20 [(]fit[)]$' "the new fit point's grip started Grip Edit"
ui_expect_log '"undo":"Grip Edit in the model space of Drawing1"' 'the grip moved the fit point'
ui_expect_log '^TestDriver: model text entity[.]type = LWPOLYLINE$' 'the closed spline became a polyline'
ui_expect_log '^TestDriver: done' 'a fit point added, moved, the spline closed and converted'
ui_expect_no_log 'TestDriver: FAIL' 'no failed spline edit assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting spline edit'
