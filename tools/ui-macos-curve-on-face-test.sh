#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp core/model/src/features/curve_on_face.rs geometry/src/curve_on_face.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/curve-on-face.mitcad-ui tools/ui-scripts/curve-on-face.json
# Curve on Face (mitcad#3532): the shared input script
# tools/ui-scripts/curve-on-face.mitcad-ui of tools/ui-curve-on-face-test.sh
# in the Qt frontend. Fit points clicked on a block's top, one taken out
# and another added, the curve added and reopened.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-curve-on-face-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/curve-on-face.json" --save "$MITCAD_TEST_WORK/curve-on-face.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/curve-on-face.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app curve-on-face --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/curve-on-face.mitcad"
ui_expect_log 'Curve on Face: point 2 taken out, 2 left' 'a click on a point took it out'
ui_expect_log 'Added curve on face through 3 points' 'the curve was added through its three points'
ui_expect_log '^TestDriver: done' 'Curve on Face (mitcad#3532): every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Curve on Face (mitcad#3532)'
