#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp core/model/src/sheet/pick.rs core/model/src/sheet/folded/mod.rs
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sheet-flange-beside-partial.mitcad-ui tools/ui-scripts/sheet-flange-beside-partial.json
# A Flange on each free stretch of an edge beside a partial flange
# (mitcad#3752): the shared input script
# tools/ui-scripts/sheet-flange-beside-partial.mitcad-ui of
# tools/ui-sheet-flange-beside-partial-test.sh in the Qt frontend. Each
# stretch picked in the view builds there; an edit keeps its stretch until
# the edge is picked again.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-sheet-flange-beside-partial-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sheet-flange-beside-partial.json" --save "$MITCAD_TEST_WORK/beside.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/sheet-flange-beside-partial.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app sheet-flange-beside-partial --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/beside.mitcad"
ui_expect_log '^Edited F6' 'the Flange was edited'
ui_expect_log '^Added Flange as F7$' 'a second Flange was added on the stretch freed again'
ui_expect_log '^TestDriver: done' 'each stretch beside the contour flange picked in the view, kept on edit until picked again'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Flange beside a partial flange'
