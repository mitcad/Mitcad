#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files/MainWindowProjectMenu.cpp app/framework/Dialogs.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/model-api/src/drawings.rs core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-dxf-version.mitcad-ui tools/ui-scripts/drafting-dxf-export.json
# DXF with Model and Layouts in a DXF version chosen (mitcad#5131): the
# shared input script tools/ui-scripts/drafting-dxf-version.mitcad-ui of
# tools/ui-drafting-dxf-version-test.sh in the Qt frontend, on the same
# R2018 DXF file of one line in a true color: written in its own version
# and in R2000 chosen in the file types, each read back in its version.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-dxf-version-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
# The regression pass and full suite may share the same output directory.
MITCAD_TEST_WORK=$(mktemp -d "$UI_OUT/files.XXXXXX") || exit 2
export MITCAD_TEST_WORK
"$cli" run "$here/ui-scripts/drafting-dxf-export.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# An R2018 file of one line from 0,0 to 8,0 in a true color, in millimeters.
printf '0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n5\n100\n8\n0\n420\n1689630\n10\n0\n20\n0\n11\n8\n21\n0\n0\nENDSEC\n0\nEOF\n' \
  > "$MITCAD_TEST_WORK/plan.dxf"
export MITCAD_DRAFTING_DXF=$MITCAD_TEST_WORK/plan.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dxf-version.mitcad-ui \
  ui_run_app drafting-dxf-version --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing opened: D2 Plan' 'the drawing read from the DXF file opened'
ui_expect_log 'plan-own[.]dxf: DXF version R2018$' 'the drawing written in its own version'
ui_expect_log 'plan-r2000[.]dxf: DXF version R2000$' 'the drawing written in R2000 chosen in the file types'
ui_expect_log '^TestDriver: done' 'each file read back in its version'
ui_expect_no_log 'TestDriver: FAIL' 'no failed DXF version assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting DXF version'
