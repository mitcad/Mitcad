#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/drawings app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/drafting/src/recover.rs core/drafting/src/dxf/recover.rs core/drafting/src/audit.rs
# check-all sources: core/model-api/src/drafting_dxf.rs core/model-api/src/drafting_dwg.rs
# check-all sources: tools/ui-scripts/drafting-recover.mitcad-ui
# Recover of a damaged DXF file (mitcad#5229): the shared input script
# tools/ui-scripts/drafting-recover.mitcad-ui of
# tools/ui-drafting-recover-test.sh in the Qt frontend, on a synthetic
# plate cut inside its circle: File › Open refuses it and offers Recover,
# which is taken; the new design's drawing holds the two lines and its
# Model tab draws them.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-recover-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
UI_TIMEOUT=360
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
# The plate cut inside its circle, the last code without its value or
# line break (with the break, the reader takes an empty value).
{
  printf '%s\n' 0 SECTION 2 HEADER 9 '$INSUNITS' 70 4 0 ENDSEC 0 SECTION 2 ENTITIES \
    0 LINE 8 0 10 0 20 0 11 100 21 0 0 LINE 8 0 10 100 20 0 11 100 21 50 0 CIRCLE 8 0
  printf '10'
} > "$MITCAD_TEST_WORK/cut.dxf"
export MITCAD_DRAFTING_CUT_DXF=$MITCAD_TEST_WORK/cut.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-recover.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-recover --ui=qt --no-recovery --no-mcp
ui_expect_log '^Recover offered for cut[.]dxf: ' 'Recover was offered for the refused file'
ui_expect_log '^Recover taken for cut[.]dxf$' 'Recover was taken'
ui_expect_log '^Recovered cut[.]dxf: Recovered 2 entities: ' 'the two lines were recovered'
ui_expect_log '^TestDriver: drafting ink recover-model[.]png: ' 'the recovered lines were drawn'
ui_expect_log '^TestDriver: done' 'the cut file was recovered and its Model tab drew it'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Recover assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting Recover'
