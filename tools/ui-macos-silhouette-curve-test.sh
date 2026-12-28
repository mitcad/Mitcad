#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SilhouetteCurveCommand.cpp core/model/src/features/silhouette_curve.rs geometry/src/face_outline.cpp geometry/src/isocline_fit.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/silhouette-curve.mitcad-ui tools/ui-scripts/silhouette-curve.json
# Silhouette Curve's panel (mitcad#7003): the shared input script
# tools/ui-scripts/silhouette-curve.mitcad-ui of tools/ui-silhouette-curve-test.sh
# in the Qt frontend. A lying cylinder's side and the Z axis picked, a draft
# angle of 3 degrees, Flip, OK; reopened, the angle back to 0, OK.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-silhouette-curve-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/silhouette-curve.json" --save "$MITCAD_TEST_WORK/silhouette-curve.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/silhouette-curve.mitcad-ui \
  ui_run_app silhouette-curve --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/silhouette-curve.mitcad"
ui_expect_log 'draft angle 3 deg, flipped' 'the flipped curve at 3 degrees was added'
ui_expect_log 'Edited F2' 'the reopened curve was set back to the silhouette'
ui_expect_log '^TestDriver: done' 'Silhouette Curve (mitcad#7003): every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Silhouette Curve (mitcad#7003)'
