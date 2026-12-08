#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp core/model/src/features/offset_curve.rs geometry/src/curve_on_face.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/offset-curve.mitcad-ui tools/ui-scripts/offset-curve.json
# Offset Curve's panel (mitcad#3701): the shared input script
# tools/ui-scripts/offset-curve.mitcad-ui of tools/ui-offset-curve-test.sh
# in the Qt frontend. A circle round a cylinder's side and the side picked,
# Flip both ways, a distance the side cannot hold refused in words, OK;
# reopened, flipped back, OK.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-offset-curve-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/offset-curve.json" --save "$MITCAD_TEST_WORK/offset-curve.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/offset-curve.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app offset-curve --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/offset-curve.mitcad"
ui_expect_log 'Offset Curve: Flip = on' 'Flip took the other side'
ui_expect_log 'runs off the face: the face cannot hold the curve at that distance on that side' 'a distance the face cannot hold was refused in words'
ui_expect_log 'Added offset curve, 5 along the face, flipped' 'the flipped curve was added'
ui_expect_log 'Edited F3' 'the reopened curve was flipped back'
ui_expect_log '^TestDriver: done' 'Offset Curve (mitcad#3701): every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Offset Curve (mitcad#3701)'
