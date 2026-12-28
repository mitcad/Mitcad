#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/annotation.rs core/drafting/src/annotation core/drafting/src/render.rs core/drafting/src/command
# check-all sources: core/model-api/src/drafting_annotation.rs
# check-all sources: tools/ui-scripts/drafting-annotation-scaling.mitcad-ui tools/ui-scripts/drafting-annotation-scaling.json tools/ui-scripts/drafting-annotation-scaling.groups
# Annotation scaling of 2D drafting (mitcad#4901): the shared input script
# tools/ui-scripts/drafting-annotation-scaling.mitcad-ui of
# tools/ui-drafting-annotation-scaling-test.sh in the Qt frontend, on the
# same DXF file: an annotative text on a sheet with viewports at 1:50 and
# 1:5, and Annotation Scale typed in the model space, which draws the text
# at its new height.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-annotation-scaling-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-annotation-scaling.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
grep -v '^#' "$here/ui-scripts/drafting-annotation-scaling.groups" | tr '|' '\n' > "$MITCAD_TEST_WORK/notes.dxf"
export MITCAD_DRAFTING_DXF=$MITCAD_TEST_WORK/notes.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-annotation-scaling.mitcad-ui \
  ui_run_app drafting-annotation-scaling --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing sheet drafting: ' 'the sheet drew its two viewports'
ui_expect_log '"command":"cannoscale"' 'Annotation Scale was typed in the model space'
ui_expect_log '^TestDriver: done' 'the current scale changed and the Model tab drew the text at its height'
ui_expect_no_log 'TestDriver: FAIL' 'no failed annotation scaling assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting annotation scaling'
