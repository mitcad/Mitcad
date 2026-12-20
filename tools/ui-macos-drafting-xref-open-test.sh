#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/drafting/src/xref.rs core/drafting/src/clipboard.rs
# check-all sources: tools/ui-scripts/drafting-xref-open.mitcad-ui tools/ui-scripts/drafting-xref-site.json
# External references loaded when a DXF file opens (mitcad#5192): the
# shared input script tools/ui-scripts/drafting-xref-open.mitcad-ui of
# tools/ui-drafting-xref-open-test.sh in the Qt frontend: one reference
# loaded from its file, one not found and said in words.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-xref-open-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
# The referenced drawing, written as site.dxf.
"$cli" run "$here/ui-scripts/drafting-xref-site.json" --save "$MITCAD_TEST_WORK/site.mitcad" || exit 1
"$cli" convert "$MITCAD_TEST_WORK/site.mitcad" "$MITCAD_TEST_WORK/site.dxf" || exit 1
# The file opened: references of site.dxf and of gone.dxf (not there).
printf '%s\n' 0 SECTION 2 HEADER 9 '$INSUNITS' 70 4 0 ENDSEC \
  0 SECTION 2 BLOCKS \
  0 BLOCK 8 0 2 site 70 4 10 0 20 0 30 0 3 site 1 site.dxf 0 ENDBLK 8 0 \
  0 BLOCK 8 0 2 gone 70 4 10 0 20 0 30 0 3 gone 1 gone.dxf 0 ENDBLK 8 0 \
  0 ENDSEC 0 SECTION 2 ENTITIES \
  0 INSERT 8 0 2 site 10 0 20 0 0 INSERT 8 0 2 gone 10 0 20 0 \
  0 ENDSEC 0 EOF > "$MITCAD_TEST_WORK/host.dxf"
export MITCAD_DRAFTING_DXF=$MITCAD_TEST_WORK/host.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-xref-open.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-xref-open --ui=qt --no-recovery --no-mcp
ui_expect_log '^Opened host[.]dxf: 1 external references loaded, 1 not found' 'the reference found was loaded'
ui_expect_log 'warning 1 external reference' 'the reference not found was said in words'
ui_expect_log '^TestDriver: done' 'the drawing opened with its references'
ui_expect_no_log 'TestDriver: FAIL' 'no failed external reference assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting external references on opening'
