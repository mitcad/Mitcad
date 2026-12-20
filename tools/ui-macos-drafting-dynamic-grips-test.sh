#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_select.rs core/drafting/src/dynamic core/drafting/src/command/grip.rs
# check-all sources: tools/ui-scripts/drafting-dynamic-grips.mitcad-ui tools/ui-scripts/drafting-dynamic-door.dxf tools/ui-scripts/drafting-dxf-export.json
# 2D drafting: a dynamic block reference's own grips (mitcad#5230): the
# shared input script tools/ui-scripts/drafting-dynamic-grips.mitcad-ui of
# tools/ui-drafting-dynamic-grips-test.sh in the Qt frontend, on the door
# of tools/ui-scripts/drafting-dynamic-door.dxf: its width grip dragged,
# its lookup grip's choice taken and its flip grip clicked.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-dynamic-grips-test.sh <app> <cli> <output>' >&2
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
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dynamic-grips.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-dynamic-grips --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing opened: D2 Door' 'the door read from the DXF file opened'
ui_expect_log 'Drafting grip edit at 130,100 \(dynamic\)' 'the width grip pressed'
ui_expect_log 'Drafting grip edit at 140,100 \(dynamic\)' 'the lookup grip pressed'
ui_expect_log 'Drafting grip edit at 112,112 \(dynamic\)' 'the flip grip pressed'
ui_expect_log '^TestDriver: done' 'the values set by the grips'
ui_expect_no_log 'TestDriver: FAIL' 'no failed dynamic grip assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting dynamic block grips'
