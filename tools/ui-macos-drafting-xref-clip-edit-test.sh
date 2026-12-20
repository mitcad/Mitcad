#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_xref.rs core/model-api/src/drafting_xref_edit.rs core/drafting/src/xref.rs core/drafting/src/xref core/drafting/src/command/xref_cmds.rs core/drafting/src/command/xref_edit_cmds.rs core/drafting/src/clipboard.rs
# check-all sources: tools/ui-scripts/drafting-xref-clip-edit.mitcad-ui tools/ui-scripts/drafting-xref.json tools/ui-scripts/drafting-xref-site.json
# 2D drafting external references clipped, opened and edited in place
# (mitcad#5215): the shared input script
# tools/ui-scripts/drafting-xref-clip-edit.mitcad-ui of
# tools/ui-drafting-xref-clip-edit-test.sh in the Qt frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-xref-clip-edit-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-xref.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# The referenced drawing, written as site.dxf beside the design, and its
# read-only copy.
"$cli" run "$here/ui-scripts/drafting-xref-site.json" --save "$MITCAD_TEST_WORK/site.mitcad" || exit 1
"$cli" convert "$MITCAD_TEST_WORK/site.mitcad" "$MITCAD_TEST_WORK/site.dxf" || exit 1
cp "$MITCAD_TEST_WORK/site.dxf" "$MITCAD_TEST_WORK/locked.dxf" || exit 1
chmod a-w "$MITCAD_TEST_WORK/locked.dxf" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-xref-clip-edit.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-xref-clip-edit --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
chmod u+w "$MITCAD_TEST_WORK/locked.dxf"
ui_expect_log '"message":"Clipped 1 reference.' 'the reference was clipped'
ui_expect_log 'drawing file locked.dxf is read-only' 'the read-only file was refused in words'
ui_expect_log '"message":"Saved site into site.dxf' 'the edit was saved into the file'
ui_expect_log 'Opened site.dxf as the drawing' 'Open Reference opened the file'
ui_expect_log '^TestDriver: done' 'the references were clipped, edited and opened'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ -f "$MITCAD_TEST_WORK/site.bak" ] || { echo 'FAIL: no site.bak' >&2; exit 1; }
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting external references clipped, opened and edited in place'
