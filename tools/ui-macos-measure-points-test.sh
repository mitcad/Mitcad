#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasureHistory.cpp core/model-api/src/analysis.rs tools/cli
# Measure's Distance between two fixed points (mitcad#3611): the shared
# tools/ui-scripts/measure-points.mitcad-ui in the shared Qt UI, as
# tools/ui-measure-points-test.sh runs it on Linux.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-measure-points-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=170
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/measure-points.json" --save "$MITCAD_TEST_WORK/points.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/measure-points.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app measure-points --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/points.mitcad"
ui_expect_log '^TestDriver: done' 'two fixed points read Distance, a point and an edge Minimum distance'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Measure assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Measure between points'
