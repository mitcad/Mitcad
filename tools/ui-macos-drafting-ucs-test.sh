#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_view.rs core/model-api/src/drafting_line.rs core/drafting/src/ucs.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-ucs.mitcad-ui tools/ui-scripts/drafting-ucs.json
# User coordinate systems on the Model tab (mitcad#4902): the shared input
# script tools/ui-scripts/drafting-ucs.mitcad-ui of
# tools/ui-drafting-ucs-test.sh in the Qt frontend: the world's UCS icon,
# UCS by two points typed and the icon turned, Line's points typed in the
# UCS and with * in the world's, UCS with Enter back to the world's, and
# the grid drawn in the UCS turned 30 degrees (mitcad#5015).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-ucs-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-ucs.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-ucs.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-ucs --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting UCS icon: ' 'the Model tab painted the UCS icon'
ui_expect_log 'UCS 50,20 at 90 degrees$' 'UCS by two points turned the icon'
ui_expect_log '^Drafting grid: every 10 at 90 degrees$' 'the grid turned with the UCS'
ui_expect_log '^Drafting grid: every 10 at (30|29\.99999[0-9]*) degrees$' 'the grid turned 30 degrees with the UCS'
ui_expect_log '"undo":"Line in the model space of Drawing1"' 'Line drew with points typed in the UCS'
ui_expect_log '^TestDriver: done' 'the Model tab took the UCS'
ui_expect_no_log 'TestDriver: FAIL' 'no failed UCS assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting UCS'
