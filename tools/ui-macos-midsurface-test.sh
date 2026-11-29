#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MidsurfaceCommands.cpp core/model/src/features/midsurface.rs geometry/src/midsurface.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/midsurface.mitcad-ui tools/ui-scripts/midsurface.json
# Midsurface (mitcad#2643): the shared input script
# tools/ui-scripts/midsurface.mitcad-ui of tools/ui-midsurface-test.sh in
# the Qt frontend. The body picked in the browser, the mid-surface added
# with its patches 2 thick, the walls made 3 thick and the patches
# following, the feature reopened.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-midsurface-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/midsurface.json" --save "$MITCAD_TEST_WORK/midsurface.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/midsurface.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app midsurface --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/midsurface.mitcad"
ui_expect_log 'Added midsurface with 0 face pairs' 'the mid-surface was added'
ui_expect_log '^TestDriver: done' 'Midsurface (mitcad#2643): every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Midsurface (mitcad#2643)'
