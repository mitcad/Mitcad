#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/dwg/src/to_dxf core/dwg/src/sample2d.rs core/drafting/src/dwg.rs core/drafting/src/proxy.rs
# check-all sources: core/model-api/src/drafting_dwg.rs core/ffi/src/dwg_import.rs
# check-all sources: tools/ui-scripts/drafting-dwg-open.mitcad-ui
# File › Open of a .dwg with 2D content (mitcad#4752): the shared input
# script tools/ui-scripts/drafting-dwg-open.mitcad-ui of
# tools/ui-drafting-dwg-open-test.sh in the Qt frontend, on the DWG
# reader's 2D test drawing (R2018): opened as a design with the drawing
# plan, its Model tab drawing the proxy graphics and the multileader.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-dwg-open-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=360
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" import-dwg --write-test "$MITCAD_TEST_WORK/plan.dwg" --version R2018 --case 2d || exit 1
export MITCAD_DRAFTING_DWG=$MITCAD_TEST_WORK/plan.dwg
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dwg-open.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-dwg-open --ui=qt --no-recovery --no-mcp
ui_expect_log '^Opened plan[.]dwg as the drawing plan: ' 'the .dwg opened as a drawing'
ui_expect_log '^Drawing model space shown: D1' 'the Model tab showed its model space'
ui_expect_log '^TestDriver: drafting ink dwg-model[.]png: ' 'the proxy graphics and the multileader were drawn'
ui_expect_log '^TestDriver: done' 'the drawing opened and its Model tab drew it'
ui_expect_no_log 'TestDriver: FAIL' 'no failed DWG open assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting DWG open'
