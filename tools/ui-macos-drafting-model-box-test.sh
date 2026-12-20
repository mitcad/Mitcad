#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_snap.rs core/drafting/src/dimension core/drafting/src/dimension.rs core/drafting/src/command core/drafting/src/modify.rs core/drafting/src/pedit.rs core/drafting/src/select.rs core/model-api/src/drafting.rs
# check-all sources: tools/ui-scripts/drafting-model-box.mitcad-ui tools/ui-scripts/drafting-model-box.json
# Drawing and dimensioning a box on a drawing's Model tab (mitcad#5346):
# the shared input script tools/ui-scripts/drafting-model-box.mitcad-ui of
# tools/ui-drafting-model-box-test.sh in the Qt frontend: Create Drawing,
# the ribbon's tools on the Model tab drawing boxes by clicks, dimensions
# tied to them by corners and sides, following them stretched; Radius,
# Diameter and Arc Length on a polyline's arc segment (mitcad#5350).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-model-box-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-model-box.json" --save "$MITCAD_TEST_WORK/box.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-model-box.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-model-box --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/box.mitcad"
ui_expect_log 'Drawing tool Rectangle runs rectangle in the model space' "the ribbon's Rectangle ran on the Model tab"
ui_expect_log '"undo":"Rectangle in the model space of ' 'the rectangle drawn by clicks'
ui_expect_log 'Drawing tool Dimension runs dim_linear in the model space' "the ribbon's Dimension ran on the Model tab"
ui_expect_log '"undo":"Stretch in the model space of ' 'the boxes stretched'
ui_expect_log '"undo":"Arc Length in the model space of ' "the polyline's arc segment dimensioned"
ui_expect_log '^TestDriver: done' 'the boxes drawn and dimensioned, the dimensions following them'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Model tab box assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting Model tab box'
