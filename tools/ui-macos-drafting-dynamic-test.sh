#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dynamic.rs core/model-api/src/drafting_xref.rs core/drafting/src/dynamic core/drafting/src/command/dynamic_cmd.rs
# check-all sources: tools/ui-scripts/drafting-dynamic.mitcad-ui tools/ui-scripts/drafting-dynamic-door.dxf tools/ui-scripts/drafting-dxf-export.json
# 2D drafting dynamic block values (mitcad#5191): the shared input script
# tools/ui-scripts/drafting-dynamic.mitcad-ui of
# tools/ui-drafting-dynamic-test.sh in the Qt frontend, on the door of
# tools/ui-scripts/drafting-dynamic-door.dxf: made 36 wide with Dynamic
# Value, then shown closed with the width kept.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-dynamic-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-dxf-export.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
cp "$here/ui-scripts/drafting-dynamic-door.dxf" "$MITCAD_TEST_WORK/door.dxf" || exit 1
export MITCAD_DRAFTING_DXF=$MITCAD_TEST_WORK/door.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dynamic.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-dynamic --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing opened: D2 Door' 'the door read from the DXF file opened'
ui_expect_log '"undo":"Dynamic Value in the model space of Door"' 'the door made 36 wide'
ui_expect_log '"undo":"Visibility State in the model space of Door"' 'the door shown closed'
ui_expect_log '^TestDriver: done' 'the width kept'
ui_expect_no_log 'TestDriver: FAIL' 'no failed dynamic value assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting dynamic block values'
