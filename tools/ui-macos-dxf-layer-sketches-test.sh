#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/MainWindowFiles.cpp app/framework/TestDriver.cpp
# check-all sources: core/model-api/src/sketch_dxf_layers.rs core/dxf/src/types.rs
# check-all sources: tools/ui-scripts/dxf-layer-sketches.mitcad-ui
# Insert DXF's One sketch per layer (mitcad#5748) in the Qt frontend on
# macOS, as tools/ui-dxf-layer-sketches-test.sh on Linux: the shared steps
# tools/ui-scripts/dxf-layer-sketches.mitcad-ui import a layered DXF drawing
# with File > Import, One sketch per layer checked in the Insert DXF
# dialog: a sketch named Outline with the rectangle and one named Notes
# with the text, one undo step for both.
# Usage: tools/ui-macos-dxf-layer-sketches-test.sh <app> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-dxf-layer-sketches-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
ui_fixture_documents
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
# A 60 x 40 rectangle on Outline, a circle on the frozen layer Holes, a
# text on Notes; millimetres.
tr ' ' '\n' > "$MITCAD_TEST_WORK/plate.dxf" << 'EOF'
0 SECTION 2 HEADER 9 $INSUNITS 70 4 0 ENDSEC 0 SECTION 2 TABLES 0 TABLE 2 LAYER 70 2
0 LAYER 2 Outline 70 0 62 7 6 CONTINUOUS 0 LAYER 2 Holes 70 1 62 -1 6 CONTINUOUS 0 ENDTAB 0 ENDSEC
0 SECTION 2 ENTITIES
0 LINE 8 Outline 10 0 20 0 11 60 21 0 0 LINE 8 Outline 10 60 20 0 11 60 21 40
0 LINE 8 Outline 10 60 20 40 11 0 21 40 0 LINE 8 Outline 10 0 20 40 11 0 21 0
0 CIRCLE 8 Holes 10 30 20 20 40 5 0 TEXT 8 Notes 10 0 20 -5 40 2 1 PLATE
0 ENDSEC 0 EOF
EOF
MITCAD_TEST_INPUT=$here/ui-scripts/dxf-layer-sketches.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app dxf-layer-sketches --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Insert DXF offers one sketch per layer$' 'One sketch per layer offered below Layers'
ui_expect_log '^Inserted plate\.dxf into Outline: 4 curves, 4 points, 0 texts, 1 profiles, 0 warnings$' \
  'the rectangle in a sketch named Outline'
ui_expect_log '^Inserted plate\.dxf into Notes: 0 curves, 0 points, 1 texts, ' 'the text in a sketch named Notes'
ui_expect_log '^Undo: Insert plate\.dxf$' 'one undo step for both'
ui_expect_log '^TestDriver: done' 'File > Import made a sketch of each checked layer'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Insert DXF one sketch per layer'
