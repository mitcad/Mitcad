#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/KnurlCommands.cpp core/model/src/features/knurl.rs geometry/src/knurl.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/knurl.mitcad-ui tools/ui-scripts/knurl.json
# Knurl (mitcad#4614): the shared input script tools/ui-scripts/knurl.mitcad-ui of
# tools/ui-knurl-test.sh in the Qt frontend. A shaft's side knurled, the teeth said, then edited from the timeline.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-knurl-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=360
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/knurl.json" --save "$MITCAD_TEST_WORK/knurl.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/knurl.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app knurl --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/knurl.mitcad"
ui_expect_log 'Added knurl \(Crossed, Raised Points \(RGE\)\)' 'the knurl was added'
ui_expect_log '^TestDriver: done' 'Knurl (mitcad#4614): every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Knurl (mitcad#4614)'
