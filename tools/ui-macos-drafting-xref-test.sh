#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_xref.rs core/drafting/src/xref.rs core/drafting/src/command/xref_cmds.rs core/drafting/src/clipboard.rs
# check-all sources: tools/ui-scripts/drafting-xref.mitcad-ui tools/ui-scripts/drafting-xref.json tools/ui-scripts/drafting-xref-site.json
# 2D drafting external references (mitcad#4755): the shared input script
# tools/ui-scripts/drafting-xref.mitcad-ui of tools/ui-drafting-xref-test.sh
# in the Qt frontend: a second drawing attached, reloaded and bound.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-xref-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-xref.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# The second drawing, written as site.dxf beside the design.
"$cli" run "$here/ui-scripts/drafting-xref-site.json" --save "$MITCAD_TEST_WORK/site.mitcad" || exit 1
"$cli" convert "$MITCAD_TEST_WORK/site.mitcad" "$MITCAD_TEST_WORK/site.dxf" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-xref.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-xref --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '"undo":"Attach External Reference in the model space of Drawing1"' 'the drawing was attached'
ui_expect_log '"undo":"External References in the model space of Drawing1"' 'the reference was reloaded and bound'
ui_expect_log '^TestDriver: done' 'the drawing took the external reference'
ui_expect_no_log 'TestDriver: FAIL' 'no failed external reference assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting external references'
