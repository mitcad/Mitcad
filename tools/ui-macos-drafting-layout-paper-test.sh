#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files/MainWindowProjectMenu.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-layout-paper.mitcad-ui tools/ui-scripts/drafting-layout-paper.json
# A DXF layout's paper size (mitcad#5032): the shared input script
# tools/ui-scripts/drafting-layout-paper.mitcad-ui of
# tools/ui-drafting-layout-paper-test.sh in the Qt frontend, on the same
# DXF file with an A1 layout: opened on an A1 sheet, made A2, written back
# and read back as an A2 sheet.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-layout-paper-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=200
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
rm -f "$MITCAD_TEST_WORK/plan-a2.dxf"
"$cli" run "$here/ui-scripts/drafting-layout-paper.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# The layout Plan on A1 paper, a line on its paper space from 300,450 to
# 550,450, in millimeters; one group code or value a line.
tr '|' '\n' > "$MITCAD_TEST_WORK/plan.dxf" <<'DXF'
0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|TABLES|0|TABLE|2|BLOCK_RECORD|5|1|70|2
0|BLOCK_RECORD|5|1F|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Model_Space|340|22
0|BLOCK_RECORD|5|1B|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space|340|1E
0|ENDTAB|0|ENDSEC|0|SECTION|2|BLOCKS
0|BLOCK|5|20|330|1F|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|*Model_Space|70|0|10|0|20|0|30|0
0|ENDBLK|5|21|330|1F|100|AcDbEntity|8|0|100|AcDbBlockEnd
0|BLOCK|5|1C|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space|70|0|10|0|20|0|30|0
0|ENDBLK|5|1D|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
0|ENDSEC|0|SECTION|2|ENTITIES
0|LINE|5|30|330|1F|100|AcDbEntity|8|0|100|AcDbLine|10|0|20|0|30|0|11|100|21|50|31|0
0|LINE|5|31|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbLine|10|300|20|450|30|0|11|550|21|450|31|0
0|ENDSEC|0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_LAYOUT|350|1A
0|DICTIONARY|5|1A|330|C|100|AcDbDictionary|281|1|3|Model|350|22|3|Plan|350|1E
0|LAYOUT|5|22|330|1A|100|AcDbPlotSettings|100|AcDbLayout|1|Model|70|1|71|0|330|1F
0|LAYOUT|5|1E|330|1A|100|AcDbPlotSettings|4|ISO_A1_(841.00_x_594.00_MM)
40|7.5|41|20|42|7.5|43|20|44|841|45|594|72|1|73|0
100|AcDbLayout|1|Plan|70|1|71|1|10|0|20|0|11|841|21|594|330|1B
0|ENDSEC|0|EOF
DXF
export MITCAD_DRAFTING_DXF=$MITCAD_TEST_WORK/plan.dxf
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-layout-paper.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-layout-paper --ui=qt --no-native-dialogs --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drawing opened: D2 Plan' 'the drawing read from the DXF file opened'
ui_expect_log 'TestDriver: sheet ink sheet-a1[.]png: ' 'the A1 sheet drawn with the line of its layout'
ui_expect_log 'plan-a2[.]dxf: drafting of drawing Plan, 1 layouts$' 'the A2 sheet written as a layout'
ui_expect_log '^TestDriver: done' 'the file written read back with an A2 sheet'
ui_expect_no_log 'TestDriver: FAIL' 'no failed layout paper assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting layout paper'
