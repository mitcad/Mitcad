#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files/MainWindowProjectMenu.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-dxf-export.mitcad-ui tools/ui-scripts/drafting-dxf-export.json
# DXF with Model and Layouts (mitcad#4748): the shared input script
# tools/ui-scripts/drafting-dxf-export.mitcad-ui of
# tools/ui-drafting-dxf-export-test.sh in the Qt frontend, on the same DXF
# file of one line: written back with its model space and its sheet as a
# layout, and read back the same.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-dxf-export-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=200
# The regression pass and full suite may share the same output directory.
MITCAD_TEST_WORK=$(mktemp -d "$UI_OUT/files.XXXXXX") || exit 2
export MITCAD_TEST_WORK
"$cli" run "$here/ui-scripts/drafting-dxf-export.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# One line from 0,0 to 8,0, in millimeters.
printf '0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n5\n100\n8\n0\n10\n0\n20\n0\n11\n8\n21\n0\n0\nENDSEC\n0\nEOF\n' \
  > "$MITCAD_TEST_WORK/plan.dxf"
export MITCAD_DRAFTING_DXF=$MITCAD_TEST_WORK/plan.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dxf-export.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-dxf-export --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing opened: D2 Plan' 'the drawing read from the DXF file opened'
ui_expect_log 'plan-out[.]dxf: drafting of drawing Plan, 1 layouts$' 'DXF with Model and Layouts wrote the file'
ui_expect_log '^TestDriver: done' 'the file written read back with its line and its layout'
ui_expect_no_log 'TestDriver: FAIL' 'no failed DXF export assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting DXF export'
