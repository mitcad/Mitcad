#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files/MainWindowProjectMenu.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-layout-paper.mitcad-ui tools/ui-scripts/drafting-layout-paper.json
# A DXF layout's paper size (mitcad#5032) through the real UI, the shared
# input script tools/ui-scripts/drafting-layout-paper.mitcad-ui (also run
# by tools/ui-windows-drafting-layout-paper-test.ps1 and
# tools/ui-macos-drafting-layout-paper-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-layout-paper.json) and a DXF
# file with an A1 layout written here: the drawing read from it opens on
# an A1 sheet with the layout's line where it lies; made A2, it is written
# back and reads back as an A2 sheet.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-layout-paper-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-layout-paper.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-layout-paper.json" --save "$work/drafting.mitcad" || exit 1
# The layout Plan on A1 paper, a line on its paper space from 300,450 to
# 550,450, in millimeters; one group code or value a line.
tr '|' '\n' > "$work/plan.dxf" <<'DXF'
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
export MITCAD_DRAFTING_DXF=$work/plan.dxf
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-layout-paper.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting layout paper driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing opened: D2 Plan' 'the drawing read from the DXF file opened'
ui_expect_log 'TestDriver: sheet ink sheet-a1.png: ' 'the A1 sheet drawn with the line of its layout'
ui_expect_log 'plan-a2.dxf: drafting of drawing Plan, 1 layouts' 'the A2 sheet written as a layout'
ui_expect_log 'TestDriver: done' 'the file written read back with an A2 sheet'
ui_finish 'UI drafting layout paper'
