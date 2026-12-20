#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/model-api/src/drafting_line.rs core/drafting/src/select core/drafting/src/select.rs core/drafting/src/grips core/drafting/src/grips.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-selection.mitcad-ui tools/ui-scripts/drafting-selection.json
# 2D drafting selection and grips (mitcad#4739): the shared input script
# tools/ui-scripts/drafting-selection.mitcad-ui of
# tools/ui-drafting-selection-test.sh in the Qt frontend: a window, a
# crossing and a grip stretched by a typed distance in the Model tab's
# drawing area.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-selection-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-selection.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-selection.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-selection --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting selection: 2 selected by window, window found 2$' 'the window selected the lines inside it'
ui_expect_log '^Drafting selection: 1 selected by window, crossing found 1$' 'the crossing selected the line it touches'
ui_expect_log '^Drafting grip edit at 60,40 \(end\)$' 'the end grip started Grip Edit'
ui_expect_log 'Grip Edit in the model space of Drawing1' 'the typed distance stretched the end'
ui_expect_log '^TestDriver: done' 'the drawing area selected and stretched'
ui_expect_no_log 'TestDriver: FAIL' 'no failed selection assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting selection'
